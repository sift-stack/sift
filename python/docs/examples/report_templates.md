# Create a report from a template

Run [evaluate.py](evaluate_rules.md) first. In `templates.py`, set `RUN_ID`
to the same run ID and `RULE_ID` to the standard temperature rule ID it printed.

```sh
python examples/reports/templates.py
```

The script adds the saved rule to a new template, updates its description
and generates a report. For the [sample run](stream.md), expect one open
annotation above 80 °C.

```python title="examples/reports/templates.py"
--8<-- "examples/reports/templates.py"
```
