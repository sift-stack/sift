# Load telemetry YAML

Save both files in the same directory and run `python load_yaml.py`. This
example builds an ingestion config and rule drafts offline. It uses full
channel names and inline expressions.

Quote enum names such as `"On"` and `"Off"` so `yaml.safe_load()` keeps them
as strings. The `*cooling` alias reuses the channel in the flow and the rule.

```yaml title="telemetry.yaml"
--8<-- "examples/ingestion/telemetry.yaml"
```

```python title="load_yaml.py"
--8<-- "examples/ingestion/load_yaml.py"
```

Before [saving the rules](../guides/migration.md#migrate-telemetry-rules),
set their asset IDs and resolve any tags or assignees to IDs.
