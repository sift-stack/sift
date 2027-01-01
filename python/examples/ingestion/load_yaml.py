"""Load a legacy telemetry config and its rules without connecting to Sift."""

from pathlib import Path

import yaml
from sift_client.sift_types import (
    ChannelConfig,
    ChannelDataType,
    ChannelReference,
    FlowConfig,
    IngestionConfigCreate,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
)


def load_channel(channel):
    fields = channel.copy()
    fields["data_type"] = ChannelDataType.from_str(channel["data_type"])
    if "enum_types" in channel:
        fields["enum_types"] = {item["name"]: item["key"] for item in channel["enum_types"]}
    return ChannelConfig(**fields)


config = yaml.safe_load(Path(__file__).with_name("telemetry.yaml").read_text(encoding="utf-8"))
ingestion_config = IngestionConfigCreate(
    asset_name=config["asset_name"],
    client_key=config.get("ingestion_client_key"),
    flows=[
        FlowConfig(name=flow["name"], channels=[load_channel(ch) for ch in flow["channels"]])
        for flow in config["flows"]
    ],
)

annotations = {"review": RuleAnnotationType.DATA_REVIEW, "phase": RuleAnnotationType.PHASE}
rules = [
    RuleCreate(
        name=rule["name"],
        description=rule.get("description", ""),
        client_key=rule.get("rule_client_key"),
        expression=rule["expression"],
        evaluate_on_live_data=rule.get("is_live_evaluation_enabled", False),
        channel_references=[
            ChannelReference(channel_reference=ref, channel_identifier=channel["name"])
            for entry in rule["channel_references"]
            for ref, channel in entry.items()
        ],
        action=RuleAction.annotation(annotations[rule["type"]], tags=[]),
    )
    for rule in config.get("rules", [])
]

print(ingestion_config)
for draft in rules:
    print(draft)
