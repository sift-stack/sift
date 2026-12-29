# Evaluate rules in a report

Set `RUN_ID` to the ID of the [sample run](stream.md) or a run with one
asset, `temperature` in °C and `velocity` in m/s.

```sh
python examples/reports/evaluate.py --run-id "$RUN_ID"
```

The script saves two rules and evaluates them in one report.

- The standard rule flags temperatures above 80 °C. Its client key lets
  later runs update the same rule for this asset.
- The external rule flags velocities above 5 m/s. It has no client key,
  so each run of the script creates a new rule.

The script prints open, passed and failed counts for each rule. You can
[preview the standard rule by ID](preview_rules.md) or
[use it in a report template](report_templates.md).

```python title="examples/reports/evaluate.py"
--8<-- "examples/reports/evaluate.py"
```
