# Sift Python examples

Start with [streaming](ingestion/stream.py) to generate a short vehicle run,
or use your own data. Edit the constants at the top of each script before
running it. The full workflow uses a single-asset run with `temperature`
in °C and `velocity` in m/s.

| Task | Script | Input |
| --- | --- | --- |
| Stream telemetry | [ingestion/stream.py](ingestion/stream.py) | `ASSET_NAME` |
| Import two CSV files into one run | [data_import/csv/multiple_files.py](data_import/csv/multiple_files.py) | `ASSET_NAME` and bundled samples |
| Read recorded and calculated values | [channels/read.py](channels/read.py) | `RUN_ID`, optional `CALCULATED_CHANNEL_ID` |
| Save a velocity calculation | [channels/calculated.py](channels/calculated.py) | `RUN_ID` |
| Preview annotations | [rules/preview.py](rules/preview.py) | `RUN_ID`, optional `RULE_ID` |
| Evaluate standard and external rules | [reports/evaluate.py](reports/evaluate.py) | `RUN_ID` |
| Create and use a report template | [reports/templates.py](reports/templates.py) | `RUN_ID` and `RULE_ID` |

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
as shown in the [client tour](../docs/examples/basic.ipynb).

**These examples write to your Sift organization.** Streaming and file imports
reuse the asset named by `ASSET_NAME` or create it if needed. The calculation
and report examples also save resources.

## Create a run

```sh
python examples/ingestion/stream.py
```

The script creates a vehicle run and sends eight timestamped samples of
`velocity` in m/s, `temperature` in °C and `cooling_enabled`. The motor heats
from 65 °C to 90 °C and cools to 68 °C.

Paste the printed run ID into `RUN_ID` in the scripts below. New runs may
take a moment to become queryable.

## Read and calculate channels

```sh
python examples/channels/read.py
python examples/channels/calculated.py
```

`read.py` reads both recorded channels and an unsaved Fahrenheit expression.
`calculated.py` creates a saved velocity calculation and updates its units
and description. Paste the ID it prints into `CALCULATED_CHANNEL_ID` in
`read.py` and rerun it to read all four series together.

The table aligns samples by timestamp. At peak temperature you should see
90 °C, 194 °F, 12 m/s and 43.2 km/h.

## Preview rules and generate reports

```sh
python examples/rules/preview.py
python examples/reports/evaluate.py
```

The draft preview predicts one annotation above 80 °C without saving anything.
`evaluate.py` saves a standard temperature rule and an external velocity rule,
creates a report and prints open, passed and failed counts for each rule.
Reruns reuse the temperature rule for the asset and create a new external rule.

Paste the standard rule's ID into `RULE_ID` in `templates.py` to generate
a report from a reusable template. You can also set `RULE_ID` in `preview.py`
to compare the saved rule with the draft.

```sh
python examples/reports/templates.py
```

## Import multiple CSV files

Import [vehicle.csv](data_import/csv/vehicle.csv) and
[battery.csv](data_import/csv/battery.csv) into one run with a single
`import_from_path()` call. Both files use the same start time, so the battery
reading at 2.5 seconds falls between two vehicle samples.

```sh
python examples/data_import/csv/multiple_files.py
```

<!-- --8<-- [start:metadata] -->

## Update asset metadata (optional)

Use the same `ASSET_NAME` as `stream.py`. An update replaces the entire
metadata map, so merge the new field with the existing ones.

```python
from sift_client import SiftClient
from sift_client.sift_types import AssetUpdate

ASSET_NAME = "example-vehicle"

client = SiftClient()
asset = client.assets.get(name=ASSET_NAME)
metadata = {**asset.metadata, "sift_example": True}
client.assets.update(asset, AssetUpdate(metadata=metadata))
```

<!-- --8<-- [end:metadata] -->

## More examples

- [File imports](data_import/) cover CSV, HDF5, MCAP, Parquet, TDMS and ULog.
  Each script uses the sample beside it.
- The [pytest plugin demo](pytest_plugin/README.md) shows how to record test
  steps, measurements and results. It includes intentional failures.
