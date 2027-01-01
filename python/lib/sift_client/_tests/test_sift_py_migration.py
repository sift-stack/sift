from __future__ import annotations

import json
import shutil
import subprocess
import sys
from pathlib import Path

import pytest


def test_find_sift_py_suggests_replacements_without_running_code(tmp_path: Path) -> None:
    script = Path(__file__).resolve().parents[3] / "docs/guides/find_sift_py.py"
    files = {
        "main.py": (
            "import os, sift_py.ingestion.service as service\n"
            "from sift_py import rule, data\n"
            "from .sift_py import ignored\n"
            "import sift_py_extra\n"
            "raise RuntimeError('must not run')\n"
        ),
        "config.pyi": "from sift_py.ingestion.config.yaml import load",
        "ros.py": "from sift_py.data_import.rosbags import RosbagsUploadService",
        "analysis.ipynb": json.dumps(
            {
                "cells": [
                    {"cell_type": "markdown", "source": ["import sift_py.grpc"]},
                    {"cell_type": "code", "source": ["import sift_py.report"]},
                    {
                        "cell_type": "code",
                        "source": [
                            "%pip install sift-stack-py\n",
                            "from sift_py import asset\n",
                            "!ls\n",
                            "import sift_py.tag\n",
                        ],
                    },
                    {"cell_type": "code", "source": "if ready:\n    !ls\nimport sift_py.grpc"},
                    {"cell_type": "code", "source": "%%bash\nimport sift_py.rest"},
                    {"cell_type": "code", "source": "%pip list\nif ("},
                ]
            }
        ),
        "bad.py": "if (",
    }
    for name, source in files.items():
        (tmp_path / name).write_text(source)
    (tmp_path / ".venv").mkdir()
    (tmp_path / ".venv/skip.py").write_text("import sift_py.grpc")

    result = subprocess.run(
        [sys.executable, "-I", str(script), "."],
        cwd=tmp_path,
        capture_output=True,
        text=True,
        check=True,
    )

    assert "main.py:1: sift_py.ingestion.service -> client.async_.ingestion" in result.stdout
    assert "main.py:2: sift_py.rule -> client.rules" in result.stdout
    assert "main.py:2: sift_py.data -> client.channels.get_data()" in result.stdout
    assert "config.pyi:1: sift_py.ingestion.config.yaml.load -> yaml.safe_load()" in result.stdout
    assert "analysis.ipynb:cell 2:1: sift_py.report -> client.reports" in result.stdout
    assert "analysis.ipynb:cell 3:2: sift_py.asset -> client.assets" in result.stdout
    assert "analysis.ipynb:cell 3:4: sift_py.tag -> client.tags" in result.stdout
    assert "analysis.ipynb:cell 4:3: sift_py.grpc -> client.grpc_client.get_stub()" in result.stdout
    assert "analysis.ipynb:cell 5:1: skipped" in result.stderr
    assert "analysis.ipynb:cell 6:2: skipped" in result.stderr
    assert (
        "ros.py:1: sift_py.data_import.rosbags.RosbagsUploadService -> "
        "convert ROS bags to MCAP, then use client.data_import.import_from_path()"
    ) in result.stdout
    assert len(result.stdout.splitlines()) == 9
    assert "bad.py:1: skipped" in result.stderr
    assert all((tmp_path / name).read_text() == source for name, source in files.items())


@pytest.mark.parametrize(
    "statement", ["import sift_py", "from sift_py.ingestion.service import IngestionService"]
)
@pytest.mark.parametrize("installed_version", [None, "0.30.2"])
def test_removed_sift_py_points_to_migration(
    tmp_path: Path, statement: str, installed_version: str | None
) -> None:
    shutil.copy(Path(__file__).resolve().parents[2] / "sift_py.py", tmp_path)
    (tmp_path / "sift_py" / "__pycache__").mkdir(parents=True)
    if installed_version:
        metadata = tmp_path / f"sift_stack_py-{installed_version}.dist-info"
        metadata.mkdir()
        (metadata / "METADATA").write_text(f"Name: sift-stack-py\nVersion: {installed_version}\n")

    script = tmp_path / "run.py"
    script.write_text(statement)
    result = subprocess.run(
        [sys.executable, "-ES", str(script)],
        capture_output=True,
        text=True,
    )

    assert result.returncode != 0
    assert "ModuleNotFoundError: sift_py was removed" in result.stderr
    assert "sift_client" in result.stderr
    assert 'python -m pip install "sift-stack-py==0.29.1"' in result.stderr
    version = installed_version or "0.30.0"
    assert f"https://sift-stack.github.io/sift/python/v{version}/guides/migration/" in result.stderr
