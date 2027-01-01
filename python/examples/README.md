# Sift Python examples

Each script runs independently. Choose a task and edit the constants at
the top of its script.

## Setup

<!-- --8<-- [start:install] -->

If you still use `sift_py`, keep v0.29.1 when installing the streaming and file import extras.

```sh
python -m pip install "sift-stack-py[sift-stream,file-imports]==0.29.1"
```

Otherwise, install the SDK with the same extras.

```sh
python -m pip install "sift-stack-py[sift-stream,file-imports]>=0.29.1"
```

<!-- --8<-- [end:install] -->

`SiftClient()` uses your `sift-cli` profile or exported environment variables.
See [Credentials and profiles](../docs/guides/credentials.md) for setup.

To check your connection, try `client.ping.ping()` as shown in the
[client tour](../docs/examples/basic.ipynb).

**These examples write to your Sift organization.** They can create assets,
runs, calculated channels, rules, templates and reports.

From the repository's `python/` directory, run `python` followed by the script
path. This command streams sample telemetry.

```sh
python examples/ingestion/stream.py
```

## Send data

- [Stream telemetry](ingestion/stream.py) sends eight samples of velocity,
  temperature and cooling status to a new run on `example-vehicle`.
  New runs may take a moment to appear.
- [Import files](data_import/) includes CSV, HDF5, MCAP, Parquet, TDMS and
  ULog samples. The [multi-file CSV example](data_import/csv/multiple_files.py)
  combines two files in one run.

For more streaming options, try [FlowBuilderPy](ingestion/flow_builder.py),
[batch sending](ingestion/batch.py), [lazy flows](ingestion/lazy_flows.py),
[auto-registration](ingestion/auto_register.py) or [disk backups](ingestion/backups.py).

## Work with channels

Set `RUN_ID` to any run with the channels listed below. You can also use the
sample run from the streaming example.

| Script | Input | Result |
| --- | --- | --- |
| [Read channels](channels/read.py) | `temperature` (°C) and `velocity` (m/s) | Recorded values and an inline Fahrenheit calculation |
| [Save a calculation](channels/calculated.py) | `velocity` (m/s) | A saved channel in km/h |

## Rules and reports

Set `RUN_ID` to a single-asset run with `temperature` in °C.

- [Preview a rule](rules/preview.py) predicts annotations above 80 °C without saving anything.
- [Evaluate rules](reports/evaluate.py) also needs `velocity` in m/s. It saves a
  temperature rule and an external velocity rule, then evaluates both in one report.
- [Use a report template](reports/templates.py) creates a temperature rule if
  needed and generates a report from a new template.

<!-- --8<-- [start:metadata] -->

## Update asset metadata (optional)

Set `ASSET_NAME` to an existing asset. An update replaces the entire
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

## Record test results

The [pytest plugin demo](pytest_plugin/README.md) records test steps,
measurements and results. It includes intentional failures.
