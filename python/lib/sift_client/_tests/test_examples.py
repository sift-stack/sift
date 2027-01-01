"""Exercise the example entry points without credentials or a running Sift instance."""

import runpy
from datetime import timedelta
from pathlib import Path
from unittest.mock import MagicMock, create_autospec

import pandas as pd
import pytest
from sift.rules.v1.rules_pb2 import Rule as RuleProto

from sift_client import SiftClient
from sift_client.resources import (
    AutoRegisterStreamingClient,
    CalculatedChannelsAPI,
    ChannelsAPI,
    DataImportAPI,
    IngestionAPIAsync,
    IngestionConfigStreamingClient,
    ReportsAPI,
    ReportTemplatesAPI,
    RulesAPI,
    RunsAPI,
    StreamingMode,
)
from sift_client.sift_types import (
    Channel,
    ChannelDataType,
    Job,
    JobStatus,
    ReportRuleStatus,
    Rule,
    RuleCreate,
    RulePreviewResult,
    RuleUpdate,
)
from sift_client.sift_types.data_import import (
    DataImportStatus,
    McapDataColumn,
    McapImportConfig,
    TimeFormat,
)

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
    client = create_autospec(SiftClient, return_value=mock_client)
    monkeypatch.setattr("sift_client.SiftClient", client)

    def run(script):
        values = runpy.run_path(str(EXAMPLES / script))
        client.assert_called_once_with()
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


def test_load_telemetry_yaml():
    example = runpy.run_path(str(EXAMPLES / "ingestion/load_yaml.py"))
    config = example["ingestion_config"]
    channel = config.flows[0].channels[0]
    assert channel.enum_types == {"Off": 0, "On": 1}
    (rule,) = example["rules"]
    assert rule.channel_references[0].channel_identifier == channel.name
    assert rule.client_key == "example-cooling-active"


def test_stream_produces_one_temperature_excursion(example, stream, mock_client, capsys):
    samples = example("ingestion/stream.py")["SAMPLES"]
    assert "Run ID: example-run" in capsys.readouterr().out
    create = mock_client.async_.ingestion.create_ingestion_config_streaming_client
    config = create.await_args.kwargs["ingestion_config"]
    assert config.asset_name == "example-vehicle"
    assert [flow.name for flow in config.flows] == ["vehicle_metrics"]
    readings = [call.args[0] for call in stream.send.await_args_list]
    assert len(readings) == len(samples) == 8
    cooling = [temperature > 80 for _, temperature in samples]
    assert cooling == [False, False, False, True, True, True, False, False]
    for second, (velocity, temperature) in enumerate(samples):
        reading = readings[second]
        assert reading.flow == "vehicle_metrics"
        assert reading.timestamp == readings[0].timestamp + timedelta(seconds=second)
        assert {channel.name: channel.value for channel in reading.channel_values} == {
            "velocity": velocity,
            "temperature": temperature,
            "cooling_enabled": cooling[second],
        }
    stream.__aexit__.assert_awaited_once()


def test_flow_builder_requests(example, stream):
    bindings = pytest.importorskip("sift_stream_bindings")
    descriptor = bindings.FlowDescriptorBuilderPy("config", "thermal")
    descriptor.add("temperature", bindings.ChannelDataTypePy.Double)
    stream.get_flow_descriptor.return_value = descriptor.build()

    example("ingestion/flow_builder.py")

    stream.get_flow_descriptor.assert_called_once_with("thermal")
    requests = [call.args[0][0] for call in stream.try_send_requests.call_args_list]
    assert len(requests) == 3
    assert all(isinstance(r, bindings.IngestWithConfigDataStreamRequestWrapperPy) for r in requests)


def test_batch_sends_samples_together(example, stream):
    example("ingestion/batch.py")
    stream.batch_send.assert_awaited_once()
    (flows,) = stream.batch_send.await_args.args
    assert [flow.channel_values[0].value for flow in flows] == [65, 72, 78]


def test_lazy_flow_registration(example, stream):
    example("ingestion/lazy_flows.py")
    stream.add_new_flows.assert_awaited_once()
    (added,) = stream.add_new_flows.await_args.args
    assert [flow.name for flow in added] == ["cooling"]
    assert [call.args[0].flow for call in stream.send.await_args_list] == ["thermal", "cooling"]


def test_auto_register_flows(example, mock_client):
    ingestion = mock_client.async_.ingestion = create_autospec(IngestionAPIAsync, instance=True)
    create = ingestion.create_auto_register_streaming_client
    stream = create.return_value = create_autospec(AutoRegisterStreamingClient, instance=True)
    stream.__aenter__.return_value = stream

    example("ingestion/auto_register.py")

    config = create.await_args.kwargs
    assert [flow.name for flow in config["ingestion_config"].flows] == ["motion"]
    assert [flow.name for flow in config["staged_configs"]] == ["thermal"]
    assert [call.args[0].flow for call in stream.send.await_args_list] == [
        "motion",
        "thermal",
        "cooling",
    ]


def test_stream_with_backups(example, stream, mock_client):
    pytest.importorskip("sift_stream_bindings")
    values = example("ingestion/backups.py")
    create = mock_client.async_.ingestion.create_ingestion_config_streaming_client
    assert create.await_args.kwargs["streaming_mode"] == StreamingMode.LIVE_WITH_BACKUPS
    assert create.await_args.kwargs["disk_backup_policy"].backups_dir == values["BACKUP_DIR"]
    stream.send.assert_awaited_once()


