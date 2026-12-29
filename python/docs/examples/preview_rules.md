# Preview a rule

Set `RUN_ID` to a single-asset run with a `temperature` channel in °C.

The draft predicts one annotation for the interval above 80 °C in the
[sample run](stream.md). The preview prints the interval without saving a rule or
creating annotations.

```python title="examples/rules/preview.py"
--8<-- "examples/rules/preview.py"
```
