"""Tests for sift_types.Rule model."""

from datetime import datetime, timezone
from unittest.mock import MagicMock

import pytest
from sift.rules.v1 import rules_pb2

from sift_client.sift_types import Rule
from sift_client.sift_types.channel import ChannelReference
from sift_client.sift_types.rule import (
    RuleAction,
    RuleActionType,
    RuleAnnotationType,
    RuleUpdate,
)


@pytest.fixture
def mock_rule(mock_client):
    """Create a mock Rule instance for testing."""
    rule = Rule(
        proto=MagicMock(),
        id_="test_rule_id",
        name="test_rule",
        description="test description",
        created_date=datetime.now(timezone.utc),
        modified_date=datetime.now(timezone.utc),
        created_by_user_id="user1",
        modified_by_user_id="user1",
        organization_id="org1",
        is_archived=False,
        is_external=False,
        expression="$1 > 100",
        channel_references=[
            ChannelReference(channel_reference="$1", channel_identifier="channel1"),
        ],
        action=RuleAction(
            action_type=RuleActionType.ANNOTATION,
            annotation_type=RuleAnnotationType.DATA_REVIEW,
            tags_ids=["tag1"],
        ),
        asset_ids=["asset1", "asset2"],
        asset_tag_ids=["tag1"],
        contextual_channels=["channel2"],
        client_key=None,
        rule_version=None,
        archived_date=None,
        evaluate_on_live_data=False,
        current_version_id="test_version_id",
    )
    rule._apply_client_to_instance(mock_client)
    return rule


class TestRule:
    """Unit tests for Rule model - tests properties and methods."""

    @pytest.mark.parametrize(
        ("asset_ids", "tag_ids", "expected"),
        [
            (["asset1"], [], "(asset_id in ['asset1'])"),
            ([], ["tag1", "tag2"], "(tag_id in ['tag1','tag2'])"),
            (["asset1"], ["tag1"], "(asset_id in ['asset1'] || tag_id in ['tag1'])"),
        ],
    )
    def test_assets_match_asset_or_tag_ids(
        self, mock_rule, mock_client, asset_ids, tag_ids, expected
    ):
        rule = mock_rule.model_copy(update={"asset_ids": asset_ids, "asset_tag_ids": tag_ids})
        assert rule.assets is mock_client.assets.list_.return_value
        mock_client.assets.list_.assert_called_once_with(filter_query=expected)

    def test_no_assets_or_tags_skips_lookup(self, mock_rule, mock_client):
        rule = mock_rule.model_copy(update={"asset_ids": [], "asset_tag_ids": []})
        assert rule.assets == []
        mock_client.assets.list_.assert_not_called()

    def test_update_calls_client_and_updates_self(self, mock_rule, mock_client):
        """Test that update() calls client.rules.update and calls _update."""
        updated_rule = MagicMock()
        updated_rule.description = "Updated description"
        mock_client.rules.update.return_value = updated_rule

        # Mock the _update method to verify it's called
        with MagicMock() as mock_update:
            mock_rule._update = mock_update

            # Call update
            update = RuleUpdate(description="Updated description")
            result = mock_rule.update(update)

            # Verify client method was called with correct parameters
            mock_client.rules.update.assert_called_once_with(
                rule=mock_rule, update=update, version_notes=None
            )
            # Verify _update was called with the returned rule
            mock_update.assert_called_once_with(updated_rule)
            # Verify it returns self
            assert result is mock_rule

    def test_update_with_version_notes(self, mock_rule, mock_client):
        """Test that update() passes version_notes parameter correctly."""
        updated_rule = MagicMock()
        mock_client.rules.update.return_value = updated_rule

        # Mock the _update method
        with MagicMock() as mock_update:
            mock_rule._update = mock_update

            # Call update with version_notes
            update = RuleUpdate(description="Updated")
            mock_rule.update(update, version_notes="Test notes")

            # Verify client method was called with version_notes
            mock_client.rules.update.assert_called_once_with(
                rule=mock_rule, update=update, version_notes="Test notes"
            )

    def test_archive_calls_client_and_updates_self(self, mock_rule, mock_client):
        """Test that archive() calls client.rules.archive and calls _update."""
        archived_rule = MagicMock()
        archived_rule.is_archived = True
        mock_client.rules.archive.return_value = archived_rule

        # Mock the _update method to verify it's called
        with MagicMock() as mock_update:
            mock_rule._update = mock_update

            # Call archive
            result = mock_rule.archive()

            # Verify client method was called
            mock_client.rules.archive.assert_called_once_with(rule=mock_rule)
            # Verify _update was called with the returned rule
            mock_update.assert_called_once_with(archived_rule)
            # Verify it returns self
            assert result is mock_rule

    def test_unarchive_calls_client_and_updates_self(self, mock_rule, mock_client):
        """Test that unarchive() calls client.rules.unarchive and calls _update."""
        unarchived_rule = MagicMock()
        unarchived_rule.is_archived = False
        mock_client.rules.unarchive.return_value = unarchived_rule

        # Mock the _update method to verify it's called
        with MagicMock() as mock_update:
            mock_rule._update = mock_update

            # Call unarchive
            result = mock_rule.unarchive()

            # Verify client method was called
            mock_client.rules.unarchive.assert_called_once_with(rule=mock_rule)
            # Verify _update was called with the returned rule
            mock_update.assert_called_once_with(unarchived_rule)
            # Verify it returns self
            assert result is mock_rule


