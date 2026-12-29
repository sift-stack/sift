"""Create and update a saved calculation that converts velocity from m/s to km/h."""

from sift_client import SiftClient
from sift_client.sift_types import (
    CalculatedChannelCreate,
    CalculatedChannelUpdate,
    ChannelReference,
)

RUN_ID = "your run ID"  # A run with one velocity channel in m/s.

client = SiftClient()
(velocity,) = client.channels.list_(run=RUN_ID, name="velocity")

# Scope the saved expression to the asset that recorded this channel.
calculation = client.calculated_channels.create(
    CalculatedChannelCreate(
        name="velocity_kmh",
        asset_ids=[velocity.asset_id],
        expression="$1 * 3.6",
        expression_channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier=velocity.name)
        ],
    )
)
updated = client.calculated_channels.update(
    calculation,
    CalculatedChannelUpdate(units="km/h", description="Velocity in kilometers per hour"),
)
print(f"Calculated channel ID: {updated.id_}")
