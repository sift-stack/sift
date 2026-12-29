# Stream telemetry

Each script creates a new run on `example-vehicle`. Edit `ASSET_NAME` to use
another asset. You can run any example on this page independently.

The first script sends eight samples of `velocity` (m/s), `temperature` (°C)
and `cooling_enabled`. Cooling turns on above 80 °C. This run works with the
[channel](read_channels.md) and [rule preview](preview_rules.md) examples.
New runs may take a moment to appear.

```python title="examples/ingestion/stream.py"
--8<-- "examples/ingestion/stream.py"
```

## FlowBuilderPy

For high-frequency data, look up each channel's index once in the flow
descriptor. `FlowBuilderPy` builds a request by index, and `try_send_requests()`
queues it without waiting for capacity. A full queue raises an error.

```python title="examples/ingestion/flow_builder.py"
--8<-- "examples/ingestion/flow_builder.py"
```

## Batch sending

Use `batch_send()` when several samples are ready together. Each sample keeps
its own timestamp, so these three readings appear one second apart.

```python title="examples/ingestion/batch.py"
--8<-- "examples/ingestion/batch.py"
```

## Lazy flows

If a sensor comes online after streaming starts, call `add_new_flows()`
before sending its first reading. Both sensors contribute to the same run.

```python title="examples/ingestion/lazy_flows.py"
--8<-- "examples/ingestion/lazy_flows.py"
```

## Auto-register

The auto-register client supports three ways to define a flow.

- `motion` is ready when the stream opens.
- `thermal` is staged. Its first sample registers the flow with its units.
- `cooling` has no configuration. The client infers channel names and types
  from the first sample. Use a staged configuration to preserve units and descriptions.

```python title="examples/ingestion/auto_register.py"
--8<-- "examples/ingestion/auto_register.py"
```

## Streaming backups

`LIVE_ONLY` streams directly to Sift. `LIVE_WITH_BACKUPS` also writes samples
to disk so the client can replay them after a delivery failure. Set `BACKUP_DIR`
to a writable directory. By default, the client removes backup files after Sift
acknowledges the data.

```python title="examples/ingestion/backups.py"
--8<-- "examples/ingestion/backups.py"
```

--8<-- "examples/README.md:metadata"
