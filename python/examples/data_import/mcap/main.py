"""Import one ROS 2 topic from an MCAP file."""

from pathlib import Path

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus, McapImportConfig

ASSET_NAME = "example-mcap"
TOPIC = "/imu/data"

client = SiftClient()
path = Path(__file__).with_name("sample_data.mcap")

config = client.data_import.detect_config(path)
if not isinstance(config, McapImportConfig):
    raise TypeError(f"Expected McapImportConfig, got {type(config).__name__}")

config.data = [channel for channel in config.data if channel.topic == TOPIC]
# An empty selection would import every topic.
if not config.data:
    raise ValueError(f"No channels found for {TOPIC}")

job = client.data_import.import_from_path(path, asset=ASSET_NAME, config=config)
job.wait_until_complete()
result = job.get_data_import()
if result.status != DataImportStatus.SUCCEEDED:
    raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

print(f"Asset name: {ASSET_NAME}")
