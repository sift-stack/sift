"""Import a TDMS file into Sift."""

import os
from pathlib import Path
from uuid import uuid4

from sift_client import SiftClient
from sift_client.sift_types.data_import import DataImportStatus

if __name__ == "__main__":
    client = SiftClient()
    asset_name = os.getenv("ASSET_NAME") or f"example-tdms-{uuid4().hex[:8]}"
    path = Path(__file__).with_name("sample_data_waveform.tdms")

    # Auto-detect the config and import the file. The same call works on both
    # TDMS timing layouts: waveform timing (wf_start_time/wf_increment) and
    # explicit time channels. Swap in `sample_data_time_channel.tdms` to try
    # the other layout. Channel names are emitted as <group>.<channel>.
    import_job = client.data_import.import_from_path(
        path,
        asset=asset_name,
        compression="gzip",  # Optional. Uses temporary disk space.
    )

    import_job.wait_until_complete()
    result = import_job.get_data_import()
    if result.status != DataImportStatus.SUCCEEDED:
        raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

    print(f"Asset name: {asset_name}")

    # If auto-detect doesn't quite match your file, inspect the config and patch
    # it before importing. Common fixes: skip channels without timing info,
    # drop a channel that shouldn't be imported, or override the time format.
    #
    # from sift_client.sift_types.data_import import TdmsFallbackMethod
    #
    # config = client.data_import.detect_config(path)
    # print(config)  # inspect what was auto-detected
    #
    # # Example: skip channels that lack timing information instead of failing
    # config.fallback_method = TdmsFallbackMethod.IGNORE_ERROR
    #
    # # Example: drop a channel from the import
    # config.data = [d for d in config.data if d.name != "Measurements.channel_0"]
    #
    # Replace the import_from_path() call above with this one.
    # import_job = client.data_import.import_from_path(path, asset=asset_name, config=config)
