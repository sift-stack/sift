"""Stream one or more CSVs with a seconds column and a numeric column per channel."""

from __future__ import annotations

import argparse
import asyncio
from datetime import datetime, timedelta, timezone
from pathlib import Path
from uuid import uuid4

import pandas as pd
from dotenv import load_dotenv
from sift_client import SiftClient
from sift_client.resources.ingestion import StreamingMode, TracingConfig
from sift_client.sift_types import (
    ChannelConfig,
    ChannelDataType,
    FlowConfig,
    IngestionConfigCreate,
    RunCreate,
)


async def main(asset_name: str, paths: list[Path]) -> None:
    load_dotenv()
    client = SiftClient()

    # Each file can have a different sample rate. Align the channels by elapsed time.
    tables = [pd.read_csv(path, index_col="seconds") for path in paths]
    samples = pd.concat(tables, axis=1, verify_integrity=True).sort_index()
    metrics = FlowConfig(
        name="csv_metrics",
        channels=[
            ChannelConfig(name=name, data_type=ChannelDataType.DOUBLE) for name in samples.columns
        ],
    )

    # Place the final sample at the current time. Omit channels with no reading at a timestamp.
    start = datetime.now(timezone.utc) - timedelta(seconds=float(samples.index[-1]))
    flows = [
        metrics.as_flow(
            timestamp=start + timedelta(seconds=float(seconds)), values=row.dropna().to_dict()
        )
        for seconds, row in samples.iterrows()
    ]

    async with await client.async_.ingestion.create_ingestion_config_streaming_client(
        ingestion_config=IngestionConfigCreate(asset_name=asset_name, flows=[metrics]),
        run=RunCreate(name=f"{asset_name}-csv-{uuid4().hex[:8]}"),
        streaming_mode=StreamingMode.LIVE_ONLY,
        metrics_streaming_interval=None,
        tracing_config=TracingConfig.console_only(level="warn"),
    ) as stream:
        await stream.batch_send(flows)
        run_id = stream.get_run_id()

    print(f"Asset name: {asset_name}")
    print(f"Run ID: {run_id}")


if __name__ == "__main__":
    here = Path(__file__).parent
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--asset-name", default=f"example-csv-{uuid4().hex[:8]}")
    parser.add_argument(
        "paths", type=Path, nargs="*", default=[here / "vehicle.csv", here / "battery.csv"]
    )
    args = parser.parse_args()
    asyncio.run(main(args.asset_name, args.paths))