class TestRuleRead:
    def test_no_conditions(self):
        rule = Rule._from_proto(rules_pb2.Rule())

        assert rule.expression is None
        assert rule.channel_references is None
        assert rule.action is None

    def test_no_actions_keeps_expression(self):
        proto = rules_pb2.Rule()
        calculation = proto.conditions.add().expression.calculated_channel
        calculation.expression = "$1 > 0"
        calculation.channel_references["$1"].name = "temperature"

        rule = Rule._from_proto(proto)

        assert rule.expression == "$1 > 0"
        assert rule.channel_references is not None
        assert rule.channel_references[0].channel_identifier == "temperature"
        assert rule.action is None

    def test_notification_preserves_recipients(self):
        proto = rules_pb2.Rule()
        action = proto.conditions.add().actions.add(action_type=rules_pb2.ActionKind.NOTIFICATION)
        action.configuration.notification.recipient_user_ids.extend(["user-1", "user-2"])

        notification = Rule._from_proto(proto).action

        assert notification is not None
        assert notification.action_type == RuleActionType.NOTIFICATION
        assert notification.recipient_user_ids == ["user-1", "user-2"]
        assert notification._to_update_request().configuration == action.configuration


class TestRuleChannelReferenceSerialization:
    """Nested CC references flow through the low-level wrapper and back."""

    def test_helper_routes_version_id_into_proto(self):
        from sift_client._internal.low_level_wrappers.rules import (
            _channel_reference_to_proto,
        )

        proto = _channel_reference_to_proto(
            ChannelReference(channel_reference="$1", calculated_channel="v-abc")
        )
        assert proto.HasField("calculated_channel_version_id")
        assert proto.calculated_channel_version_id == "v-abc"
        assert proto.name == ""

    def test_helper_routes_identifier_into_name(self):
        from sift_client._internal.low_level_wrappers.rules import (
            _channel_reference_to_proto,
        )

        proto = _channel_reference_to_proto(
            ChannelReference(channel_reference="$1", channel_identifier="my-channel")
        )
        assert not proto.HasField("calculated_channel_version_id")
        assert proto.name == "my-channel"

    def test_from_proto_reads_version_id_when_present(self):
        from google.protobuf.timestamp_pb2 import Timestamp
        from sift.rules.v1.rules_pb2 import (
            CalculatedChannelConfig,
            RuleCondition,
            RuleConditionExpression,
        )
        from sift.rules.v1.rules_pb2 import (
            ChannelReference as ChannelReferenceProto,
        )
        from sift.rules.v1.rules_pb2 import (
            Rule as RuleProto,
        )
        from sift.rules.v1.rules_pb2 import (
            RuleAction as RuleActionProto,
        )

        ts = Timestamp()
        ts.GetCurrentTime()
        proto = RuleProto(
            rule_id="r1",
            name="r",
            description="",
            created_date=ts,
            modified_date=ts,
            conditions=[
                RuleCondition(
                    expression=RuleConditionExpression(
                        calculated_channel=CalculatedChannelConfig(
                            expression="$1 > 0",
                            channel_references={
                                "$1": ChannelReferenceProto(calculated_channel_version_id="v-xyz"),
                            },
                        )
                    ),
                    actions=[RuleActionProto(created_date=ts, modified_date=ts)],
                )
            ],
        )
        rule = Rule._from_proto(proto)
        assert rule.channel_references is not None
        assert len(rule.channel_references) == 1
        ref = rule.channel_references[0]
        assert ref.calculated_channel == "v-xyz"
        assert ref.channel_identifier is None


