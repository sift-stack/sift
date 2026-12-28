"""Create and update a saved calculation that converts velocity from m/s to km/h."""

import argparse
from uuid import uuid4

from dotenv import load_dotenv
from sift_client import SiftClient
from sift_client.sift_types import (
    CalculatedChannelCreate,
    CalculatedChannelUpdate,
    ChannelReference,
)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-id", required=True, help="Run containing a velocity channel in m/s")
    args = parser.parse_args()

    load_dotenv()
    client = SiftClient()
    velocity = client.channels.find(run=args.run_id, name="velocity")
    if velocity is None:
        parser.error("The run has no velocity channel. Try the run from ingestion/stream.py.")

    # Scope the saved expression to the asset that recorded this channel.
    calculation = client.calculated_channels.create(
        CalculatedChannelCreate(
            name=f"velocity_kmh_{uuid4().hex[:8]}",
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


if __name__ == "__main__":
    main()
