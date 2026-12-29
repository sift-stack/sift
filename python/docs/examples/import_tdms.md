# Import a TDMS file

After [setup](index.md#setup), run this example from `python/` to import a
waveform. Sift uses the start time and sample interval to calculate timestamps.
To try explicit timestamps, change the filename to `sample_data_time_channel.tdms`.

```sh
python examples/data_import/tdms/main.py
```

```python title="examples/data_import/tdms/main.py"
--8<-- "examples/data_import/tdms/main.py"
```