class TestRuleActionWebhook:
    """Unit tests for the webhook rule action."""

    WEBHOOK_ID = "3bc0c34b-5c63-446d-845c-2b319b7b1a78"

    def test_from_webhook_id(self):
        """Test building the action from a webhook ID string."""
        action = RuleAction.webhook(self.WEBHOOK_ID)

        assert action.action_type == RuleActionType.WEBHOOK
        assert action.webhook_id == self.WEBHOOK_ID
        assert action._to_update_request().configuration.webhook.webhook_id == self.WEBHOOK_ID

    def test_from_webhook_object(self):
        """Test building the action from a Webhook instance."""
        from sift.webhooks.v1.webhooks_pb2 import Webhook as WebhookProto

        from sift_client.sift_types.webhook import Webhook

        webhook = Webhook._from_proto(WebhookProto(webhook_id=self.WEBHOOK_ID))

        action = RuleAction.webhook(webhook)

        assert action.webhook_id is webhook
        assert action._to_update_request().configuration.webhook.webhook_id == self.WEBHOOK_ID

    def test_rejects_non_uuid(self):
        """Test that a malformed webhook ID is caught before it reaches the server."""
        with pytest.raises(ValueError, match="badly formed hexadecimal UUID string"):
            RuleAction.webhook("not-a-uuid")

    def test_to_update_request_sets_webhook_configuration(self):
        """Test the action serializes into the webhook branch of the oneof."""
        request = RuleAction.webhook(self.WEBHOOK_ID)._to_update_request()

        assert request.action_type == RuleActionType.WEBHOOK.value
        assert request.configuration.webhook.webhook_id == self.WEBHOOK_ID
        assert not request.configuration.annotation.tag_ids

    def test_annotation_action_sets_no_webhook(self):
        """Test the annotation action is unaffected by the webhook branch."""
        request = RuleAction.annotation(
            annotation_type=RuleAnnotationType.DATA_REVIEW, tags=[]
        )._to_update_request()

        assert request.configuration.webhook.webhook_id == ""

    def test_from_proto_reads_webhook_id(self):
        """Test the webhook ID round trips back out of the proto."""
        from sift.rules.v1.rules_pb2 import (
            ActionKind,
            RuleActionConfiguration,
            WebhookActionConfiguration,
        )
        from sift.rules.v1.rules_pb2 import RuleAction as RuleActionProto

        proto = RuleActionProto(
            action_type=ActionKind.WEBHOOK,
            configuration=RuleActionConfiguration(
                webhook=WebhookActionConfiguration(webhook_id=self.WEBHOOK_ID)
            ),
        )
        action = RuleAction._from_proto(proto)

        assert action.action_type == RuleActionType.WEBHOOK
        assert action.webhook_id == self.WEBHOOK_ID
        assert action.annotation_type is None
