"""Import an HDF5 file with the compound schema into Sift.

In this layout, each dataset is a compound (struct-like) type whose first
field is time and whose remaining fields each become a channel. Channel
name, units, and description are read from the dataset's attributes when
present; multi-value datasets emit channels named ``<dataset>.<field>``.
"""

import os
from pathlib import Path
from uuid import uuid4

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus, DataTypeKey

if __name__ == "__main__":
    client = SiftClient()
    asset_name = os.getenv("ASSET_NAME") or f"example-hdf5-{uuid4().hex[:8]}"
    path = Path(__file__).with_name("sample_data.h5")

    # Auto-detect the config and import the file. HDF5 requires the layout
    # (data_type) to be specified since the extension alone is ambiguous.
    # HDF5 timestamps aren't self-describing, so time_format defaults to
    # TimeFormat.ABSOLUTE_UNIX_NANOSECONDS; override it if your timestamps
    # are in a different format.
    import_job = client.data_import.import_from_path(
        path,
        asset=asset_name,
        data_type=DataTypeKey.HDF5_COMPOUND,
    )

    import_job.wait_until_complete()
    result = import_job.get_data_import()
    if result.status != DataImportStatus.SUCCEEDED:
        raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

    print(f"Asset name: {asset_name}")

    # If auto-detect doesn't quite match your file, inspect the config and patch
    # it before importing. Common fixes: change the time format, override a
    # channel's data type, or drop a channel that shouldn't be imported.
    #
    # from sift_client.sift_types.data_import import TimeFormat
    #
    # config = client.data_import.detect_config(
    #     path,
    #     data_type=DataTypeKey.HDF5_COMPOUND,
    # )
    # print(config)  # inspect what was auto-detected
    #
    # # Example: timestamps are unix microseconds instead of unix nanoseconds
    # config.time_format = TimeFormat.ABSOLUTE_UNIX_MICROSECONDS
    #
    # # Example: drop a channel from the import
    # config.data = [d for d in config.data if d.name != "sensors.temperature"]
    #
    # Replace the import_from_path() call above with this one.
    # import_job = client.data_import.import_from_path(path, asset=asset_name, config=config)
