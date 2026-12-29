# Read recorded and calculated channels

Set `RUN_ID` in the script to the ID of the [sample run](stream.md) or
a run with one `temperature` channel in °C and one `velocity` channel in m/s.

```sh
python examples/channels/read.py
```

`client.channels.get_data()` reads both recorded channels and evaluates a
Fahrenheit expression without saving it. The script aligns the results by
timestamp. In the sample run, the peak temperature is 90 °C (194 °F).

To include a [saved velocity calculation](calculated_channels.md) in the
same request, paste its ID into `CALCULATED_CHANNEL_ID` and rerun the script.

```python title="examples/channels/read.py"
--8<-- "examples/channels/read.py"
```
