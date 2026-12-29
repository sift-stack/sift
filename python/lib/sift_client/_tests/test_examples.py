"""Exercise the example entry points without credentials or a running Sift instance."""

import runpy
from pathlib import Path
from unittest.mock import MagicMock, create_autospec

import pandas as pd
import pytest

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
    JobStatus,
    ReportRuleStatus,
    Rule,
    RuleCreate,
    RulePreviewResult,
    RuleUpdate,
)
from sift_client.sift_types.data_import import DataImportStatus, TimeFormat

EXAMPLES = Path(__file__).resolve().parents[3] / "examples"


@pytest.fixture
def example(monkeypatch, mock_client, tmp_path):
    # Check the examples' calls against the SDK signatures without making requests.
    mock_client.calculated_channels = create_autospec(CalculatedChannelsAPI, instance=True)
    mock_client.channels = create_autospec(ChannelsAPI, instance=True)
    mock_client.data_import = create_autospec(DataImportAPI, instance=True)
    mock_client.reports = create_autospec(ReportsAPI, instance=True)
    mock_client.reports.templates = create_autospec(ReportTemplatesAPI, instance=True)
    mock_client.rules = create_autospec(RulesAPI, instance=True)
    mock_client.runs = create_autospec(RunsAPI, instance=True)
    client = create_autospec(SiftClient, return_value=mock_client)
    monkeypatch.setattr("sift_client.SiftClient", client)

    def run(script, **optional_ids):
        path = EXAMPLES / script
        if optional_ids:
            # Fill in optional IDs in a copy, just as a reader would.
            source = path.read_text()
            for name, value in optional_ids.items():
                source = source.replace(f'{name} = ""', f"{name} = {value!r}")
            path = tmp_path / path.name
            path.write_text(source)
        values = runpy.run_path(str(path))
        client.assert_called_with()
        return values

    return run


@pytest.fixture
def stream(mock_client):
    mock_client.async_.ingestion = create_autospec(IngestionAPIAsync, instance=True)
    stream = create_autospec(IngestionConfigStreamingClient, instance=True)
    stream.__aenter__.return_value = stream
    stream.get_run_id.return_value = "example-run"
    mock_client.async_.ingestion.create_ingestion_config_streaming_client.return_value = stream
    return stream


def test_stream_produces_one_temperature_excursion(example, stream, mock_client, capsys):
    example("ingestion/stream.py")
    assert "Run ID: example-run" in capsys.readouterr().out
    create = mock_client.async_.ingestion.create_ingestion_config_streaming_client
    config = create.await_args.kwargs["ingestion_config"]
    assert config.asset_name == "example-vehicle"
    assert [flow.name for flow in config.flows] == ["vehicle_metrics", "cooling"]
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


@pytest.fixture
def import_job(example, mock_client):
    job = create_autospec(Job, instance=True)
    job.get_data_import.return_value.status = DataImportStatus.SUCCEEDED
    mock_client.data_import.import_from_path.return_value = job
    return job


def test_csv_files_share_one_run(example, mock_client, import_job, capsys):
    import_job.get_data_import.return_value.run_id = "csv-run"
    values = example("data_import/csv/multiple_files.py")

    upload = mock_client.data_import.import_from_path
    upload.assert_called_once()
    (paths,) = upload.call_args.args
    assert [path.name for path in paths] == ["vehicle.csv", "battery.csv"]
    assert upload.call_args.kwargs["asset"] == values["ASSET_NAME"]
    configs = upload.call_args.kwargs["config"]
    assert configs[paths[0]].time_column == configs[paths[1]].time_column
    for path in paths:
        config = configs[path]
        assert config.asset_name == values["ASSET_NAME"]
        assert config.time_column.format == TimeFormat.RELATIVE_SECONDS
        assert config.time_column.relative_start_time.tzinfo is not None
        headers = pd.read_csv(path, nrows=0).columns
        assert headers[config.time_column.column - 1] == "seconds"
        assert all(headers[col.column - 1] == col.name for col in config.data_columns)
        config._to_proto()
    import_job.wait_until_complete.assert_called_once()
    assert "Run ID: csv-run" in capsys.readouterr().out


def test_mixed_channel_read(example, mock_client):
    velocity = Channel.model_construct(name="velocity", asset_id="asset")
    temperature = Channel.model_construct(name="temperature", asset_id="asset")
    mock_client.channels.list_.return_value = [velocity]
    example("channels/calculated.py")
    (calculation,) = mock_client.calculated_channels.create.call_args.args
    assert calculation.asset_ids == ["asset"]
    assert calculation.expression == "$1 * 3.6"
    mock_client.channels.list_.return_value = [velocity, temperature]
    mock_client.calculated_channels.get.return_value = calculation
    mock_client.channels.get_data.return_value = {
        name: pd.DataFrame({name: [1]})
        for name in ("velocity", "temperature", "temperature_f", calculation.name)
    }
    values = example("channels/read.py", CALCULATED_CHANNEL_ID="saved")
    mock_client.calculated_channels.get.assert_called_once_with(calculated_channel_id="saved")
    request = mock_client.channels.get_data.call_args.kwargs
    assert request["run"] == values["RUN_ID"]
    assert [c.name for c in request["channels"]] == [
        "velocity",
        "temperature",
        "temperature_f",
        calculation.name,
    ]


