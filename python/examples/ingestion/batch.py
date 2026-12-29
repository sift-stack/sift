"""Send three timestamped samples in one batch."""

import asyncio
from datetime import datetime, timedelta, timezone
from uuid import uuid4

from sift_client import SiftClient
from sift_client.resources.ingestion import StreamingMode, TracingConfig
from sift_client.sift_types import (
    ChannelConfig,
    ChannelDataType,
    FlowConfig,
    IngestionConfigCreate,
    RunCreate,
)

ASSET_NAME = "example-vehicle"


async def main() -> None:
    client = SiftClient()
    thermal = FlowConfig(
        name="thermal",
        channels=[ChannelConfig(name="temperature", unit="C", data_type=ChannelDataType.DOUBLE)],
    )
    async with await client.async_.ingestion.create_ingestion_config_streaming_client(
        ingestion_config=IngestionConfigCreate(asset_name=ASSET_NAME, flows=[thermal]),
        run=RunCreate(name=f"{ASSET_NAME}-batch-{uuid4().hex[:8]}"),
        streaming_mode=StreamingMode.LIVE_ONLY,
        metrics_streaming_interval=None,
        tracing_config=TracingConfig.console_only(level="warn"),
    ) as stream:
        start = datetime.now(timezone.utc) - timedelta(seconds=2)
        samples = [
            thermal.as_flow(timestamp=start + timedelta(seconds=i), values={"temperature": value})
            for i, value in enumerate((65.0, 72.0, 78.0))
        ]
        await stream.batch_send(samples)
        run_id = stream.get_run_id()

    print(f"Run ID: {run_id}")


asyncio.run(main())
