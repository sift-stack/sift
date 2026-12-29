"""Import a PX4 ULog (.ulg) file into Sift.

ULog files are self-describing, so the import needs no column mapping: every
channel in the file is imported. Channel names combine the ULog message,
multi-instance index, and field, e.g. "sensor_accel_0.x".

Swap sample_data.ulg for your own .ulg flight log.
"""

import os
from pathlib import Path
from uuid import uuid4

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus

if __name__ == "__main__":
    client = SiftClient()
    asset_name = os.getenv("ASSET_NAME") or f"example-ulog-{uuid4().hex[:8]}"
    path = Path(__file__).with_name("sample_data.ulg")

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
    # it before importing. Common fixes: drop channels you don't need, rename or
    # retype a channel, set a start time for logs without a GPS fix, or pick run
    # metadata to import.
    #
    # from datetime import datetime, timezone
    #
    # config = client.data_import.detect_config(path)
    # print(config)  # inspect every detected channel
    #
    # # Example: import only the accelerometer channels
    # config.data = [d for d in config.data if d.message_name == "sensor_accel"]
    #
    # # Example: anchor the timeline at an explicit log start time; this takes
    # # precedence over the log's GPS fix and is required for logs without one
    # config.relative_start_time = datetime(2026, 1, 1, tzinfo=timezone.utc)
    #
    # # Example: import firmware version and a parameter as run metadata
    # config.info_keys = ["ver_sw"]
    # config.param_keys = ["BAT1_CAPACITY"]
    #
    # Replace the import_from_path() call above with this one.
    # import_job = client.data_import.import_from_path(path, asset=asset_name, config=config)
