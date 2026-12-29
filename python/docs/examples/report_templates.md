# Create a report from a template

Set `RUN_ID` to a single-asset run with a `temperature` channel in °C.

The script creates a temperature rule if the asset doesn't have one with
the example's client key. It adds the rule to a new template, updates the
template description and generates a report. The [sample run](stream.md)
produces one open annotation above 80 °C.

```python title="examples/reports/templates.py"
--8<-- "examples/reports/templates.py"
```
