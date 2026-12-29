# Read recorded and calculated channels

Set `RUN_ID` to a run with one `temperature` channel in °C and one `velocity`
channel in m/s.

`client.channels.get_data()` reads both recorded channels and evaluates a
Fahrenheit expression without saving it. The script aligns the results by
timestamp. In the [sample run](stream.md), the peak temperature is 90 °C (194 °F).

```python title="examples/channels/read.py"
--8<-- "examples/channels/read.py"
```
