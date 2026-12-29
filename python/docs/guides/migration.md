# Migrate from `sift_py` to `sift_client`

**`sift-stack-py` v0.30.0 removed `sift_py`.** If you see
`ModuleNotFoundError: No module named 'sift_py'`, pin `sift-stack-py<0.30`
while you migrate. See the [v0.29.0 API reference](https://sift-stack.github.io/sift/python/v0.29.0/reference/sift_py/)
for the legacy client.

## Migration checklist

Run the **after** snippets with the current SDK. To run the **before** snippets,
install v0.29.0 in a separate test environment. Keep any extras you use,
such as `sift-stack-py[sift-stream]`, when changing versions.

```bash
python -m pip install "sift-stack-py==0.29.0"
```

1. Find legacy imports and check the YAML files those callers load.

    ```bash
    rg -n '\bsift_py\b' -g '*.py' -g '*.pyi' -g '*.ipynb'
    ```

2. [Map each module](#find-your-module) and migrate one workflow at a time.
   Keep the same run IDs, client keys, channel names and units.
3. Run offline tests first. In a test organization, compare timestamps, values
   and rule summaries from both clients on the same recorded run.
4. Once the results match and no code imports `sift_py`, replace the temporary
   pin with v0.30, update your lockfile if you use one, and rerun the tests.

    ```bash
    python -m pip install --upgrade "sift-stack-py~=0.30.0"
    ```

If you're using a coding agent, give it this guide and the files to migrate.

```text
Migrate the selected files from sift_py to sift_client. Preserve
IDs, client keys, units and rule settings. Run offline tests only. Report
remaining sift_py imports, missing inputs and checks that require live data.
Keep any temporary <0.30 pin until those checks pass.
```

## Connect once

Set `SIFT_API_KEY`, `SIFT_GRPC_URI` and `SIFT_REST_URI` or use an existing
[Sift CLI profile](credentials.md). Reuse one `SiftClient` across services.
The ping checks your connection without writing data.

```python
from sift_client import SiftClient

client = SiftClient()
print(client.ping.ping())
```

In async code, use `await client.async_.ping.ping()`.

## Find your module

| Old module | Where to start |
| --- | --- |
| `sift_py.asset` | `client.assets`. Replace `delete_asset(asset_id)` with `client.assets.archive(asset_id)`. |
| `sift_py.calculated_channels` | `client.calculated_channels` |
| `sift_py.data` | [`client.channels.get_data()`](#download-channel-data) for pandas or `client.data_export.export()` for files |
| `sift_py.data_import` | [`client.data_import.import_from_path()`](../examples/import_files.md) for [CSV](#import-csv-files) and other formats. For [ROS bags](#ros-bags), use MCAP. |
| `sift_py.error` | `sift_client.errors` for warnings and credential errors. There is no shared `SiftError` base class. |
| `sift_py.file_attachment` | `client.file_attachments` |
| `sift_py.grpc` | [`client.grpc_client.get_stub()`](#call-a-grpc-method) |
| `sift_py.ingestion` | [`client.async_.ingestion`](#stream-telemetry) and `IngestionConfigCreate` |
| `sift_py.report` | `client.reports.get()` and `client.reports.wait_until_complete()` |
| `sift_py.report_templates` | `client.reports.templates` and `client.reports.create_from_template()` |
| `sift_py.rest` | `client.rest_client` |
| `sift_py.rule` and `sift_py.ingestion.rule` | [`client.rules`, `RuleCreate` and `RuleUpdate`](#migrate-telemetry-rules) |
| `sift_py.rule_evaluation` | [`client.reports.create_from_rules()`](#evaluate-rules-on-a-run) or `client.rules.preview()` |
| `sift_py.tag` (internal helpers) | `client.tags` |
| `sift_py.yaml` and `sift_py.ingestion.config.yaml` | [Python models](#yaml-configuration) in `sift_client.sift_types` |

The **before** snippets use your existing gRPC channel and configuration.
The **after** snippets use the `client` above. For run examples, set `run_id`
to the ID of a single-asset test run with a `temperature` channel.

## Stream telemetry

Install the `sift-stream` extra for your version of `sift-stack-py`. Streaming
is async only. In a synchronous script, wrap the send loop in an async
function and call `asyncio.run()` once.

`attach_run(channel, "drive")` looks up a run by name. To continue that run,
pass its ID as `run=run_id`. `RunCreate(name="drive")` looks up the **client key**
`drive` and can create a different run with the same name.

**Before**

```python
from datetime import datetime, timezone
from sift_py.ingestion.channel import double_value
from sift_py.ingestion.service import IngestionService

service = IngestionService(channel, telemetry_config)
service.attach_run(channel, "drive")
with service.buffered_ingestion() as stream:
    stream.try_ingest_flows({
        "flow_name": "vehicle_metrics",
        "timestamp": datetime.now(timezone.utc),
        "channel_values": [{"channel_name": "temperature", "value": double_value(84.0)}],
    })
```

**After** — Writes one sample to the existing test run.

```python
import asyncio
from datetime import datetime, timezone
from sift_client.resources.ingestion import StreamingMode, TracingConfig
from sift_client.sift_types import (
    ChannelConfig, ChannelDataType, FlowConfig, IngestionConfigCreate,
)

async def stream_drive(run_id):
    run = await client.async_.runs.get(run_id=run_id)
    if len(run.asset_ids) != 1:
        raise ValueError("Choose a single-asset test run.")
    asset = await client.async_.assets.get(asset_id=run.asset_ids[0])
    metrics = FlowConfig(
        name="vehicle_metrics",
        channels=[ChannelConfig(name="temperature", unit="C", data_type=ChannelDataType.DOUBLE)],
    )
    async with await client.async_.ingestion.create_ingestion_config_streaming_client(
        ingestion_config=IngestionConfigCreate(asset_name=asset.name, flows=[metrics]),
        run=run_id,
        streaming_mode=StreamingMode.LIVE_ONLY,
        metrics_streaming_interval=None,
        tracing_config=TracingConfig.console_only(level="warn"),
    ) as stream:
        sample = metrics.as_flow(
            timestamp=datetime.now(timezone.utc), values={"temperature": 84.0}
        )
        await stream.send(sample)

asyncio.run(stream_drive(run_id))
```

In a running event loop, use `await stream_drive(run_id)`. Exiting `async with`
drains the queue. `LIVE_ONLY` can lose unacknowledged samples on reconnect.
Use [`StreamingMode.LIVE_WITH_BACKUPS`](../examples/stream.md#streaming-backups)
to save them to disk for replay.

- For a new run, pass `RunCreate(name="drive", client_key=unique_key)` from
  `sift_client.sift_types` with a fresh key.
- Pass `ingestion_client_key` as `client_key` on `IngestionConfigCreate`.
  Keep each flow's channel names, order, types and units unchanged.
- Use the full channel name (`motor.temperature`) if you previously set `component="motor"`.
- If `TelemetryConfig` included rules, [migrate them separately](#migrate-telemetry-rules).

| `sift_py` streaming workflow | `sift_client` example |
| --- | --- |
| Send several samples with `try_ingest_flows()` | [`await stream.batch_send(samples)`](../examples/stream.md#batch-sending) with samples built by `as_flow()` |
| Add a flow at runtime with `try_create_flow()` | [`await stream.add_new_flows([flow_config])`](../examples/stream.md#lazy-flows) before sending its first sample |
| Register flows on first use with `force_lazy_flow_creation=True` | [Auto-registration](../examples/stream.md#auto-register) with `staged_configs` to preserve units |
| Pass ordered values to `create_ingestion_request()` | [`FlowBuilderPy`](../examples/stream.md#flowbuilderpy) to build requests by channel index |

## Import CSV files

If you streamed CSV rows with `IngestionService`, pass the file paths to
`client.data_import.import_from_path()` in one call to import them into a
single run. For elapsed seconds, use `TimeFormat.RELATIVE_SECONDS` with the
same `relative_start_time` for each file. See the
[multi-file CSV example](../examples/import_files.md#import-two-files-into-one-run).

## Download channel data

For a single-asset run, look up the channels by run ID and pass the channel
objects to `get_data()`. It returns a pandas DataFrame per channel name,
indexed by timestamp.

**Before**

```python
from sift_py.data.query import ChannelQuery, DataQuery
from sift_py.data.service import DataService

async def read_temperature(async_channel, asset_name, run_name, start, end):
    query = DataQuery(
        asset_name=asset_name, start_time=start, end_time=end,
        channels=[ChannelQuery(channel_name="temperature", run_name=run_name)],
    )
    result = await DataService(async_channel).execute(query)
    return result.channel("temperature")
```

**After** — Read only. Check for exactly one match because `get_data()`
groups results by channel name.

```python
def read_temperature(run_id, start=None, end=None):
    channels = client.channels.list_(run=run_id, names=["temperature"])
    if len(channels) != 1:
        raise ValueError(f"Expected one temperature channel, found {len(channels)}.")
    frames = client.channels.get_data(
        run=run_id, channels=channels, start_time=start, end_time=end
    )
    return frames.get("temperature")

temperature = read_temperature(run_id)
```

Pass UTC datetimes for `start` (inclusive) and `end` (exclusive). If you used
`sample_ms`, resample the full-resolution DataFrame or use the [raw gRPC API](#call-a-grpc-method).
`get_data()` accepts both recorded and calculated channels.

## Migrate telemetry rules

`IngestionService` used to save `TelemetryConfig.rules` and attach the telemetry
asset automatically. With `sift_client`, manage rules separately from streaming.

**Existing rule** — Look up the saved rule by its legacy `rule_client_key`.
If you already have its ID, use `client.rules.get(rule_id=rule_id)`.

```python
rule = client.rules.get(client_key=rule_client_key)
rule_id = rule.id_
```

**Optional update** — This writes a new description and preserves the asset
and tag IDs and the live evaluation setting. Supplying a new list of IDs
replaces the previous selection.

```python
from sift_client.sift_types import RuleUpdate

rule = client.rules.update(rule, RuleUpdate(description="Review intervals above 80 °C."))
```

**Create or reuse a rule** — Choose a stable key for a new rule, such as
`f"high-temperature-{asset_id}"`. This function reuses active rules and stops
if an archived rule already owns the key. Resolve `asset_names` and `tag_names`
to `asset_ids` and `asset_tag_ids`, including the telemetry asset.

```python
from sift_client.sift_types import ChannelReference, RuleAction, RuleAnnotationType, RuleCreate

def get_or_create_temperature_rule(
    rule_client_key, asset_ids, asset_tag_ids, is_live_evaluation_enabled
):
    existing = client.rules.find(client_keys=[rule_client_key], include_archived=True)
    if existing is not None:
        if existing.is_archived:
            raise ValueError("The rule with this key is archived.")
        return existing
    draft = RuleCreate(
        name="High temperature",
        description="Review intervals above 80 °C.",
        client_key=rule_client_key,
        asset_ids=asset_ids,
        asset_tag_ids=asset_tag_ids,
        evaluate_on_live_data=is_live_evaluation_enabled,
        expression="$1 > 80",
        channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="temperature")
        ],
        action=RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[]),
    )
    return client.rules.create(draft, override_expression_validation=False)
```

Look up each asset with `client.assets.get(name=asset_name)` and each tag with
`client.tags.find(name=tag_name)`. Check for missing tags before reading `.id_`.
For external rules, set `is_external=True` and omit `client_key`.

## Evaluate rules on a run

Use the same `run_id` and saved `rule_id` for both versions. The examples
below create reports and can create annotations. To preview annotations
without saving them, use `client.rules.preview(run=run_id, rules=[rule_id])`.

**Before**

```python
from sift_py.rule.service import RuleIdentifier
from sift_py.rule_evaluation.service import RuleEvaluationService

rule = RuleIdentifier(rule_id=rule_id, name="High temperature")
report = RuleEvaluationService(channel).evaluate_against_run(
    run_id, [rule], report_name="Vehicle checks"
)
if report.wait_until_done(timeout=120):
    print(report.get_results().summaries)
```

**After** — Check the job and each rule before using the results. A timeout
raises `TimeoutError`.

```python
from sift_client.sift_types import ReportRuleStatus

job = client.reports.create_from_rules(name="Vehicle checks", run=run_id, rules=[rule_id])
if job is None:
    raise RuntimeError("No report was created.")
report = client.reports.wait_until_complete(job=job, timeout_secs=120)
if not job.is_finished:
    raise RuntimeError(f"Report job ended with status {job.job_status.name}.")
for summary in report.summaries:
    if summary.status != ReportRuleStatus.FINISHED:
        raise RuntimeError(f"Rule {summary.rule_id} ended with status {summary.status.name}.")
    print(summary)
```

For `evaluate_against_assets()` without a run, use the `EvaluateRules` RPC.

## Call a gRPC method

Keep the generated `sift.*` imports. Get the stub inside the event loop
where you await the RPC. The client manages the authenticated channel.

**Before**

```python
from sift.ping.v1.ping_pb2 import PingRequest
from sift.ping.v1.ping_pb2_grpc import PingServiceStub
from sift_py.grpc.transport import use_sift_channel

with use_sift_channel(channel_config) as channel:
    response = PingServiceStub(channel).Ping(PingRequest())
```

**After**

```python
import asyncio
from sift.ping.v1.ping_pb2 import PingRequest
from sift.ping.v1.ping_pb2_grpc import PingServiceStub

async def ping():
    stub = client.grpc_client.get_stub(PingServiceStub)
    return await stub.Ping(PingRequest())

response = asyncio.run(ping())
```

## Workflows without a direct replacement

### YAML configuration

`sift_client` has no loader for legacy YAML files. Rebuild flows, calculations
and templates with `IngestionConfigCreate`, `CalculatedChannelCreate` and
`ReportTemplateCreate` from `sift_client.sift_types`. [Migrate telemetry rules](#migrate-telemetry-rules)
separately.

### ROS bags

`sift_client` cannot import ROS bags directly. If you use `RosbagsUploadService`,
record or convert the data to MCAP with `ros2msg` schemas and `cdr` messages.
Install the `mcap` extra for your version of `sift-stack-py`. This imports
all supported topics and checks the result.

```python
from sift_client.sift_types.data_import import DataImportStatus

job = client.data_import.import_from_path("recording.mcap", asset="vehicle")
job.wait_until_complete()
result = job.get_data_import()
if result.status != DataImportStatus.SUCCEEDED:
    raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")
```

To [import a single topic](../examples/import_files.md#mcap), filter `config.data`
and stop if there are no matches. An empty selection imports all detected channels.

## Runnable examples

[Set up the examples](../examples/index.md#setup) in a test organization.
Each script runs independently. Set `RUN_ID` to an existing run ID or
[stream a sample run](../examples/stream.md) and use its printed ID.
The sample peaks at 90 °C and produces one predicted annotation above 80 °C.

- With `temperature` in °C on a single asset, [preview a draft rule](../examples/preview_rules.md)
  or [create a report from a template](../examples/report_templates.md).
  The template script finds or creates the temperature rule for that asset.
- With `velocity` in m/s, [save a calculated channel](../examples/calculated_channels.md).
- With both channels on one asset, [read channel data](../examples/read_channels.md)
  or [evaluate rules in a report](../examples/evaluate_rules.md).
