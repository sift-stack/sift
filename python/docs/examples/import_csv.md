# Import CSV files

After [setup](index.md#setup), run either example from `python/`.

## Import one file

Sift detects the `timestamp` column in `sample_data.csv` and imports the ten
remaining columns as channels.

```sh
python examples/data_import/csv/main.py
```

```python title="examples/data_import/csv/main.py"
--8<-- "examples/data_import/csv/main.py"
```

## Import two files into one run

`vehicle.csv` and `battery.csv` record different channels at different rates.
Both count seconds from the same start time, so the battery reading at
2.5 seconds falls between two vehicle samples.

Use the printed run ID to [read the vehicle channels](read_channels.md).

```sh
python examples/data_import/csv/multiple_files.py
```

```python title="examples/data_import/csv/multiple_files.py"
--8<-- "examples/data_import/csv/multiple_files.py"
```
