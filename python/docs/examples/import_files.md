# Import files

[`import_from_path()`][sift_client.resources.DataImportAPI.import_from_path]
supports [CSV](#csv), [HDF5](#hdf5), [MCAP](#mcap), [Parquet](#parquet),
[TDMS](#tdms), [ULog](#ulog) and Chapter 10 (`.ch10`, `.c10`). For HDF5
and Parquet, pass `data_type` when detecting the configuration because
the extension alone doesn't identify the layout.

Each script reads the samples beside it. Edit `ASSET_NAME` to use a different
asset. For a single file, you can pass `compression="gzip"` to compress the
upload using temporary disk space. For your own files, you can
[adjust the detected configuration](#adjust-the-detected-configuration).

## CSV

### Import one file

Sift detects the `timestamp` column in `sample_data.csv` and imports the ten
remaining columns as channels.

```python title="examples/data_import/csv/main.py"
--8<-- "examples/data_import/csv/main.py"
```

### Import two files into one run

`vehicle.csv` and `battery.csv` record different channels at different rates.
Both count seconds from the same start time, so the battery reading at
2.5 seconds falls between two vehicle samples. Use the printed run ID to
[read the vehicle channels](read_channels.md).

```python title="examples/data_import/csv/multiple_files.py"
--8<-- "examples/data_import/csv/multiple_files.py"
```

## HDF5

HDF5 timestamps don't specify their units. Each example sets `time_format`
to match the sample's Unix timestamps in nanoseconds.

### Separate time and value datasets

The three channels in this sample share a single `timestamp` dataset.

```python title="examples/data_import/hdf5/one_d/main.py"
--8<-- "examples/data_import/hdf5/one_d/main.py"
```

### Two columns per dataset

Each sensor stores timestamps in the first column and values in the second.

```python title="examples/data_import/hdf5/two_d/main.py"
--8<-- "examples/data_import/hdf5/two_d/main.py"
```

### Compound records

Each record in `sensors` contains a timestamp, voltage, current and temperature.
The three measurements become separate channels.

```python title="examples/data_import/hdf5/compound/main.py"
--8<-- "examples/data_import/hdf5/compound/main.py"
```

## MCAP

This ROS 2 recording includes `/imu/data` and `/battery`. The script filters
the detected channels to import only the acceleration and angular velocity
fields on `/imu/data`. Change `TOPIC` to select a different topic.

```python title="examples/data_import/mcap/main.py"
--8<-- "examples/data_import/mcap/main.py"
```

## Parquet

### One column per channel

Each row contains a timestamp and values for `speed`, `rpm` and `temperature`.
Sift detects the channels from the column names.

```python title="examples/data_import/parquet/flat_dataset/main.py"
--8<-- "examples/data_import/parquet/flat_dataset/main.py"
```

### One channel per file

The file contains only `timestamp` and `value`. The script names the channel
`speed` and sets its units to m/s.

```python title="examples/data_import/parquet/single_channel_per_row/single_channel/main.py"
--8<-- "examples/data_import/parquet/single_channel_per_row/single_channel/main.py"
```

### One channel per row

The `channel` column identifies which channel receives the `value` in each row.

```python title="examples/data_import/parquet/single_channel_per_row/multi_channel/main.py"
--8<-- "examples/data_import/parquet/single_channel_per_row/multi_channel/main.py"
```

## TDMS

Sift uses the waveform start time and sample interval to calculate timestamps.
Set `import_file_properties=True` to save the file's name, date and description
as run metadata.

```python title="examples/data_import/tdms/main.py"
--8<-- "examples/data_import/tdms/main.py"
```

## ULog

The script imports a PX4 flight log and saves the firmware version and
battery capacity as run metadata. Without a GPS fix, the import fails
unless you set `relative_start_time` on `UlogImportConfig` to the log's
start time.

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
