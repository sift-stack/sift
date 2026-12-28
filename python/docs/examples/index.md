# Examples Directory

Start with the [runnable Python examples](https://github.com/sift-stack/sift/tree/main/python/examples#readme)
to stream a short vehicle run, read ingested and calculated channels, preview
rules and generate reports. The notebooks below cover the client interactively.

## Available Examples

- **[Basic Usage](basic.ipynb)** - Introduction to the Sift Python client, covering basic operations and API usage
- **[Data Ingestion](ingestion.ipynb)** - Learn how to ingest telemetry data into Sift using various methods
- **[Pytest Plugin Quickstart](pytest_plugin_quickstart.md)** - Guided tour of the runnable demo project under `python/examples/pytest_plugin/`

For the conceptual reference on the pytest plugin (fixtures, configuration,
report structure, and pass/fail behavior), see the
[Pytest Plugin guide](../guides/pytest_plugin/index.md).

## Running Examples Locally

To run these examples on your local machine:

1. Install the Sift Python client:
   ```bash
   pip install sift-stack-py
   ```

2. Set up your environment variables in a `.env` file next to the notebook files:
   ```bash
   SIFT_API_KEY="your-api-key"
   SIFT_GRPC_URI="your-sift-grpc-url"
   SIFT_REST_URI="your-sift-rest-url"
   ```

3. Open the notebooks in Jupyter after downloading them:
   ```bash
   jupyter notebook
   ```
