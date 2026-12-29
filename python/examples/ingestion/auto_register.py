"""Register flows up front or automatically on their first sample."""

import asyncio
from uuid import uuid4

from sift_client import SiftClient
from sift_client.resources.ingestion import StreamingMode, TracingConfig
from sift_client.sift_types import (
    ChannelConfig,
    ChannelDataType,
    Flow,
    FlowConfig,
    IngestionConfigCreate,
    RunCreate,
)
from sift_client.sift_types.ingestion import ChannelValue

ASSET_NAME = "example-vehicle"


async def main() -> None:
    client = SiftClient()
    motion = FlowConfig(
        name="motion",
        channels=[ChannelConfig(name="velocity", unit="m/s", data_type=ChannelDataType.DOUBLE)],
    )
    thermal = FlowConfig(
        name="thermal",
        channels=[ChannelConfig(name="temperature", unit="C", data_type=ChannelDataType.DOUBLE)],
    )
    async with await client.async_.ingestion.create_auto_register_streaming_client(
        ingestion_config=IngestionConfigCreate(asset_name=ASSET_NAME, flows=[motion]),
        staged_configs=[thermal],
        run=RunCreate(name=f"{ASSET_NAME}-auto-{uuid4().hex[:8]}"),
        streaming_mode=StreamingMode.LIVE_ONLY,
        metrics_streaming_interval=None,
        tracing_config=TracingConfig.console_only(level="warn"),
    ) as stream:
        # Motion is already registered. The first temperature sample registers thermal.
        await stream.send(motion.as_flow(values={"velocity": 9.0}))
        await stream.send(thermal.as_flow(values={"temperature": 84.0}))

        # Without a config, Sift infers the channel name and type from the sample.
        await stream.send(
            Flow(
                flow="cooling",
                channel_values=[
                    ChannelValue(name="cooling_enabled", ty=ChannelDataType.BOOL, value=True)
                ],
            )
        )
        run_id = stream.get_run_id()

    print(f"Run ID: {run_id}")


asyncio.run(main())
