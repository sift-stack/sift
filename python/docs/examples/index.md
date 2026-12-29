# Python examples

[Stream a short vehicle run](stream.md) and reuse its ID to explore the SDK.
You can also use an existing run with the channels listed on each page.

## Setup

--8<-- "examples/README.md:install"

Use a [CLI profile or environment variables](../guides/credentials.md) for a
test organization. These examples can create assets, runs, calculations,
rules and reports. To check your connection first, try `client.ping.ping()`
in the [client tour](basic.ipynb).

Each page includes the full script. For the scripts and sample files together,
download the source archive for the matching `python/vX.Y.Z` tag from
[GitHub releases](https://github.com/sift-stack/sift/releases?q=python%2F).
Edit the constants at the top of each script, then run it from the
archive's `python/` directory.

## Work with a run

| Task | What you'll see |
| --- | --- |
| [Stream telemetry](stream.md) | Eight samples and a new run ID |
| [Import files](import_files.md) | CSV, HDF5, MCAP, Parquet, TDMS and ULog samples |
| [Advanced streaming](ingestion.ipynb) | Dynamic flows, buffering and streaming backups |
| [Read channels](read_channels.md) | Recorded values and an inline Fahrenheit calculation |
| [Save a calculated channel](calculated_channels.md) | Velocity converted from m/s to km/h |
| [Preview a rule](preview_rules.md) | Predicted annotations without saving a rule |
| [Evaluate rules](evaluate_rules.md) | A report with standard and external rules |
| [Use a report template](report_templates.md) | A reusable temperature check |

For test results, see the [pytest plugin quickstart](../guides/pytest_plugin/quickstart.md).
