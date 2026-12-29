"""Import a ROS 2 recording from an MCAP file."""

from pathlib import Path

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus

ASSET_NAME = "example-mcap"

client = SiftClient()
path = Path(__file__).with_name("sample_data.mcap")

job = client.data_import.import_from_path(path, asset=ASSET_NAME)
job.wait_until_complete()
result = job.get_data_import()
if result.status != DataImportStatus.SUCCEEDED:
    raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

print(f"Asset name: {ASSET_NAME}")
