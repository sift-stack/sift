# Create a report from a template

Set `RUN_ID` to the ID of the [sample run](stream.md) or a run with one
asset and a `temperature` channel in °C.

```sh
python examples/reports/templates.py --run-id "$RUN_ID"
```

The script creates or updates the same temperature rule as the
[rule evaluation example](evaluate_rules.md). It creates a reusable template,
updates its description and generates a report. For the sample run, expect
one open annotation above 80 °C.

```python title="examples/reports/templates.py"
--8<-- "examples/reports/templates.py"
```
