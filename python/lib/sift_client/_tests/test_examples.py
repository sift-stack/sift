"""Exercise the example entry points without credentials or a running Sift instance."""

import runpy
import sys
from pathlib import Path
from unittest.mock import AsyncMock, MagicMock

import pandas as pd
import pytest
from sift.rules.v1.rules_pb2 import Rule as RuleProto

from sift_client.resources.ingestion import IngestionConfigStreamingClient
from sift_client.sift_types import (
    Channel,
    ReportRuleStatus,
    Rule,
    RuleEvaluationDetails,
    RulePreviewResult,
)

EXAMPLES = Path(__file__).resolve().parents[3] / "examples"


@pytest.fixture
def example(monkeypatch, mock_client):
    monkeypatch.setattr("dotenv.load_dotenv", lambda: None)
    monkeypatch.setattr("sift_client.SiftClient", lambda **kwargs: mock_client)

    def run(script, *args):
        path = str(EXAMPLES / script)
        monkeypatch.setattr(sys, "argv", [path, *args])
        runpy.run_path(path, run_name="__main__")

    return run


@pytest.fixture
def stream(mock_client):
    stream = MagicMock(spec=IngestionConfigStreamingClient)
    stream.__aenter__.return_value = stream
    stream.get_run_id.return_value = "example-run"
    mock_client.async_.ingestion.create_ingestion_config_streaming_client = AsyncMock(
        return_value=stream
    )
    return stream


def test_stream_produces_one_temperature_excursion(example, stream, capsys):
    example("ingestion/stream.py", "--asset-name", "demo")
    assert "Run ID: example-run" in capsys.readouterr().out
    stream.add_new_flows.assert_awaited_once()
    flows = [call.args[0] for call in stream.send.await_args_list]
    readings = [flow for flow in flows if flow.flow == "vehicle_metrics"]
    temperatures = [
        value.value
        for flow in readings
        for value in flow.channel_values
        if value.name == "temperature"
    ]
    assert [t > 80 for t in temperatures] == [False, False, False, True, True, True, False, False]
    assert [flow.timestamp for flow in flows if flow.flow == "cooling"] == [
        flow.timestamp for flow in readings
    ]
    stream.__aexit__.assert_awaited_once()


@pytest.mark.parametrize("single", [True, False])
def test_csv_aligns_sparse_samples(example, stream, single):
    paths = [str(EXAMPLES / "ingestion/vehicle.csv")] if single else []
    example("ingestion/stream_csv.py", *paths)
    (flows,) = stream.batch_send.await_args.args
    assert len(flows) == (8 if single else 9)
    assert [f.timestamp for f in flows] == sorted(f.timestamp for f in flows)
    if not single:
        # The battery has a reading at 2.5 seconds, between two vehicle samples.
        assert (flows[3].timestamp - flows[0].timestamp).total_seconds() == 2.5
        assert [value.name for value in flows[3].channel_values] == ["voltage"]


def test_getting_started_preserves_metadata(example, mock_client):
    mock_client.ping = MagicMock()
    example("getting_started/main.py")
    mock_client.ping.ping.assert_called_once()
    mock_client.assets.update.assert_not_called()
    mock_client.assets.get.return_value.metadata = {"keep": "value"}
    example("getting_started/main.py", "--asset-name", "demo")
    _, update = mock_client.assets.update.call_args.args
    assert update.metadata == {"keep": "value", "sift_example": True}


def test_mixed_channel_read(example, mock_client):
    velocity = Channel.model_construct(name="velocity", asset_id="asset")
    temperature = Channel.model_construct(name="temperature", asset_id="asset")
    mock_client.channels.find.return_value = velocity
    example("channels/calculated.py", "--run-id", "run")
    (calculation,) = mock_client.calculated_channels.create.call_args.args
    assert calculation.asset_ids == ["asset"]
    assert calculation.expression == "$1 * 3.6"
    mock_client.channels.list_.return_value = [velocity, temperature]
    mock_client.calculated_channels.get.return_value = calculation
    mock_client.channels.get_data.return_value = {
        name: pd.DataFrame({name: [1]})
        for name in ("velocity", "temperature", "temperature_f", calculation.name)
    }
    example("channels/read.py", "--run-id", "run", "--calculated-channel-id", "saved")
    request = mock_client.channels.get_data.call_args.kwargs
    assert request["run"] == "run"
    assert [c.name for c in request["channels"]] == [
        "velocity",
        "temperature",
        "temperature_f",
        calculation.name,
    ]


def test_preview_draft_and_saved_rule(example, mock_client):
    mock_client.runs.get.return_value.asset_ids = ["asset"]
    mock_client.rules.preview.return_value = RulePreviewResult(annotation_count=1, annotations=[])
    example("rules/preview.py", "--run-id", "run", "--rule-id", "saved")
    draft, saved = mock_client.rules.preview.call_args_list
    assert draft.kwargs["rule_configs"][0].asset_ids == ["asset"]
    assert saved.kwargs["rules"] == "saved"
    mock_client.rules.batch_update_or_create_rules.assert_not_called()
    mock_client.reports.create_from_rules.assert_not_called()


@pytest.mark.parametrize("script", ["evaluate", "templates"])
def test_report_examples(example, mock_client, script):
    mock_client.runs.get.return_value.asset_ids = ["asset"]
    rules = []
    for name in ["standard", "external"] if script == "evaluate" else ["standard"]:
        proto = RuleProto(rule_id=name, name=name, is_external=name == "external")
        proto.conditions.add().actions.add()
        rules.append(Rule._from_proto(proto))
    mock_client.rules.batch_update_or_create_rules.return_value = rules
    reports = mock_client.reports
    create = reports.create_from_rules if script == "evaluate" else reports.create_from_template
    create.return_value.job_details = RuleEvaluationDetails(report_id="report")
    reports.wait_until_complete.return_value.summaries = [
        MagicMock(rule_id=rule.id_, status=ReportRuleStatus.FINISHED) for rule in rules
    ]
    example(f"reports/{script}.py", "--run-id", "run")
    reports.wait_until_complete.assert_called_once_with(job=create.return_value, timeout_secs=120)
    if script == "evaluate":
        (configs,) = mock_client.rules.batch_update_or_create_rules.call_args.args
        assert [c.is_external for c in configs] == [False, True]
    else:
        assert create.call_args.kwargs["report_template"] is reports.templates.update.return_value


@pytest.mark.parametrize("script", sorted(EXAMPLES.glob("data_import/**/main.py")))
def test_import_examples_reference_bundled_files(example, mock_client, monkeypatch, script):
    monkeypatch.chdir(script.parent)
    for variable in ("SIFT_GRPC_URI", "SIFT_REST_URI", "SIFT_API_KEY", "ASSET_NAME"):
        monkeypatch.setenv(variable, "example")
    example(script)
    upload = mock_client.data_import.import_from_path
    assert Path(upload.call_args.args[0]).is_file()
    # Explicit layouts must serialize before the SDK can submit an import job.
    config = upload.call_args.kwargs.get("config")
    if config is not None:
        config._to_proto()
    upload.return_value.wait_until_complete.assert_called_once()
