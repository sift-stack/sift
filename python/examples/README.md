# Sift Python examples

Start with [streaming](ingestion/stream.py) to generate a short vehicle run.
If you already have a run with one asset, `temperature` in °C and `velocity`
in m/s, skip straight to the task you want to try.

| Task | Script | Input |
| --- | --- | --- |
| Generate sample telemetry | [ingestion/stream.py](ingestion/stream.py) | No data required |
| Stream one or more CSV files | [ingestion/stream_csv.py](ingestion/stream_csv.py) | Bundled samples or file paths |
| Read recorded and calculated values | [channels/read.py](channels/read.py) | Run ID, optional calculation ID |
| Save a velocity calculation | [channels/calculated.py](channels/calculated.py) | Run ID |
| Preview annotations | [rules/preview.py](rules/preview.py) | Run ID, optional rule ID |
| Evaluate standard and external rules | [reports/evaluate.py](reports/evaluate.py) | Run ID |
| Create and use a report template | [reports/templates.py](reports/templates.py) | Run ID |

## Setup

Run these commands from the repository's `python/` directory in a virtual
environment. Installing the checkout gives you the same client version as the
examples.

```sh
python -m pip install -e '.[sift-stream]' python-dotenv
cp examples/.env.example examples/.env
```

Fill in `SIFT_API_KEY`, `SIFT_GRPC_URI` and `SIFT_REST_URI` for a test
organization. If you've already configured a Sift CLI profile or exported these
variables, you can skip the `.env` file for the vehicle examples.

To check your connection without creating a run, try `client.ping.ping()`
as shown in the [Basic Usage notebook](../docs/examples/basic.ipynb).

**These examples write to your Sift organization.** The streaming scripts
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

`templates.py` creates its own temperature rule, creates and updates a
reusable template, then generates a report from it.

## Stream CSV rows

The CSV example creates a separate run. Each file has a `seconds` column for
elapsed time and one or more numeric channels. With no arguments it combines
[vehicle.csv](ingestion/vehicle.csv) and [battery.csv](ingestion/battery.csv)
by elapsed time and sends a batch. You can also pass a single file or multiple
files with distinct channel names.

```sh
python examples/ingestion/stream_csv.py
python examples/ingestion/stream_csv.py examples/ingestion/vehicle.csv
```

## Update asset metadata (optional)

Use the asset name printed by `stream.py`. An update replaces the entire
metadata map, so merge the new field with the existing ones.

```python
from dotenv import load_dotenv
from sift_client import SiftClient
from sift_client.sift_types import AssetUpdate

load_dotenv("examples/.env")
client = SiftClient()
asset = client.assets.get(name="paste the asset name here")
metadata = {**asset.metadata, "sift_example": True}
client.assets.update(asset, AssetUpdate(metadata=metadata))
```

## More examples

- [File imports](data_import/) upload entire CSV, HDF5, MCAP, Parquet, TDMS
  or ULog files. Set `ASSET_NAME` and the three connection variables in
  `examples/.env`. From the directory containing the sample file, install
  `requirements.txt` and run `python main.py`.
- The [pytest plugin demo](pytest_plugin/README.md) shows how to record test
  steps, measurements and results. It includes intentional failures.
