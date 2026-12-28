"""Preview a draft rule and optionally a saved rule without writing anything to Sift."""

import argparse

from dotenv import load_dotenv
from sift_client import SiftClient
from sift_client.sift_types import (
    ChannelReference,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
    RulePreviewResult,
)


def show_preview(label: str, result: RulePreviewResult) -> None:
    print(f"{label} predicted annotations: {result.annotation_count}")
    for annotation in result.annotations:
        print(f"  {annotation.rule_name} from {annotation.start_time} to {annotation.end_time}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-id", required=True, help="Run from ingestion/stream.py")
    parser.add_argument("--rule-id", help="Saved rule ID from reports/evaluate.py")
    args = parser.parse_args()

    load_dotenv()
    client = SiftClient()
    run = client.runs.get(run_id=args.run_id)
    if len(run.asset_ids) != 1:
        parser.error("Choose a run with one asset and a temperature channel.")

    draft = RuleCreate(
        name="High temperature",
        description="Review intervals above 80 °C.",
        asset_ids=[run.asset_ids[0]],
        expression="$1 > 80",
        channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="temperature")
        ],
        action=RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[]),
    )
    show_preview("Draft", client.rules.preview(run=run, rule_configs=[draft]))

    # A rule ID selects the latest saved version. Each preview accepts one rule source.
    if args.rule_id:
        show_preview("Saved rule", client.rules.preview(run=run, rules=args.rule_id))


if __name__ == "__main__":
    main()
