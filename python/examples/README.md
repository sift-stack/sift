# Sift Python examples

Start with [streaming](ingestion/stream.py) to generate a short vehicle run.
If you already have a run with one asset, `temperature` in °C and `velocity`
in m/s, skip straight to the task you want to try.

| Task | Script | Input |
| --- | --- | --- |
| Check connectivity or update asset metadata | [getting_started/main.py](getting_started/main.py) | Optional asset name |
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

**These examples write to your Sift organization.** The streaming scripts
create assets and runs. The calculation and report examples save resources
that you can inspect after the scripts finish.

## Create a run

```sh
python examples/getting_started/main.py
python examples/ingestion/stream.py
```

The first command pings Sift. The second streams `velocity` in m/s and
`temperature` in °C, registers a new `cooling_enabled` channel on the open
stream and exits. It sends eight timestamped samples immediately. The motor
heats from 65 °C to 90 °C, then cools to 68 °C.

Copy the printed asset name and run ID into the shell variables below. The
optional `--asset-name` argument to `getting_started/main.py` sets the
`sift_example` metadata field to `true` and preserves the other fields.

```sh
ASSET_NAME='paste the asset name here'
RUN_ID='paste the run ID here'
python examples/getting_started/main.py --asset-name "$ASSET_NAME"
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

## More examples

- [File imports](data_import/) upload entire CSV, HDF5, MCAP, Parquet, TDMS
  or ULog files. Set `ASSET_NAME` and the three connection variables in
  `examples/.env`. From the directory containing the sample file, install
  `requirements.txt` and run `python main.py`.
- The [pytest plugin demo](pytest_plugin/README.md) shows how to record test
  steps, measurements and results. It includes intentional failures.
