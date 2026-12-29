# Evaluate rules in a report

Set `RUN_ID` to a single-asset run with `temperature` in °C and `velocity` in m/s.

The script saves two rules and evaluates them in one report.

- The standard rule flags temperatures above 80 °C. Its client key lets
  later runs update the same rule for this asset.
- The external rule flags velocities above 5 m/s. It has no client key,
  so each run of the script creates a new rule.

The script prints open, passed and failed counts for each rule.

```python title="examples/reports/evaluate.py"
--8<-- "examples/reports/evaluate.py"
```
