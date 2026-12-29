# Preview a rule

Set `RUN_ID` to the ID of the [sample run](stream.md) or a run with one
asset and a `temperature` channel in °C.

```sh
python examples/rules/preview.py --run-id "$RUN_ID"
```

The draft predicts one annotation for the interval above 80 °C in the
sample run. The preview prints the interval without saving a rule or
creating annotations.

To compare the draft with a saved rule, use the standard rule ID from
[rule evaluation](evaluate_rules.md).

```sh
RULE_ID='paste the rule ID here'
python examples/rules/preview.py --run-id "$RUN_ID" --rule-id "$RULE_ID"
```

```python title="examples/rules/preview.py"
--8<-- "examples/rules/preview.py"
```
