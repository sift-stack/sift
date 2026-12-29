# Save a calculated channel

Set `RUN_ID` to the ID of the [sample run](stream.md) or a run with a
`velocity` channel in m/s.

```sh
python examples/channels/calculated.py --run-id "$RUN_ID"
```

The script saves a new calculation for the asset that recorded `velocity`,
then updates its units and description. Use the printed calculation ID to
[read the result alongside the original channel](read_channels.md).
The sample's peak velocity of 12 m/s converts to 43.2 km/h.

```python title="examples/channels/calculated.py"
--8<-- "examples/channels/calculated.py"
```
