"""Import a TDMS waveform into Sift."""

from pathlib import Path

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus, TdmsImportConfig

ASSET_NAME = "example-tdms"

client = SiftClient()
path = Path(__file__).with_name("sample_data_waveform.tdms")

# Save the file's properties as run metadata.
config = TdmsImportConfig(asset_name=ASSET_NAME, import_file_properties=True)
job = client.data_import.import_from_path(path, config=config)
job.wait_until_complete()
result = job.get_data_import()
if result.status != DataImportStatus.SUCCEEDED:
    raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

print(f"Asset name: {ASSET_NAME}")
