"""Find legacy Sift imports and suggest replacements without running or editing code."""

import argparse
import ast
import json
import os
import re
import sys
from pathlib import Path

REPLACEMENTS = {
    "sift_py": "from sift_client import SiftClient",
    "sift_py.asset": "client.assets",
    "sift_py.calculated_channels": "client.calculated_channels",
    "sift_py.data": "client.channels.get_data() or client.data_export.export()",
    "sift_py.data_import": "client.data_import.import_from_path()",
    "sift_py.data_import.rosbags": (
        "convert ROS bags to MCAP, then use client.data_import.import_from_path()"
    ),
    "sift_py.error": "sift_client.errors",
    "sift_py.file_attachment": "client.file_attachments",
    "sift_py.grpc": "client.grpc_client.get_stub()",
    "sift_py.ingestion": "client.async_.ingestion",
    "sift_py.ingestion.channel.ChannelBitFieldElement": "sift_client.sift_types.ChannelBitFieldElement",
    "sift_py.ingestion.channel.ChannelConfig": "sift_client.sift_types.ChannelConfig",
    "sift_py.ingestion.channel.ChannelDataType": "sift_client.sift_types.ChannelDataType",
    "sift_py.ingestion.channel.ChannelEnumType": "ChannelConfig(enum_types={...})",
    "sift_py.ingestion.config.telemetry.TelemetryConfig": "sift_client.sift_types.IngestionConfigCreate",
    "sift_py.ingestion.config.yaml": "yaml.safe_load() and IngestionConfigCreate",
    "sift_py.ingestion.flow.FlowConfig": "sift_client.sift_types.FlowConfig",
    "sift_py.ingestion.rule": "client.rules",
    "sift_py.report": "client.reports",
    "sift_py.report_templates": "client.reports.templates",
    "sift_py.rest": "client.rest_client",
    "sift_py.rule": "client.rules",
    "sift_py.rule_evaluation": "client.reports.create_from_rules() or client.rules.preview()",
    "sift_py.tag": "client.tags",
    "sift_py.yaml": "yaml.safe_load() and sift_client.sift_types",
}


def parse_cell(source):
    lines = source.splitlines(keepends=True)
    while True:
        try:
            return ast.parse("".join(lines))
        except SyntaxError as exc:
            # Mask only the IPython command that failed, preserving line numbers and indentation.
            if not exc.lineno or exc.lineno > len(lines):
                raise
            line = lines[exc.lineno - 1]
            command = re.match(r"([ \t]*)(?:%\w|!(?!=))", line)
            if not command or line.rstrip().endswith("\\"):
                raise
            indent = "" if isinstance(exc, IndentationError) else command[1]
            lines[exc.lineno - 1] = f"{indent}pass\n"


def scan(source, location, *, notebook=False):
    try:
        tree = parse_cell(source) if notebook else ast.parse(source)
    except SyntaxError as exc:
        print(f"{location}:{exc.lineno}: skipped ({exc.msg})", file=sys.stderr)
        return
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            prefix = ""
        elif isinstance(node, ast.ImportFrom) and not node.level:
            prefix = f"{node.module}."
        else:
            continue
        for alias in node.names:
            name = prefix + alias.name
            if name.partition(".")[0] != "sift_py":
                continue
            module = name
            while module not in REPLACEMENTS:
                module = module.rpartition(".")[0]
            print(f"{location}:{node.lineno}: {name} -> {REPLACEMENTS[module]}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path, nargs="?", default=Path.cwd())
    project = parser.parse_args().project
    if not project.is_dir():
        parser.error(f"not a directory: {project}")
    for root, dirs, files in os.walk(project):
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in {"venv", "node_modules"}]
        if "pyvenv.cfg" in files:
            dirs.clear()
            continue
        for filename in sorted(files):
            path = Path(root) / filename
            if path.suffix not in {".py", ".pyi", ".ipynb"} or path.is_symlink():
                continue
            try:
                source = path.read_text(encoding="utf-8-sig")
                if path.suffix != ".ipynb":
                    scan(source, path)
                    continue
                for index, cell in enumerate(json.loads(source)["cells"], 1):
                    if cell["cell_type"] == "code":
                        scan("".join(cell["source"]), f"{path}:cell {index}", notebook=True)
            except (OSError, ValueError, KeyError, TypeError) as exc:
                print(f"{path}: skipped ({exc})", file=sys.stderr)


if __name__ == "__main__":
    main()
