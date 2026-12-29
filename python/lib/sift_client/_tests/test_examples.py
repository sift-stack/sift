"""Exercise the example entry points without credentials or a running Sift instance."""

import runpy
import sys
from pathlib import Path
from unittest.mock import MagicMock, create_autospec

import pandas as pd
import pytest
from sift.rules.v1.rules_pb2 import Rule as RuleProto

from sift_client import SiftClient
from sift_client.resources import (
    CalculatedChannelsAPI,
    ChannelsAPI,
    DataImportAPI,
    IngestionAPIAsync,
    IngestionConfigStreamingClient,
    ReportsAPI,
    ReportTemplatesAPI,
    RulesAPI,
    RunsAPI,
)
from sift_client.sift_types import (
    Channel,
    Job,
    ReportRuleStatus,
    Rule,
    RuleCreate,
    RuleEvaluationDetails,
    RulePreviewResult,
    RuleUpdate,
)
from sift_client.sift_types.data_import import DataImportStatus, TimeFormat

EXAMPLES = Path(__file__).resolve().parents[3] / "examples"


@pytest.fixture
def example(monkeypatch, mock_client):
    # Check the examples' calls against the SDK signatures without making requests.
    mock_client.calculated_channels = create_autospec(CalculatedChannelsAPI, instance=True)
    mock_client.channels = create_autospec(ChannelsAPI, instance=True)
    mock_client.data_import = create_autospec(DataImportAPI, instance=True)
    mock_client.reports = create_autospec(ReportsAPI, instance=True)
    mock_client.reports.templates = create_autospec(ReportTemplatesAPI, instance=True)
    mock_client.rules = create_autospec(RulesAPI, instance=True)
    mock_client.runs = create_autospec(RunsAPI, instance=True)
    # A CLI profile should be enough to run any example.
    for variable in ("SIFT_GRPC_URI", "SIFT_REST_URI", "SIFT_API_KEY", "ASSET_NAME"):
        monkeypatch.delenv(variable, raising=False)
    client = create_autospec(SiftClient, return_value=mock_client)
    monkeypatch.setattr("sift_client.SiftClient", client)

    def run(script, *args):
        path = str(EXAMPLES / script)
        monkeypatch.setattr(sys, "argv", [path, *args])
        runpy.run_path(path, run_name="__main__")
        client.assert_called_with()

    return run


@pytest.fixture
def stream(mock_client):
    mock_client.async_.ingestion = create_autospec(IngestionAPIAsync, instance=True)
    stream = create_autospec(IngestionConfigStreamingClient, instance=True)
    stream.__aenter__.return_value = stream
    stream.get_run_id.return_value = "example-run"
    mock_client.async_.ingestion.create_ingestion_config_streaming_client.return_value = stream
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


def test_csv_files_share_one_run(example, mock_client, monkeypatch, capsys):
    monkeypatch.setenv("ASSET_NAME", "demo")
    upload = mock_client.data_import.import_from_path
    job = upload.return_value = create_autospec(Job, instance=True)
    job.get_data_import.return_value.status = DataImportStatus.SUCCEEDED
    job.get_data_import.return_value.run_id = "csv-run"

    example("data_import/csv/multiple_files.py")

    upload.assert_called_once()
    (paths,) = upload.call_args.args
    assert [path.name for path in paths] == ["vehicle.csv", "battery.csv"]
    assert upload.call_args.kwargs["asset"] == "demo"
    configs = upload.call_args.kwargs["config"]
    assert configs[paths[0]].time_column == configs[paths[1]].time_column
    for path in paths:
        config = configs[path]
        assert config.time_column.format == TimeFormat.RELATIVE_SECONDS
        assert config.time_column.relative_start_time.tzinfo is not None
        headers = pd.read_csv(path, nrows=0).columns
        assert headers[config.time_column.column - 1] == "seconds"
        assert all(headers[col.column - 1] == col.name for col in config.data_columns)
        config._to_proto()
    job.wait_until_complete.assert_called_once()
    assert "Run ID: csv-run" in capsys.readouterr().out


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
@pytest.mark.parametrize("existing", [False, True])
def test_report_examples(example, mock_client, script, existing):
    mock_client.runs.get.return_value.asset_ids = ["asset"]
    rules = []
    for name in ["standard", "external"] if script == "evaluate" else ["standard"]:
        proto = RuleProto(rule_id=name, name=name, is_external=name == "external")
        proto.conditions.add().actions.add()
        rules.append(Rule._from_proto(proto))
    mock_client.rules.find.return_value = rules[0] if existing else None
    save = mock_client.rules.batch_update_or_create_rules
    save.side_effect = [[rule] for rule in rules]
    reports = mock_client.reports
    create = reports.create_from_rules if script == "evaluate" else reports.create_from_template
    create.return_value.job_details = RuleEvaluationDetails(report_id="report")
    reports.wait_until_complete.return_value.summaries = [
        MagicMock(rule_id=rule.id_, status=ReportRuleStatus.FINISHED) for rule in rules
    ]
    example(f"reports/{script}.py", "--run-id", "run")
    reports.wait_until_complete.assert_called_once_with(job=create.return_value, timeout_secs=120)
    (standard,) = save.call_args_list[0].args[0]
    assert standard.client_key == "example-high-temperature-asset"
    mock_client.rules.find.assert_called_once_with(
        client_keys=[standard.client_key], include_archived=True
    )
    if existing:
        assert isinstance(standard, RuleUpdate)
        assert standard.resource_id == rules[0].id_
    else:
        assert isinstance(standard, RuleCreate)
    if script == "evaluate":
        (external,) = save.call_args_list[1].args[0]
        assert external.is_external
        assert external.client_key is None
        assert create.call_args.kwargs["rules"] == rules
    else:
        assert create.call_args.kwargs["report_template"] is reports.templates.update.return_value


@pytest.mark.parametrize("script", sorted(EXAMPLES.glob("data_import/**/main.py")))
@pytest.mark.parametrize("asset_name", [None, "demo"])
def test_import_examples_reference_bundled_files(
    example, mock_client, monkeypatch, script, asset_name
):
    if asset_name:
        monkeypatch.setenv("ASSET_NAME", asset_name)
    upload = mock_client.data_import.import_from_path
    job = upload.return_value = create_autospec(Job, instance=True)
    job.get_data_import.return_value.status = DataImportStatus.SUCCEEDED
    example(script)
    path = Path(upload.call_args.args[0])
    assert path.parent == script.parent
    assert path.is_file()
    # Explicit layouts must serialize before the SDK can submit an import job.
    config = upload.call_args.kwargs.get("config")
    if config is not None:
        config._to_proto()
    asset = config.asset_name if config else upload.call_args.kwargs["asset"]
    if asset_name:
        assert asset == asset_name
    else:
        assert asset.startswith("example-")
    job.wait_until_complete.assert_called_once()
    job.get_data_import.assert_called_once()


@pytest.mark.parametrize("script", sorted(EXAMPLES.glob("data_import/**/*.py")))
@pytest.mark.parametrize(
    ("message", "expected"),
    [("Invalid timestamp", "Invalid timestamp"), (None, "Import ended with FAILED")],
)
def test_import_examples_raise_on_failure(example, mock_client, script, message, expected, capsys):
    upload = mock_client.data_import.import_from_path
    job = upload.return_value = create_autospec(Job, instance=True)
    result = job.get_data_import.return_value
    result.status = DataImportStatus.FAILED
    result.error_message = message

    with pytest.raises(RuntimeError, match=expected):
        example(script)

    job.wait_until_complete.assert_called_once()
    assert "Asset name:" not in capsys.readouterr().out
