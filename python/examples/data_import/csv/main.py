"""Import a CSV file into Sift."""

import os
from pathlib import Path
from uuid import uuid4

from sift_client import SiftClient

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
    # import_job = client.data_import.import_from_path(
    #     path,
    #     asset=asset_name,
    #     config=config,
    # )
    # import_job.wait_until_complete()
