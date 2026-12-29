# Stream vehicle telemetry

After [setup](index.md#setup), run this command from `python/` to create
a new run on `example-vehicle`. Edit `ASSET_NAME` to use another asset.

```sh
python examples/ingestion/stream.py
```

The script sends eight samples of `velocity` (m/s), `temperature` (°C) and
`cooling_enabled`. Cooling turns on when the temperature rises above 80 °C.

Paste the printed ID into `RUN_ID` in the [channel](read_channels.md) or
[rule preview](preview_rules.md) script. New runs may take a moment to appear.

```python title="examples/ingestion/stream.py"
--8<-- "examples/ingestion/stream.py"
```

--8<-- "examples/README.md:metadata"
