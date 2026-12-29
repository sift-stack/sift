"""Preview a draft rule and optionally a saved rule without writing anything to Sift."""

from sift_client import SiftClient
from sift_client.sift_types import (
    ChannelReference,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
    RulePreviewResult,
)

RUN_ID = "paste the run ID printed by stream.py"
RULE_ID = ""  # Optional rule ID from evaluate.py.


def show_preview(label: str, result: RulePreviewResult) -> None:
    print(f"{label} predicted annotations: {result.annotation_count}")
    for annotation in result.annotations:
        print(f"  {annotation.rule_name} from {annotation.start_time} to {annotation.end_time}")


client = SiftClient()
run = client.runs.get(run_id=RUN_ID)
(asset_id,) = run.asset_ids

draft = RuleCreate(
    name="High temperature",
    description="Review intervals above 80 °C.",
    asset_ids=[asset_id],
    expression="$1 > 80",
    channel_references=[ChannelReference(channel_reference="$1", channel_identifier="temperature")],
    action=RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[]),
)
show_preview("Draft", client.rules.preview(run=run, rule_configs=[draft]))

# A rule ID selects the latest saved version. Each preview accepts one rule source.
if RULE_ID:
    show_preview("Saved rule", client.rules.preview(run=run, rules=RULE_ID))
