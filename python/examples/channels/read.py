"""Read ingested channels, an inline expression and an optional saved calculation together."""

from __future__ import annotations

import argparse

import pandas as pd
from dotenv import load_dotenv
from sift_client import SiftClient
from sift_client.sift_types import (
    CalculatedChannel,
    CalculatedChannelCreate,
    Channel,
    ChannelReference,
)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-id", required=True, help="Run from ingestion/stream.py")
    parser.add_argument("--calculated-channel-id", help="Saved calculation from calculated.py")
    args = parser.parse_args()

    load_dotenv()
    client = SiftClient()
    ingested = client.channels.list_(run=args.run_id, names=["temperature", "velocity"])
    if sorted(channel.name for channel in ingested) != ["temperature", "velocity"]:
        parser.error("Choose a run with one temperature channel and one velocity channel.")

    # Passing a draft to get_data evaluates it on the server without saving it.
    fahrenheit = CalculatedChannelCreate(
        name="temperature_f",
        expression="$1 * 1.8 + 32",
        expression_channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="temperature")
        ],
    )
    channels: list[Channel | CalculatedChannelCreate | CalculatedChannel] = [*ingested, fahrenheit]
    if args.calculated_channel_id:
        saved = client.calculated_channels.get(calculated_channel_id=args.calculated_channel_id)
        channels.append(saved)

    frames = client.channels.get_data(run=args.run_id, channels=channels)
    missing = [channel.name for channel in channels if channel.name not in frames]
    if missing:
        raise SystemExit(f"No samples returned for {', '.join(missing)}. Check the run or retry.")

    # Each channel has its own timestamp index. Align the samples on that index.
    combined = pd.concat([frames[channel.name] for channel in channels], axis=1)
    print(combined.head(10).to_string())


if __name__ == "__main__":
    main()
