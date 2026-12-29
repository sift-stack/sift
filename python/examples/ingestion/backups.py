"""Back up telemetry to local disk while streaming to Sift."""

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
from sift_stream_bindings import DiskBackupPolicyPy

ASSET_NAME = "example-vehicle"
BACKUP_DIR = "sift-backups"


async def main() -> None:
    client = SiftClient()
    thermal = FlowConfig(
        name="thermal",
        channels=[ChannelConfig(name="temperature", unit="C", data_type=ChannelDataType.DOUBLE)],
    )
    policy = DiskBackupPolicyPy.default()
    policy.backups_dir = BACKUP_DIR

    async with await client.async_.ingestion.create_ingestion_config_streaming_client(
        ingestion_config=IngestionConfigCreate(asset_name=ASSET_NAME, flows=[thermal]),
        run=RunCreate(name=f"{ASSET_NAME}-backups-{uuid4().hex[:8]}"),
        streaming_mode=StreamingMode.LIVE_WITH_BACKUPS,
        disk_backup_policy=policy,
        metrics_streaming_interval=None,
        tracing_config=TracingConfig.console_only(level="warn"),
    ) as stream:
        await stream.send(thermal.as_flow(values={"temperature": 65.0}))
        run_id = stream.get_run_id()

    print(f"Run ID: {run_id}")


asyncio.run(main())
