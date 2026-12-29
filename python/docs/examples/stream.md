# Stream vehicle telemetry

After [setup](index.md#setup), run this command from `python/` to create
a sample asset and run in Sift.

```sh
python examples/ingestion/stream.py
```

The script sends eight samples of `velocity` (m/s), `temperature` (°C) and
`cooling_enabled`. Cooling turns on when the temperature rises above 80 °C.

Save the printed run ID to [read channels](read_channels.md) or
[preview a rule](preview_rules.md). New runs may take a moment to appear.

```sh
RUN_ID='paste the run ID here'
```

```python title="examples/ingestion/stream.py"
--8<-- "examples/ingestion/stream.py"
```

--8<-- "examples/README.md:metadata"
