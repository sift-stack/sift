"""Import a Parquet file containing a single channel into Sift."""

import os
from pathlib import Path
from uuid import uuid4

from sift_client import SiftClient
from sift_client.sift_types.channel import ChannelDataType
from sift_client.sift_types.data_import import (
    DataImportStatus,
    ParquetSingleChannelConfig,
    ParquetSingleChannelPerRowImportConfig,
    ParquetTimeColumn,
    TimeFormat,
)

if __name__ == "__main__":
    client = SiftClient()
    asset_name = os.getenv("ASSET_NAME") or f"example-parquet-{uuid4().hex[:8]}"
    path = Path(__file__).with_name("sample_data.parquet")

    # SCPR requires declaring the channel layout explicitly. Here the whole file
    # is one channel, so set single_channel with its name, data type, and units.
    config = ParquetSingleChannelPerRowImportConfig(
        asset_name=asset_name,
        # The sample's timestamp column stores microseconds since the Unix epoch.
        time_column=ParquetTimeColumn(
            path="timestamp", format=TimeFormat.ABSOLUTE_UNIX_MICROSECONDS
        ),
        single_channel=ParquetSingleChannelConfig(
            data_path="value",
            name="speed",
            data_type=ChannelDataType.DOUBLE,
            units="m/s",
        ),
    )

    import_job = client.data_import.import_from_path(
        path,
        config=config,
    )

    import_job.wait_until_complete()
    result = import_job.get_data_import()
    if result.status != DataImportStatus.SUCCEEDED:
        raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

    print(f"Asset name: {asset_name}")
