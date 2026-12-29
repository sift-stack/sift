"""Import a Parquet file containing a single channel."""

from pathlib import Path

from sift_client import SiftClient
from sift_client.sift_types.channel import ChannelDataType
from sift_client.sift_types.data_import import (
    DataImportStatus,
    ParquetSingleChannelConfig,
    ParquetSingleChannelPerRowImportConfig,
    ParquetTimeColumn,
    TimeFormat,
)

ASSET_NAME = "example-parquet-single-channel"

client = SiftClient()
path = Path(__file__).with_name("sample_data.parquet")

config = ParquetSingleChannelPerRowImportConfig(
    asset_name=ASSET_NAME,
    time_column=ParquetTimeColumn(path="timestamp", format=TimeFormat.ABSOLUTE_UNIX_MICROSECONDS),
    single_channel=ParquetSingleChannelConfig(
        data_path="value",
        name="speed",
        data_type=ChannelDataType.DOUBLE,
        units="m/s",
    ),
)

job = client.data_import.import_from_path(path, config=config)
job.wait_until_complete()
result = job.get_data_import()
if result.status != DataImportStatus.SUCCEEDED:
    raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

print(f"Asset name: {ASSET_NAME}")
