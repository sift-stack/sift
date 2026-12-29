# Import an MCAP recording

After [setup](index.md#setup), run this example from `python/` to import a
ROS 2 recording. Sift combines the topic and field names into channels such
as `/imu/data.angular_velocity.x` and `/battery.voltage`.

```sh
python examples/data_import/mcap/main.py
```

```python title="examples/data_import/mcap/main.py"
--8<-- "examples/data_import/mcap/main.py"
```
