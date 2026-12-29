"""Register a new flow when another sensor comes online."""

import asyncio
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
        run=RunCreate(name=f"{ASSET_NAME}-lazy-{uuid4().hex[:8]}"),
        streaming_mode=StreamingMode.LIVE_ONLY,
        metrics_streaming_interval=None,
        tracing_config=TracingConfig.console_only(level="warn"),
    ) as stream:
        await stream.send(thermal.as_flow(values={"temperature": 84.0}))

        # Register the cooling sensor before sending its first sample.
        cooling = FlowConfig(
            name="cooling",
            channels=[ChannelConfig(name="cooling_enabled", data_type=ChannelDataType.BOOL)],
        )
        await stream.add_new_flows([cooling])
        await stream.send(cooling.as_flow(values={"cooling_enabled": True}))
        run_id = stream.get_run_id()

    print(f"Run ID: {run_id}")


asyncio.run(main())
