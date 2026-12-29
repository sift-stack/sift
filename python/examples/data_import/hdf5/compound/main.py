"""Import HDF5 records with a timestamp followed by one field per channel."""

from pathlib import Path

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus, DataTypeKey, TimeFormat

ASSET_NAME = "example-hdf5-compound"

client = SiftClient()
path = Path(__file__).with_name("sample_data.h5")

job = client.data_import.import_from_path(
    path,
    asset=ASSET_NAME,
    data_type=DataTypeKey.HDF5_COMPOUND,
    time_format=TimeFormat.ABSOLUTE_UNIX_NANOSECONDS,
)
job.wait_until_complete()
result = job.get_data_import()
if result.status != DataImportStatus.SUCCEEDED:
    raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

print(f"Asset name: {ASSET_NAME}")