@pytest.fixture
def import_job(example, mock_client):
    job = create_autospec(Job, instance=True)
    job.get_data_import.return_value.status = DataImportStatus.SUCCEEDED
    mock_client.data_import.import_from_path.return_value = job
    mock_client.data_import.detect_config.return_value = McapImportConfig(
        asset_name="",
        data=[
            McapDataColumn(
                topic="/imu/data", field_path="angular_velocity.x", data_type=ChannelDataType.DOUBLE
            ),
            McapDataColumn(
                topic="/battery", field_path="voltage", data_type=ChannelDataType.DOUBLE
            ),
        ],
    )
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


def test_saved_calculation(example, mock_client):
    mock_client.channels.list_.return_value = [
        Channel.model_construct(name="velocity", asset_id="asset")
    ]
    example("channels/calculated.py")
    (calculation,) = mock_client.calculated_channels.create.call_args.args
    assert calculation.asset_ids == ["asset"]
    assert calculation.expression == "$1 * 3.6"
    mock_client.calculated_channels.update.assert_called_once()


def test_mixed_channel_read(example, mock_client):
    mock_client.channels.list_.return_value = [
        Channel.model_construct(name="velocity"),
        Channel.model_construct(name="temperature"),
    ]
    mock_client.channels.get_data.return_value = {
        name: pd.DataFrame({name: [1]}) for name in ("velocity", "temperature", "temperature_f")
    }
    values = example("channels/read.py")
    mock_client.calculated_channels.get.assert_not_called()
    request = mock_client.channels.get_data.call_args.kwargs
    assert request["run"] == values["RUN_ID"]
    assert [c.name for c in request["channels"]] == [
        "velocity",
        "temperature",
        "temperature_f",
    ]


def test_preview_draft_rule(example, mock_client):
    mock_client.runs.get.return_value.asset_ids = ["asset"]
    mock_client.rules.preview.return_value = RulePreviewResult(annotation_count=1, annotations=[])
    example("rules/preview.py")
    (draft,) = mock_client.rules.preview.call_args_list
    assert draft.kwargs["rule_configs"][0].asset_ids == ["asset"]
    mock_client.rules.batch_update_or_create_rules.assert_not_called()
    mock_client.reports.create_from_rules.assert_not_called()


def _saved_rule(name):
    proto = RuleProto(rule_id=name, name=name, is_external=name == "external")
    proto.conditions.add().actions.add()
    return Rule._from_proto(proto)


@pytest.mark.parametrize("existing", [False, True])
def test_evaluate_rules(example, mock_client, existing):
    mock_client.runs.get.return_value.asset_ids = ["asset"]
    rules = [_saved_rule("standard"), _saved_rule("external")]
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


@pytest.mark.parametrize("existing", [False, True])
def test_template_creates_or_reuses_rule(example, mock_client, existing):
    run = mock_client.runs.get.return_value
    run.asset_ids = ["asset"]
    rule = _saved_rule("standard")
    mock_client.rules.find.return_value = rule if existing else None
    save = mock_client.rules.batch_update_or_create_rules
    save.return_value = [rule]
    reports = mock_client.reports
    job = reports.create_from_template.return_value
    job.is_finished = True
    reports.wait_until_complete.return_value.summaries = [
        MagicMock(status=ReportRuleStatus.FINISHED)
    ]
    values = example("reports/templates.py")
    mock_client.runs.get.assert_called_once_with(run_id=values["RUN_ID"])
    mock_client.rules.find.assert_called_once_with(
        client_keys=["example-high-temperature-asset"], include_archived=True
    )
    if existing:
        save.assert_not_called()
    else:
        (check,) = save.call_args.args[0]
        assert check.asset_ids == ["asset"]
        assert check.client_key == "example-high-temperature-asset"
    (template,) = reports.templates.create.call_args.args
    assert template.rule_ids == [rule]
    request = reports.create_from_template.call_args.kwargs
    assert request["run"] is run
    assert request["report_template"] is reports.templates.update.return_value
    reports.wait_until_complete.assert_called_once_with(job=job, timeout_secs=120)


@pytest.mark.parametrize("script", ["evaluate", "templates"])
def test_report_examples_raise_on_failed_job(example, mock_client, script):
    mock_client.runs.get.return_value.asset_ids = ["asset"]
    mock_client.rules.find.return_value = None
    mock_client.rules.batch_update_or_create_rules.return_value = [_saved_rule("standard")]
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
    asset = upload.call_args.kwargs.get("asset") or config.asset_name
    assert asset == values["ASSET_NAME"]
    if path.suffix == ".h5":
        assert upload.call_args.kwargs["time_format"] == TimeFormat.ABSOLUTE_UNIX_NANOSECONDS
    elif path.suffix == ".mcap":
        assert [channel.topic for channel in config.data] == ["/imu/data"]
    elif path.suffix == ".tdms":
        assert config.import_file_properties
    elif path.suffix == ".ulg":
        assert config.info_keys == ["ver_sw"]
        assert config.param_keys == ["BAT1_CAPACITY"]
    import_job.wait_until_complete.assert_called_once()
    import_job.get_data_import.assert_called_once()


def test_unknown_mcap_topic_does_not_import_all_channels(example, mock_client, import_job):
    detected = mock_client.data_import.detect_config.return_value
    detected.data = [channel for channel in detected.data if channel.topic == "/battery"]
    with pytest.raises(ValueError, match="No channels found"):
        example("data_import/mcap/main.py")
    mock_client.data_import.import_from_path.assert_not_called()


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
