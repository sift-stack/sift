# Import HDF5 files

Choose the layout that matches your file. Each script sets `data_type` to tell
Sift where to find timestamps and values. After [setup](index.md#setup), run
the script from `python/`.

## Separate time and value datasets

The three channels in this sample share a single `timestamp` dataset.

```sh
python examples/data_import/hdf5/one_d/main.py
```

```python title="examples/data_import/hdf5/one_d/main.py"
--8<-- "examples/data_import/hdf5/one_d/main.py"
```

## Two columns per dataset

Each sensor stores timestamps in the first column and values in the second.

```sh
python examples/data_import/hdf5/two_d/main.py
```

```python title="examples/data_import/hdf5/two_d/main.py"
--8<-- "examples/data_import/hdf5/two_d/main.py"
```

## Compound records

Each record in `sensors` contains a timestamp, voltage, current and temperature.
The three measurements become separate channels.

```sh
python examples/data_import/hdf5/compound/main.py
```

```python title="examples/data_import/hdf5/compound/main.py"
--8<-- "examples/data_import/hdf5/compound/main.py"
```