def test_preview_draft_and_saved_rule(example, mock_client):
    mock_client.runs.get.return_value.asset_ids = ["asset"]
    mock_client.rules.preview.return_value = RulePreviewResult(annotation_count=1, annotations=[])
    example("rules/preview.py", RULE_ID="saved")
    draft, saved = mock_client.rules.preview.call_args_list
    assert draft.kwargs["rule_configs"][0].asset_ids == ["asset"]
    assert saved.kwargs["rules"] == "saved"
    mock_client.rules.batch_update_or_create_rules.assert_not_called()
    mock_client.reports.create_from_rules.assert_not_called()


@pytest.mark.parametrize("existing", [False, True])
def test_evaluate_rules(example, mock_client, existing):
    mock_client.runs.get.return_value.asset_ids = ["asset"]
    rules = [Rule.model_construct(id_=name, name=name) for name in ("standard", "external")]
    mock_client.rules.find.return_value = rules[0] if existing else None
    save = mock_client.rules.batch_update_or_create_rules
    save.side_effect = [[rule] for rule in rules]
    reports = mock_client.reports
    create = reports.create_from_rules
    create.return_value.is_finished = True
    reports.wait_until_complete.return_value.summaries = [
        MagicMock(rule_id=rule.id_, status=ReportRuleStatus.FINISHED) for rule in rules
    ]
    example("reports/evaluate.py")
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
    (external,) = save.call_args_list[1].args[0]
    assert external.is_external
    assert external.client_key is None
    assert create.call_args.kwargs["rules"] == rules


def test_template_uses_saved_rule(example, mock_client):
    reports = mock_client.reports
    job = reports.create_from_template.return_value
    job.is_finished = True
    reports.wait_until_complete.return_value.summaries = [
        MagicMock(status=ReportRuleStatus.FINISHED)
    ]
    values = example("reports/templates.py")
    (template,) = reports.templates.create.call_args.args
    assert template.rule_ids == [values["RULE_ID"]]
    mock_client.rules.batch_update_or_create_rules.assert_not_called()
    request = reports.create_from_template.call_args.kwargs
    assert request["run"] == values["RUN_ID"]
    assert request["report_template"] is reports.templates.update.return_value
    reports.wait_until_complete.assert_called_once_with(job=job, timeout_secs=120)


@pytest.mark.parametrize("script", ["evaluate", "templates"])
def test_report_examples_raise_on_failed_job(example, mock_client, script):
    mock_client.runs.get.return_value.asset_ids = ["asset"]
    mock_client.rules.find.return_value = None
    mock_client.rules.batch_update_or_create_rules.return_value = [MagicMock()]
    reports = mock_client.reports
    create = reports.create_from_rules if script == "evaluate" else reports.create_from_template
    create.return_value.is_finished = False
    create.return_value.job_status = JobStatus.FAILED
    reports.wait_until_complete.return_value.summaries = []
    with pytest.raises(RuntimeError, match="FAILED"):
        example(f"reports/{script}.py")


@pytest.mark.parametrize("script", sorted(EXAMPLES.glob("data_import/**/main.py")))
def test_import_examples_reference_bundled_files(example, mock_client, import_job, script):
    upload = mock_client.data_import.import_from_path
    values = example(script)
    path = Path(upload.call_args.args[0])
    assert path.parent == script.parent
    assert path.is_file()
    # Explicit layouts must serialize before the SDK can submit an import job.
    config = upload.call_args.kwargs.get("config")
    if config is not None:
        config._to_proto()
    asset = config.asset_name if config else upload.call_args.kwargs["asset"]
    assert asset == values["ASSET_NAME"]
    import_job.wait_until_complete.assert_called_once()
    import_job.get_data_import.assert_called_once()


@pytest.mark.parametrize("script", sorted(EXAMPLES.glob("data_import/**/*.py")))
@pytest.mark.parametrize(
    ("message", "expected"),
    [("Invalid timestamp", "Invalid timestamp"), (None, "Import ended with FAILED")],
)
def test_import_examples_raise_on_failure(example, import_job, script, message, expected, capsys):
    result = import_job.get_data_import.return_value
    result.status = DataImportStatus.FAILED
    result.error_message = message

    with pytest.raises(RuntimeError, match=expected):
        example(script)

    import_job.wait_until_complete.assert_called_once()
    assert "Asset name:" not in capsys.readouterr().out
