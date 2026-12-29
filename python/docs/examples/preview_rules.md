# Preview a rule

Set `RUN_ID` in the script to the ID of the [sample run](stream.md) or
a single-asset run with a `temperature` channel in °C.

```sh
python examples/rules/preview.py
```

The draft predicts one annotation for the interval above 80 °C in the
sample run. The preview prints the interval without saving a rule or
creating annotations.

To compare the draft with a saved rule, paste the standard rule ID from
[rule evaluation](evaluate_rules.md) into `RULE_ID` and rerun the script.

```python title="examples/rules/preview.py"
--8<-- "examples/rules/preview.py"
```
