"""Import a CSV file into Sift."""

import os
from pathlib import Path
from uuid import uuid4

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus

if __name__ == "__main__":
    client = SiftClient()
    asset_name = os.getenv("ASSET_NAME") or f"example-csv-{uuid4().hex[:8]}"
    path = Path(__file__).with_name("sample_data.csv")

    # Auto-detect the config and import the file.
    import_job = client.data_import.import_from_path(
        path,
        asset=asset_name,
    )

    import_job.wait_until_complete()
    result = import_job.get_data_import()
    if result.status != DataImportStatus.SUCCEEDED:
        raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

    print(f"Asset name: {asset_name}")

    # If auto-detect doesn't quite match your file, inspect the config and patch
    # it before importing. Common fixes: override a column's data type, change
    # the time column or format, or drop a column that shouldn't be imported.
    #
    # config = client.data_import.detect_config(path)
    # print(config)  # inspect what was auto-detected
    #
    # # Example: drop a column from the import
    # config.data_columns = [dc for dc in config.data_columns if dc.name != "channel_0"]
    #
    # Replace the import_from_path() call above with this one.
    # import_job = client.data_import.import_from_path(path, asset=asset_name, config=config)
