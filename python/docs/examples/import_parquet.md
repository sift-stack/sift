# Import Parquet files

Choose the layout that matches your file. After [setup](index.md#setup), run
the script from `python/`. Each script reads the `sample_data.parquet` file
in its own directory.

## One column per channel

Each row contains a timestamp and values for `speed`, `rpm` and `temperature`.
Sift detects the channels from the column names.

```sh
python examples/data_import/parquet/flat_dataset/main.py
```

```python title="examples/data_import/parquet/flat_dataset/main.py"
--8<-- "examples/data_import/parquet/flat_dataset/main.py"
```

## One channel per file

The file contains only `timestamp` and `value`. The script names the channel
`speed` and sets its units to m/s.

```sh
python examples/data_import/parquet/single_channel_per_row/single_channel/main.py
```

```python title="examples/data_import/parquet/single_channel_per_row/single_channel/main.py"
--8<-- "examples/data_import/parquet/single_channel_per_row/single_channel/main.py"
```

## One channel per row

The `channel` column identifies which channel receives the `value` in each row.

```sh
python examples/data_import/parquet/single_channel_per_row/multi_channel/main.py
```

```python title="examples/data_import/parquet/single_channel_per_row/multi_channel/main.py"
--8<-- "examples/data_import/parquet/single_channel_per_row/multi_channel/main.py"
```
