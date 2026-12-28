"""Run the scripts as a user would, with a dedicated Sift test organization."""

import re
import subprocess
import sys
import time
from contextlib import ExitStack
from pathlib import Path
from uuid import uuid4

import pytest

from sift_client import SiftClient

EXAMPLES = Path(__file__).resolve().parents[3] / "examples"


def wait_for_samples(client, output, name, count):
    """Ingestion can be acknowledged before the samples are queryable."""
    (run_id,) = re.findall(r"^Run ID: (\S+)$", output, re.M)
    for _ in range(30):
        channels = client.channels.list_(run=run_id, name=name)
        if channels:
            frames = client.channels.get_data(run=run_id, channels=channels, ignore_cache=True)
            if len(frames.get(name, [])) == count:
                return run_id
        time.sleep(1)
    pytest.fail(f"Expected {count} samples of {name} in run {run_id}")


@pytest.mark.integration
def test_vehicle_examples():
    client = SiftClient()
    suffix = uuid4().hex
    vehicle = f"example-vehicle-{suffix}"
    csv_asset = f"example-csv-{suffix}"

    def archive_asset(name):
        asset = client.assets.find(name=name)
        if asset:
            client.assets.archive(asset, archive_runs=True)

    with ExitStack() as cleanup:
        # Register cleanup before checking the exit code, even for a partial run.
        def run(script, *args):
            result = subprocess.run(
                [sys.executable, "-u", str(EXAMPLES / script), *args],
                stdout=subprocess.PIPE,
                text=True,
                timeout=180,
            )
            print(script, result.stdout)
            for label, resource_id in re.findall(r"^(.+) ID: (\S+)$", result.stdout, re.M):
                # Sift only allows archiving standard rules. External rules have a separate label.
                if label == "Rule":
                    cleanup.callback(client.rules.archive, resource_id)
                elif label == "Report":
                    cleanup.callback(client.reports.archive, report=resource_id)
                elif label == "Template":
                    cleanup.callback(client.reports.templates.archive, report_template=resource_id)
                elif label == "Calculated channel":
                    cleanup.callback(client.calculated_channels.archive, resource_id)
            result.check_returncode()
            return result.stdout

        cleanup.callback(archive_asset, vehicle)
        output = run("ingestion/stream.py", "--asset-name", vehicle)
        run_id = wait_for_samples(client, output, "temperature", 8)

        run("getting_started/main.py", "--asset-name", vehicle)
        output = run("channels/calculated.py", "--run-id", run_id)
        (calculation,) = re.findall(r"^Calculated channel ID: (\S+)$", output, re.M)
        data = run("channels/read.py", "--run-id", run_id, "--calculated-channel-id", calculation)
        assert "temperature_f" in data
        assert "velocity_kmh_" in data
        assert "194.0" in data
        assert "43.2" in data

        report = run("reports/evaluate.py", "--run-id", run_id)
        (rule_id,) = re.findall(r"^Rule ID: (\S+)$", report, re.M)
        assert "External rule ID:" in report
        assert report.count("1 open") == 2
        preview = run("rules/preview.py", "--run-id", run_id, "--rule-id", rule_id)
        assert preview.count("predicted annotations: 1") == 2
        run("reports/templates.py", "--run-id", run_id)

        cleanup.callback(archive_asset, csv_asset)
        csv_output = run("ingestion/stream_csv.py", "--asset-name", csv_asset)
        wait_for_samples(client, csv_output, "voltage", 4)
