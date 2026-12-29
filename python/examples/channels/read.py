"""Read ingested channels, an inline expression and an optional saved calculation together."""

from __future__ import annotations

import pandas as pd
from sift_client import SiftClient
from sift_client.sift_types import (
    CalculatedChannel,
    CalculatedChannelCreate,
    Channel,
    ChannelReference,
)

RUN_ID = "paste the run ID printed by stream.py"
CALCULATED_CHANNEL_ID = ""  # Optional ID from calculated.py.

client = SiftClient()
ingested = client.channels.list_(run=RUN_ID, names=["temperature", "velocity"])

# Passing a draft to get_data evaluates it on the server without saving it.
fahrenheit = CalculatedChannelCreate(
    name="temperature_f",
    expression="$1 * 1.8 + 32",
    expression_channel_references=[
        ChannelReference(channel_reference="$1", channel_identifier="temperature")
    ],
)
channels: list[Channel | CalculatedChannelCreate | CalculatedChannel] = [*ingested, fahrenheit]
if CALCULATED_CHANNEL_ID:
    saved = client.calculated_channels.get(calculated_channel_id=CALCULATED_CHANNEL_ID)
    channels.append(saved)

frames = client.channels.get_data(run=RUN_ID, channels=channels)

# Each channel has its own timestamp index. Align the samples on that index.
combined = pd.concat(frames.values(), axis=1)
print(combined.head(10).to_string())
