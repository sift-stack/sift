# Read recorded and calculated channels

Set `RUN_ID` to the ID of the [sample run](stream.md) or a run with one
`temperature` channel in °C and one `velocity` channel in m/s.

```sh
python examples/channels/read.py --run-id "$RUN_ID"
```

`client.channels.get_data()` reads both recorded channels and evaluates a
Fahrenheit expression without saving it. The script aligns the results by
timestamp. In the sample run, the peak temperature is 90 °C (194 °F).

To include a [saved velocity calculation](calculated_channels.md) in the
same request, pass its ID.

```sh
CALC_ID='paste the calculated channel ID here'
python examples/channels/read.py --run-id "$RUN_ID" --calculated-channel-id "$CALC_ID"
```

```python title="examples/channels/read.py"
--8<-- "examples/channels/read.py"
```
