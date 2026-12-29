# Python examples

Each example shows one `sift_client` task. The pages include the full Python
scripts, which also run in CI with a mocked client.

## Setup

--8<-- "examples/README.md:install"

`SiftClient()` reads credentials from your [CLI profile or environment variables](../guides/credentials.md).
The examples can create assets, runs, calculated channels, rules, templates
and reports in your organization.

Download the source archive for your `python/vX.Y.Z` tag from
[GitHub releases](https://github.com/sift-stack/sift/releases?q=python%2F).
Edit the constants at the top of the script. From the archive's `python/`
directory, run `python` followed by the path shown above the code.
This command streams sample telemetry.

```sh
python examples/ingestion/stream.py
```

## Choose an example

The [client tour](basic.ipynb) introduces assets, runs and channels in a notebook.
For tasks that need a run, use one with the channels listed on the page
or send sample data to create one.

| Task | Examples |
| --- | --- |
| Send data | [Stream telemetry](stream.md) or [import files](import_files.md) |
| Work with channels | [Read channels](read_channels.md) or [save a calculated channel](calculated_channels.md) |
| Rules and reports | [Preview a rule](preview_rules.md), [evaluate rules](evaluate_rules.md) or [use a report template](report_templates.md) |

## Next steps

- Browse the [Sift Client API][sift_client] for resources and types.
- See the [guides](../guides/index.md) for configuration or the
  [pytest plugin quickstart](../guides/pytest_plugin/quickstart.md) to record test results.
