# Sift Python examples

Start with [streaming](ingestion/stream.py) to generate a short vehicle run.
If you already have a run with one asset, `temperature` in °C and `velocity`
in m/s, skip straight to the task you want to try.

| Task | Script | Input |
| --- | --- | --- |
| Generate sample telemetry | [ingestion/stream.py](ingestion/stream.py) | No data required |
| Import two CSV files into one run | [data_import/csv/multiple_files.py](data_import/csv/multiple_files.py) | Bundled samples |
| Read recorded and calculated values | [channels/read.py](channels/read.py) | Run ID, optional calculation ID |
| Save a velocity calculation | [channels/calculated.py](channels/calculated.py) | Run ID |
| Preview annotations | [rules/preview.py](rules/preview.py) | Run ID, optional rule ID |
| Evaluate standard and external rules | [reports/evaluate.py](reports/evaluate.py) | Run ID |
| Create and use a report template | [reports/templates.py](reports/templates.py) | Run ID |

## Setup

<!-- --8<-- [start:install] -->

Install the SDK and its streaming and file import dependencies. Rule previews
and calculated channel reads require version 0.30.0 or later.

```sh
python -m pip install 'sift-stack-py[sift-stream,file-imports]>=0.30.0'
```

<!-- --8<-- [end:install] -->

`SiftClient()` uses your `sift-cli` profile or exported environment variables.
See [Credentials and profiles](../docs/guides/credentials.md) for setup.
Run the commands below from the repository's `python/` directory.

To check your connection without creating a run, try `client.ping.ping()`
as shown in the [Basic Usage notebook](../docs/examples/basic.ipynb).

**These examples write to your Sift organization.** Streaming and file imports
create assets and runs. The calculation and report examples save resources
that you can inspect after the scripts finish.

## Create a run

```sh
python examples/ingestion/stream.py
```

The script creates a vehicle run and sends eight timestamped samples of
`velocity` in m/s, `temperature` in °C and `cooling_enabled`. The motor heats
from 65 °C to 90 °C and cools to 68 °C.

Save the printed run ID for the remaining examples.

```sh
RUN_ID='paste the run ID here'
```

New runs may take a moment to become queryable.

## Read and calculate channels

```sh
python examples/channels/read.py --run-id "$RUN_ID"
python examples/channels/calculated.py --run-id "$RUN_ID"
```

`read.py` reads both recorded channels and an unsaved Fahrenheit expression.
`calculated.py` creates a saved velocity calculation and updates its units
and description. Pass the ID it prints to read all four series together in
one `client.channels.get_data()` call.

```sh
CALC_ID='paste the calculated channel ID here'
python examples/channels/read.py --run-id "$RUN_ID" --calculated-channel-id "$CALC_ID"
```

The table aligns samples by timestamp. At peak temperature you should see
90 °C, 194 °F, 12 m/s and 43.2 km/h.

## Preview rules and generate reports

```sh
python examples/rules/preview.py --run-id "$RUN_ID"
python examples/reports/evaluate.py --run-id "$RUN_ID"
```

The draft preview predicts one annotation above 80 °C without saving anything.
`evaluate.py` saves a standard temperature rule and an external velocity rule,
creates a report and prints open, passed and failed counts for each rule.
Use the standard rule's `Rule ID` to preview it alongside the draft.

```sh
RULE_ID='paste a rule ID here'
python examples/rules/preview.py --run-id "$RUN_ID" --rule-id "$RULE_ID"
python examples/reports/templates.py --run-id "$RUN_ID"
```

Both report scripts use the same client key per asset, so reruns update
the existing temperature rule. The external velocity rule has no client key.
`templates.py` creates and updates a reusable template, then generates a
report from it.

## Import multiple CSV files

Import [vehicle.csv](data_import/csv/vehicle.csv) and
[battery.csv](data_import/csv/battery.csv) into one run with a single
`import_from_path()` call. Both files use the same start time, so the battery
reading at 2.5 seconds falls between two vehicle samples. The script uses
`ASSET_NAME` if set or generates an asset name.

```sh
python examples/data_import/csv/multiple_files.py
```

<!-- --8<-- [start:metadata] -->

## Update asset metadata (optional)

Use the asset name printed by `stream.py`. An update replaces the entire
metadata map, so merge the new field with the existing ones.

```python
from sift_client import SiftClient
from sift_client.sift_types import AssetUpdate

client = SiftClient()
asset = client.assets.get(name="paste the asset name here")
metadata = {**asset.metadata, "sift_example": True}
client.assets.update(asset, AssetUpdate(metadata=metadata))
```

<!-- --8<-- [end:metadata] -->

## More examples

- [File imports](data_import/) cover CSV, HDF5, MCAP, Parquet, TDMS and ULog.
  Each script uses the sample beside it. Set `ASSET_NAME` to reuse an asset
  or leave it unset to generate a name.
- The [pytest plugin demo](pytest_plugin/README.md) shows how to record test
  steps, measurements and results. It includes intentional failures.
