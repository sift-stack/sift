# Import files

[CSV](#csv) · [HDF5](#hdf5) · [MCAP](#mcap) · [Parquet](#parquet) · [TDMS](#tdms) · [ULog](#ulog)

After [setup](index.md#setup), run an example from `python/`. Each script reads
the sample files beside it. Edit `ASSET_NAME` at the top to use a different
asset. When importing your own files, you can
[adjust the detected configuration](#adjust-the-detected-configuration).

## CSV

### Import one file

Sift detects the `timestamp` column in `sample_data.csv` and imports the ten
remaining columns as channels.

```sh
python examples/data_import/csv/main.py
```

```python title="examples/data_import/csv/main.py"
--8<-- "examples/data_import/csv/main.py"
```

### Import two files into one run

`vehicle.csv` and `battery.csv` record different channels at different rates.
Both count seconds from the same start time, so the battery reading at
2.5 seconds falls between two vehicle samples. Use the printed run ID to
[read the vehicle channels](read_channels.md).

```sh
python examples/data_import/csv/multiple_files.py
```

```python title="examples/data_import/csv/multiple_files.py"
--8<-- "examples/data_import/csv/multiple_files.py"
```

## HDF5

Set `data_type` to match the layout of your file. The examples use Unix
timestamps in nanoseconds. For other timestamps, set `time_format` when
calling `detect_config()`.

### Separate time and value datasets

The three channels in this sample share a single `timestamp` dataset.

```sh
python examples/data_import/hdf5/one_d/main.py
```

```python title="examples/data_import/hdf5/one_d/main.py"
--8<-- "examples/data_import/hdf5/one_d/main.py"
```

### Two columns per dataset

Each sensor stores timestamps in the first column and values in the second.

```sh
python examples/data_import/hdf5/two_d/main.py
```

```python title="examples/data_import/hdf5/two_d/main.py"
--8<-- "examples/data_import/hdf5/two_d/main.py"
```

### Compound records

Each record in `sensors` contains a timestamp, voltage, current and temperature.
The three measurements become separate channels.

```sh
python examples/data_import/hdf5/compound/main.py
```

```python title="examples/data_import/hdf5/compound/main.py"
--8<-- "examples/data_import/hdf5/compound/main.py"
```

## MCAP

This ROS 2 recording uses `ros2msg` schemas and CDR messages. Sift combines
the topic and field names into channels such as `/imu/data.angular_velocity.x`
and `/battery.voltage`.

```sh
python examples/data_import/mcap/main.py
```

```python title="examples/data_import/mcap/main.py"
--8<-- "examples/data_import/mcap/main.py"
```

## Parquet

### One column per channel

Each row contains a timestamp and values for `speed`, `rpm` and `temperature`.
Sift detects the channels from the column names.

```sh
python examples/data_import/parquet/flat_dataset/main.py
```

```python title="examples/data_import/parquet/flat_dataset/main.py"
--8<-- "examples/data_import/parquet/flat_dataset/main.py"
```

### One channel per file

The file contains only `timestamp` and `value`. The script names the channel
`speed` and sets its units to m/s.

```sh
python examples/data_import/parquet/single_channel_per_row/single_channel/main.py
```

```python title="examples/data_import/parquet/single_channel_per_row/single_channel/main.py"
--8<-- "examples/data_import/parquet/single_channel_per_row/single_channel/main.py"
```

### One channel per row

The `channel` column identifies which channel receives the `value` in each row.

```sh
python examples/data_import/parquet/single_channel_per_row/multi_channel/main.py
```

```python title="examples/data_import/parquet/single_channel_per_row/multi_channel/main.py"
--8<-- "examples/data_import/parquet/single_channel_per_row/multi_channel/main.py"
```

## TDMS

Sift uses the waveform start time and sample interval to calculate timestamps.
To try explicit timestamps, change the filename to `sample_data_time_channel.tdms`.

```sh
python examples/data_import/tdms/main.py
```

```python title="examples/data_import/tdms/main.py"
--8<-- "examples/data_import/tdms/main.py"
```

## ULog

Import a PX4 flight log and look for channels such as `sensor_accel_0.x`.
For logs without a GPS fix, pass the log start time as `relative_start_time`
to `detect_config()`.

```sh
python examples/data_import/ulog/main.py
```

```python title="examples/data_import/ulog/main.py"
--8<-- "examples/data_import/ulog/main.py"
```

## Adjust the detected configuration

Use `detect_config()` to inspect or change the settings before importing.
For HDF5 and flat Parquet files, pass the same `data_type` as in the example.
If the script already defines `config`, edit it directly.

To skip `channel_0` in the [single CSV example](#import-one-file), replace
the `import_from_path()` line with the following code. Keep the job status
check that follows it.

```python
config = client.data_import.detect_config(path)
config.data_columns = [column for column in config.data_columns if column.name != "channel_0"]
job = client.data_import.import_from_path(path, asset=ASSET_NAME, config=config)
```
