"""Stream a short vehicle run for the channel, rule and report examples."""

import argparse
import asyncio
from datetime import datetime, timedelta, timezone
from uuid import uuid4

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

# One (velocity, temperature) pair per second. The motor heats past 80 C and cools down.
SAMPLES = [(0, 65), (3, 72), (6, 78), (9, 84), (12, 90), (9, 86), (6, 76), (3, 68)]


async def main(asset_name: str) -> None:
    load_dotenv()
    client = SiftClient()
    metrics = FlowConfig(
        name="vehicle_metrics",
        channels=[
            ChannelConfig(name="velocity", unit="m/s", data_type=ChannelDataType.DOUBLE),
            ChannelConfig(name="temperature", unit="C", data_type=ChannelDataType.DOUBLE),
        ],
    )

    # The context manager flushes the stream and waits for Sift to acknowledge it.
    async with await client.async_.ingestion.create_ingestion_config_streaming_client(
        ingestion_config=IngestionConfigCreate(asset_name=asset_name, flows=[metrics]),
        run=RunCreate(name=f"{asset_name}-drive-{uuid4().hex[:8]}"),
        streaming_mode=StreamingMode.LIVE_ONLY,
        metrics_streaming_interval=None,
        tracing_config=TracingConfig.console_only(level="warn"),
    ) as stream:
        # A new sensor can join the open stream without restarting it.
        cooling = FlowConfig(
            name="cooling",
            channels=[ChannelConfig(name="cooling_enabled", data_type=ChannelDataType.BOOL)],
        )
        await stream.add_new_flows([cooling])

        # Replay the last few seconds immediately, with explicit UTC timestamps.
        start = datetime.now(timezone.utc) - timedelta(seconds=len(SAMPLES) - 1)
        for second, (velocity, temperature) in enumerate(SAMPLES):
            timestamp = start + timedelta(seconds=second)
            await stream.send(
                metrics.as_flow(
                    timestamp=timestamp, values={"velocity": velocity, "temperature": temperature}
                )
            )
            await stream.send(
                cooling.as_flow(timestamp=timestamp, values={"cooling_enabled": temperature > 80})
            )
        run_id = stream.get_run_id()

    print(f"Asset name: {asset_name}")
    print(f"Run ID: {run_id}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--asset-name", default=f"example-vehicle-{uuid4().hex[:8]}")
    args = parser.parse_args()
    asyncio.run(main(args.asset_name))
