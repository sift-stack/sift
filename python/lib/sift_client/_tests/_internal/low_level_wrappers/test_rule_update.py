"""Exercise the requests sent by both rule update paths."""

from unittest.mock import AsyncMock, MagicMock

import pytest
from sift.rules.v1 import rules_pb2 as pb

from sift_client._internal.low_level_wrappers.rules import RulesLowLevelClient
from sift_client.sift_types import (
    ChannelReference,
    Rule,
    RuleAction,
    RuleAnnotationType,
    RuleCreate,
    RuleUpdate,
)
from sift_client.util.metadata import metadata_dict_to_proto


def _saved_rule() -> pb.Rule:
    rule = pb.Rule(
        rule_id="rule-1",
        name="Pressure",
        description="Original",
        is_external=True,
        is_archived=True,
        is_live_evaluation_enabled=True,
        metadata=metadata_dict_to_proto({"owner": "team", "verified": False}),
    )
    rule.asset_configuration.asset_ids.append("asset-1")
    rule.asset_configuration.tag_ids.append("tag-1")
    rule.contextual_channels.channels.add(name="temperature")
    condition = rule.conditions.add()
    calc = condition.expression.calculated_channel
    calc.expression = "$1 > 10"
    calc.channel_references["$1"].name = "pressure"
    action = condition.actions.add(action_type=pb.ActionKind.NOTIFICATION)
    action.configuration.notification.recipient_user_ids.append("user-1")
    return rule


def test_description_only_preserves_rule_fields():
    proto = _saved_rule()
    client = RulesLowLevelClient(MagicMock())
    request = client._update_rule_request_from_update(
        Rule._from_proto(proto), RuleUpdate(description="Changed"), version_notes="Notes"
    )

    assert request.description == "Changed"
    assert request.version_notes == "Notes"
    assert request.is_external
    assert request.is_archived
    assert request.is_live_evaluation_enabled
    assert request.asset_configuration == proto.asset_configuration
    assert request.contextual_channels == proto.contextual_channels
    assert request.metadata == proto.metadata
    assert (
        request.conditions[0].actions[0].configuration
        == proto.conditions[0].actions[0].configuration
    )


def test_expression_and_action_edits_keep_other_fields():
    proto = _saved_rule()
    proto.ClearField("contextual_channels")
    condition = proto.conditions[0]
    condition.expression.calculated_channel.channel_references["$1"].component = "engine"
    condition.actions.add(rule_action_id="second", action_type=pb.ActionKind.NOTIFICATION)
    request = RulesLowLevelClient(MagicMock())._update_rule_request_from_update(
        Rule._from_proto(proto),
        RuleUpdate(
            expression="$1 > 20", action=RuleAction.webhook("1c9e846b-8994-4c49-858f-44729948dd12")
        ),
    )

    edited = request.conditions[0]
    assert edited.expression.calculated_channel.expression == "$1 > 20"
    assert edited.expression.calculated_channel.channel_references["$1"].component == "engine"
    assert edited.actions[0].action_type == pb.ActionKind.WEBHOOK
    assert edited.actions[1].rule_action_id == "second"
    assert not request.HasField("contextual_channels")
    assert condition.expression.calculated_channel.expression == "$1 > 10"


def test_explicit_false_and_empty_values_override_saved_values():
    rule = Rule._from_proto(_saved_rule())
    request = RulesLowLevelClient(MagicMock())._update_rule_request_from_update(
        rule,
        RuleUpdate(
            is_external=False,
            is_archived=False,
            evaluate_on_live_data=False,
            contextual_channels=[],
            asset_tag_ids=[],
        ),
    )
    assert not request.is_external
    assert not request.is_archived
    assert request.HasField("is_live_evaluation_enabled")
    assert not request.is_live_evaluation_enabled
    assert request.HasField("contextual_channels")
    assert not request.contextual_channels.channels
    assert not request.asset_configuration.tag_ids
    assert list(request.asset_configuration.asset_ids) == ["asset-1"]
    assert rule.contextual_channels == ["temperature"]


@pytest.mark.asyncio
@pytest.mark.parametrize("batch", [False, True])
async def test_update_preserves_metadata_beyond_list_limit(batch):
    full = _saved_rule()
    full.is_external = full.is_archived = False
    full.metadata.extend(metadata_dict_to_proto({f"key-{i}": str(i) for i in range(24)}))
    listed = pb.Rule()
    listed.CopyFrom(full)
    del listed.metadata[25:]
    stub = MagicMock()
    stub.GetRule = AsyncMock(return_value=pb.GetRuleResponse(rule=full))
    stub.BatchGetRules = AsyncMock(return_value=pb.BatchGetRulesResponse(rules=[listed]))
    stub.UpdateRule = AsyncMock(return_value=pb.UpdateRuleResponse(rule_id=full.rule_id))
    stub.BatchUpdateRules = AsyncMock(return_value=pb.BatchUpdateRulesResponse(success=True))
    grpc = MagicMock()
    grpc.get_stub.return_value = stub
    client = RulesLowLevelClient(grpc)
    update = RuleUpdate(description="Changed")
    if batch:
        update.resource_id = full.rule_id
        await client.batch_update_rules([update])
        request = stub.BatchUpdateRules.await_args.args[0].rules[0]
    else:
        await client.update_rule(Rule._from_proto(listed), update)
        request = stub.UpdateRule.await_args.args[0]
    assert request.metadata == full.metadata
    assert request.contextual_channels == full.contextual_channels
    assert request.description == "Changed"
    stub.ArchiveRule.assert_not_called()
    stub.UnarchiveRule.assert_not_called()


@pytest.mark.asyncio
@pytest.mark.parametrize("count", [3, 26])
async def test_create_preserves_metadata_only_for_matching_client_key(count):
    saved = pb.Rule(
        rule_id="rule-1",
        client_key="pressure",
        metadata=metadata_dict_to_proto({f"key-{i}": str(i) for i in range(count)}),
    )
    listed = pb.Rule(
        rule_id=saved.rule_id, client_key=saved.client_key, metadata=saved.metadata[:25]
    )
    grpc = MagicMock()
    stub = grpc.get_stub.return_value
    stub.BatchGetRules = AsyncMock(return_value=pb.BatchGetRulesResponse(rules=[listed]))
    stub.GetRule = AsyncMock(return_value=pb.GetRuleResponse(rule=saved))
    stub.BatchUpdateRules = AsyncMock(return_value=pb.BatchUpdateRulesResponse(success=True))
    draft = RuleCreate(
        client_key="pressure",
        name="Pressure",
        description="Changed",
        expression="$1 > 10",
        channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="pressure")
        ],
        action=RuleAction.annotation(RuleAnnotationType.DATA_REVIEW, tags=[]),
        asset_ids=["asset-1"],
    )
    new = draft.model_copy(update={"client_key": "new"})

    await RulesLowLevelClient(grpc).batch_update_rules([new, draft])

    created, updated = stub.BatchUpdateRules.await_args.args[0].rules
    assert not created.metadata
    assert updated.description == "Changed"
    assert updated.metadata == saved.metadata
    stub.BatchGetRules.assert_awaited_once_with(
        pb.BatchGetRulesRequest(client_keys=["new", "pressure"])
    )
