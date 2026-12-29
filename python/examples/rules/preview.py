"""Preview a draft temperature rule without saving it or creating annotations."""

from sift_client import SiftClient
from sift_client.sift_types import (
    ChannelReference,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
)

RUN_ID = "your run ID"  # A single-asset run with a temperature channel in °C.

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
result = client.rules.preview(run=run, rule_configs=[draft])
print(f"Predicted annotations: {result.annotation_count}")
for annotation in result.annotations:
    print(f"  {annotation.rule_name} from {annotation.start_time} to {annotation.end_time}")
