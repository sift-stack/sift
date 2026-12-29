"""Import a Parquet (flat dataset) file into Sift."""

import os
from pathlib import Path
from uuid import uuid4

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus, DataTypeKey

if __name__ == "__main__":
    client = SiftClient()
    asset_name = os.getenv("ASSET_NAME") or f"example-parquet-{uuid4().hex[:8]}"
    path = Path(__file__).with_name("sample_data.parquet")

    # Auto-detect the config and import the file. Parquet requires the layout
    # (data_type) to be specified since the extension alone is ambiguous.
    import_job = client.data_import.import_from_path(
        path,
        asset=asset_name,
        data_type=DataTypeKey.PARQUET_FLATDATASET,
    )

    import_job.wait_until_complete()
    result = import_job.get_data_import()
    if result.status != DataImportStatus.SUCCEEDED:
        raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

    print(f"Asset name: {asset_name}")

    # If auto-detect doesn't quite match your file, inspect the config and patch
    # it before importing. Common fixes: change the time column, override a
    # column's data type, or drop a column that shouldn't be imported.
    #
    # config = client.data_import.detect_config(
    #     path,
    #     data_type=DataTypeKey.PARQUET_FLATDATASET,
    # )
    # print(config)  # inspect what was auto-detected
    #
    # # Example: drop a column from the import
    # config.data_columns = [dc for dc in config.data_columns if dc.path != "channel_0"]
    #
    # # Example: import a binary column as a bit field. detect_config can't
    # # infer the bit layout, so supply it here. Each element's index is its
    # # starting bit and bit_count is its width. Values must be bytes (or a
    # # string of 0s and 1s, or base64), not integers; convert an integer
    # # column first, e.g. pa.array([int(v).to_bytes(1, "little") for v in col],
    # # pa.binary()).
    # from sift_client.sift_types.channel import ChannelBitFieldElement, ChannelDataType
    #
    # status = config["status"]
    # status.data_type = ChannelDataType.BIT_FIELD
    # status.bit_field_elements = [
    #     ChannelBitFieldElement(name="armed", index=0, bit_count=1),
    #     ChannelBitFieldElement(name="error_code", index=1, bit_count=3),
    #     ChannelBitFieldElement(name="mode", index=4, bit_count=4),
    # ]
    #
    # Replace the import_from_path() call above with this one.
    # import_job = client.data_import.import_from_path(path, asset=asset_name, config=config)
