"""Check connectivity and optionally update a demo asset's metadata."""

import argparse

from dotenv import load_dotenv
from sift_client import SiftClient
from sift_client.sift_types import AssetUpdate


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--asset-name", help="Set sift_example=True on this asset")
    args = parser.parse_args()

    # SiftClient reads SIFT_API_KEY, SIFT_GRPC_URI and SIFT_REST_URI from the environment.
    load_dotenv()
    client = SiftClient()
    print(client.ping.ping())

    if args.asset_name:
        asset = client.assets.get(name=args.asset_name)
        print(f"Found {asset.name} ({asset.id_})")

        # An update replaces the whole metadata map, so keep the existing fields.
        metadata = {**asset.metadata, "sift_example": True}
        updated = client.assets.update(asset, AssetUpdate(metadata=metadata))
        print(f"sift_example = {updated.metadata['sift_example']}")


if __name__ == "__main__":
    main()
