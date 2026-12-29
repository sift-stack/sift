# Save a calculated channel

Set `RUN_ID` to a run with one `velocity` channel in m/s.

The script saves a new calculation for the asset that recorded `velocity`,
then updates its units and description. In the [sample run](stream.md),
the peak velocity of 12 m/s converts to 43.2 km/h.

```python title="examples/channels/calculated.py"
--8<-- "examples/channels/calculated.py"
```
