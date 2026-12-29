"""Read recorded channels and an inline expression in one request."""

import pandas as pd
from sift_client import SiftClient
from sift_client.sift_types import CalculatedChannelCreate, ChannelReference

RUN_ID = "your run ID"  # A run with temperature (°C) and velocity (m/s) channels.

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
frames = client.channels.get_data(run=RUN_ID, channels=[*ingested, fahrenheit])

# Each channel has its own timestamp index. Align the samples on that index.
combined = pd.concat(frames.values(), axis=1)
print(combined.head(10).to_string())
