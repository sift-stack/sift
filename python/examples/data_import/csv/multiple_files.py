"""Import two CSV files with different sample rates into one run."""

from __future__ import annotations

import os
from datetime import datetime, timezone
from pathlib import Path
from uuid import uuid4

from dotenv import load_dotenv
from sift_client import SiftClient
from sift_client.sift_types import ChannelDataType
from sift_client.sift_types.data_import import (
    CsvDataColumn,
    CsvImportConfig,
    CsvTimeColumn,
    DataImportStatus,
    TimeFormat,
)

if __name__ == "__main__":
    load_dotenv()
    client = SiftClient()
    here = Path(__file__).parent
    asset_name = os.getenv("ASSET_NAME") or f"example-csv-{uuid4().hex[:8]}"

    # Both files record seconds from the same start. Specify the first column
    # explicitly because the small offsets aren't recognizable as timestamps.
    time_column = CsvTimeColumn(
        column=1,
        format=TimeFormat.RELATIVE_SECONDS,
        relative_start_time=datetime(2026, 1, 1, tzinfo=timezone.utc),
    )
    configs: dict[str | Path, CsvImportConfig] = {
        here / "vehicle.csv": CsvImportConfig(
            asset_name=asset_name,
            time_column=time_column,
            data_columns=[
                CsvDataColumn(
                    column=2, name="velocity", data_type=ChannelDataType.DOUBLE, units="m/s"
                ),
                CsvDataColumn(
                    column=3, name="temperature", data_type=ChannelDataType.DOUBLE, units="C"
                ),
            ],
        ),
        here / "battery.csv": CsvImportConfig(
            asset_name=asset_name,
            time_column=time_column,
            data_columns=[
                CsvDataColumn(
                    column=2, name="voltage", data_type=ChannelDataType.DOUBLE, units="V"
                ),
            ],
        ),
    }
    job = client.data_import.import_from_path(list(configs), asset=asset_name, config=configs)
    job.wait_until_complete()
    result = job.get_data_import()
    if result.status != DataImportStatus.SUCCEEDED:
        raise RuntimeError(result.error_message or f"Import ended with {result.status.name}")

    print(f"Asset name: {asset_name}")
    print(f"Run ID: {result.run_id}")
