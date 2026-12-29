"""Import a Parquet file with multiple channels (one channel per row) into Sift."""

import os
from pathlib import Path
from uuid import uuid4

from sift_client import SiftClient
from sift_client.sift_types.data_import import (
    DataImportStatus,
    ParquetMultiChannelConfig,
    ParquetSingleChannelPerRowImportConfig,
    ParquetTimeColumn,
    TimeFormat,
)

if __name__ == "__main__":
    client = SiftClient()
    asset_name = os.getenv("ASSET_NAME") or f"example-parquet-{uuid4().hex[:8]}"
    path = Path(__file__).with_name("sample_data.parquet")

    # SCPR requires declaring the channel layout explicitly. Here each row
    # identifies its channel via a name column, so set multi_channel with the
    # name and value column paths.
    config = ParquetSingleChannelPerRowImportConfig(
        asset_name=asset_name,
        # The sample's timestamp column stores microseconds since the Unix epoch.
        time_column=ParquetTimeColumn(
            path="timestamp", format=TimeFormat.ABSOLUTE_UNIX_MICROSECONDS
        ),
        multi_channel=ParquetMultiChannelConfig(
            name_path="channel",
            data_path="value",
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
