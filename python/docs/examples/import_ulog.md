# Import a PX4 ULog flight log

After [setup](index.md#setup), run this example from `python/` to import
`sample_data.ulg`. Look for channels such as `sensor_accel_0.x` in the run.
For logs without a GPS fix, set `relative_start_time` to the start of the log.

```sh
python examples/data_import/ulog/main.py
```

```python title="examples/data_import/ulog/main.py"
--8<-- "examples/data_import/ulog/main.py"
```
