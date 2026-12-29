"""Build telemetry requests with a channel index from the flow descriptor."""

import asyncio
from time import time_ns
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
from sift_stream_bindings import FlowBuilderPy, TimeValuePy, ValuePy

ASSET_NAME = "example-vehicle"


async def main() -> None:
    client = SiftClient()
    thermal = FlowConfig(
        name="thermal",
        channels=[ChannelConfig(name="temperature", unit="C", data_type=ChannelDataType.DOUBLE)],
    )
    async with await client.async_.ingestion.create_ingestion_config_streaming_client(
        ingestion_config=IngestionConfigCreate(asset_name=ASSET_NAME, flows=[thermal]),
        run=RunCreate(name=f"{ASSET_NAME}-builder-{uuid4().hex[:8]}"),
        streaming_mode=StreamingMode.LIVE_ONLY,
        metrics_streaming_interval=None,
        tracing_config=TracingConfig.console_only(level="warn"),
    ) as stream:
        run_id = stream.get_run_id()
        descriptor = stream.get_flow_descriptor(thermal.name)
        temperature = descriptor.mapping()["temperature"]

        # Reuse the index. Each request consumes its builder.
        for value in (65.0, 72.0, 78.0):
            builder = FlowBuilderPy(descriptor)
            builder.attach_run_id(run_id)
            builder.set(temperature, ValuePy.Double(value))
            request = builder.request(TimeValuePy.from_timestamp_nanos(time_ns()))
            stream.try_send_requests([request])

    print(f"Run ID: {run_id}")


asyncio.run(main())
