"""Import a Parquet file with one channel per row."""

from pathlib import Path

from sift_client import SiftClient
from sift_client.sift_types.data_import import (
    DataImportStatus,
    ParquetMultiChannelConfig,
    ParquetSingleChannelPerRowImportConfig,
    ParquetTimeColumn,
    TimeFormat,
)

ASSET_NAME = "example-parquet-multi-channel"

client = SiftClient()
path = Path(__file__).with_name("sample_data.parquet")

config = ParquetSingleChannelPerRowImportConfig(
    asset_name=ASSET_NAME,
    time_column=ParquetTimeColumn(path="timestamp", format=TimeFormat.ABSOLUTE_UNIX_MICROSECONDS),
    multi_channel=ParquetMultiChannelConfig(name_path="channel", data_path="value"),
)

job = client.data_import.import_from_path(path, config=config)
job.wait_until_complete()
result = job.get_data_import()
if result.status != DataImportStatus.SUCCEEDED:
    raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

print(f"Asset name: {ASSET_NAME}")
