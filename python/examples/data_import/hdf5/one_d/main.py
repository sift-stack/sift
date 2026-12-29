"""Import HDF5 channels that share a separate time dataset."""

from pathlib import Path

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus, DataTypeKey, TimeFormat

ASSET_NAME = "example-hdf5-one-d"

client = SiftClient()
path = Path(__file__).with_name("sample_data.h5")

job = client.data_import.import_from_path(
    path,
    asset=ASSET_NAME,
    data_type=DataTypeKey.HDF5_ONE_D,
    time_format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS,
)
job.wait_until_complete()
result = job.get_data_import()
if result.status != DataImportStatus.SUCCEEDED:
    raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

print(f"Asset name: {ASSET_NAME}")
