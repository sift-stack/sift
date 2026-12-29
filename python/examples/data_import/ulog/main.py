"""Import a PX4 ULog flight log into Sift."""

from pathlib import Path

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus, UlogImportConfig

ASSET_NAME = "example-ulog"

client = SiftClient()
path = Path(__file__).with_name("sample_data.ulg")

# Save the firmware version and battery capacity as run metadata.
config = UlogImportConfig(
    asset_name=ASSET_NAME,
    info_keys=["ver_sw"],
    param_keys=["BAT1_CAPACITY"],
)
job = client.data_import.import_from_path(path, config=config)
job.wait_until_complete()
result = job.get_data_import()
if result.status != DataImportStatus.SUCCEEDED:
    raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

print(f"Asset name: {ASSET_NAME}")
