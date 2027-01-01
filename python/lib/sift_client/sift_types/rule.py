from __future__ import annotations

from datetime import datetime, timezone
from typing import TYPE_CHECKING, Any
from uuid import UUID

import pandas as pd  # noqa: TC002
from pydantic import BaseModel, ConfigDict, Field, field_validator
from sift.annotations.v1.annotations_pb2 import AnnotationType as AnnotationTypeProto
from sift.rule_evaluation.v1.rule_evaluation_pb2 import EvaluateRulesPreviewResponse  # noqa: TC002
from sift.rules.v1.rules_pb2 import (
    ActionKind,
    AnnotationActionConfiguration,
    CalculatedChannelConfig,
    NotificationActionConfiguration,
    RuleActionConfiguration,
    UpdateActionRequest,
    WebhookActionConfiguration,
)
from sift.rules.v1.rules_pb2 import DryRunAnnotation as DryRunAnnotationProto

from sift_client.sift_types._base import SiftEnum

# Extract nested class.
ChannelReferencesEntry = CalculatedChannelConfig.ChannelReferencesEntry
del CalculatedChannelConfig

from sift.rules.v1.rules_pb2 import (
    CreateRuleRequest,
)
from sift.rules.v1.rules_pb2 import (
    Rule as RuleProto,
)
from sift.rules.v1.rules_pb2 import (
    RuleAction as RuleActionProto,
)
from sift.rules.v1.rules_pb2 import (
    RuleVersion as RuleVersionProto,
)

from sift_client._internal.time import to_timestamp_nanos
from sift_client.sift_types._base import BaseType, ModelCreate, ModelCreateUpdateBase, ModelUpdate
from sift_client.sift_types.asset import Asset
from sift_client.sift_types.channel import ChannelReference
from sift_client.sift_types.tag import Tag
from sift_client.sift_types.webhook import Webhook
from sift_client.util import cel_utils as cel

if TYPE_CHECKING:
    from google.protobuf.descriptor import EnumDescriptor

    from sift_client.client import SiftClient
    from sift_client.sift_types.run import Run


class Rule(BaseType[RuleProto, "Rule"]):
    """A saved rule.

    `expression` and `channel_references` describe the first condition.
    `action` is its first action. These values can be `None` when absent.
    """

    # Required fields
    name: str
    description: str
    created_date: datetime
    modified_date: datetime
    created_by_user_id: str
    modified_by_user_id: str
    organization_id: str
    is_archived: bool
    is_external: bool
    evaluate_on_live_data: bool
    current_version_id: str

    # Optional fields
    expression: str | None
    channel_references: list[ChannelReference] | None
    action: RuleAction | None
    asset_ids: list[str] | None
    asset_tag_ids: list[str] | None
    contextual_channels: list[str] | None
    client_key: str | None
    rule_version: RuleVersion | None
    archived_date: datetime | None

    @property
    def assets(self) -> list[Asset]:
        """Get assets selected directly or through any of the rule's tags."""
        filters = []
        if self.asset_ids:
            filters.append(cel.in_("asset_id", self.asset_ids))
        if self.asset_tag_ids:
            filters.append(cel.in_("tag_id", self.asset_tag_ids))
        if not filters:
            return []
        return self.client.assets.list_(filter_query=cel.parens(cel.or_(*filters)))

    @property
    def organization(self):
        """Get the organization that this rule belongs to."""
        raise NotImplementedError("Organization is not supported yet.")

    @property
    def created_by(self):
        """Get the user that created this rule."""
        raise NotImplementedError("Created by is not supported yet.")

    @property
    def modified_by(self):
        """Get the user that modified this rule."""
        raise NotImplementedError("Modified by is not supported yet.")

    @property
    def tags(self) -> list[Tag]:
        """Get the tags that this rule applies to."""
        return self.client.tags.list_(tag_ids=self.asset_tag_ids)

    def preview(
        self,
        run: Run | str,
        *,
        start_time: datetime | str | int | float | None = None,
        end_time: datetime | str | int | float | None = None,
        organization_id: str | None = None,
    ) -> RulePreviewResult:
        """Preview this rule's loaded version without creating a report or annotations.

        Args:
            run: Run or run ID to evaluate.
            start_time: Start of the preview window. Defaults to the run start.
            end_time: End of the preview window. Defaults to the run end.
            organization_id: Organization ID for users in multiple organizations.

        Returns:
            The predicted annotation count and available annotation details.
        """
        return self.client.rules.preview(
            run=run,
            rules=self,
            start_time=start_time,
            end_time=end_time,
            organization_id=organization_id,
        )

    def update(self, update: RuleUpdate | dict, version_notes: str | None = None) -> Rule:
        """Change the supplied fields in place and return this rule.

        Args:
            update: Either a RuleUpdate instance or a dictionary of key-value pairs to update.
            version_notes: Notes associated with the change.
        """
        updated_rule = self.client.rules.update(
            rule=self, update=update, version_notes=version_notes
        )
        self._update(updated_rule)
        return self

    def archive(self) -> Rule:
        """Archive the rule."""
        updated_rule = self.client.rules.archive(rule=self)
        self._update(updated_rule)
        return self

    def unarchive(self) -> Rule:
        """Unarchive the rule."""
        updated_rule = self.client.rules.unarchive(rule=self)
        self._update(updated_rule)
        return self

    @classmethod
    def _from_proto(cls, proto: RuleProto, sift_client: SiftClient | None = None) -> Rule:
        condition = proto.conditions[0] if proto.conditions else None
        calculation = (
            condition.expression.calculated_channel
            if condition and condition.expression.HasField("calculated_channel")
            else None
        )
        return cls(
            proto=proto,
            id_=proto.rule_id,
            name=proto.name,
            description=proto.description,
            expression=calculation.expression if calculation else None,
            channel_references=[
                ChannelReference(
                    channel_reference=ref,
                    calculated_channel=c.calculated_channel_version_id,
                )
                if c.HasField("calculated_channel_version_id")
                else ChannelReference(channel_reference=ref, channel_identifier=c.name)
                for ref, c in calculation.channel_references.items()
            ]
            if calculation
            else None,
            action=RuleAction._from_proto(condition.actions[0])
            if condition and condition.actions
            else None,
            created_date=proto.created_date.ToDatetime(tzinfo=timezone.utc),
            modified_date=proto.modified_date.ToDatetime(tzinfo=timezone.utc),
            created_by_user_id=proto.created_by_user_id,
            modified_by_user_id=proto.modified_by_user_id,
            organization_id=proto.organization_id,
            rule_version=(
                RuleVersion._from_proto(proto.rule_version) if proto.rule_version else None
            ),
            client_key=proto.client_key if proto.client_key else None,
            asset_ids=proto.asset_configuration.asset_ids,  # type: ignore
            asset_tag_ids=proto.asset_configuration.tag_ids,  # type: ignore
            contextual_channels=[c.name for c in proto.contextual_channels.channels],
            archived_date=(
                proto.archived_date.ToDatetime(tzinfo=timezone.utc) if proto.archived_date else None
            ),
            is_archived=proto.is_archived,
            is_external=proto.is_external,
            evaluate_on_live_data=proto.is_live_evaluation_enabled,
            current_version_id=proto.current_version_id,
            _client=sift_client,
        )


def _wrap_webhook_action(value):
    """A webhook action carries nothing else, so a bare Webhook is enough."""
    return RuleAction.webhook(value) if isinstance(value, Webhook) else value


class RuleCreateUpdateBase(ModelCreateUpdateBase):
    """Base class for Rule create and update models with shared fields and validation."""

    @field_validator("asset_ids", mode="after")
    @classmethod
    def _asset_ids_to_strings(cls, value):
        return [a._id_or_error if isinstance(a, Asset) else a for a in value] if value else value

    organization_id: str | None = None
    client_key: str | None = None
    asset_ids: list[str | Asset] | None = None
    asset_tag_ids: list[str] | None = None
    contextual_channels: list[str] | None = None
    is_external: bool = False
    evaluate_on_live_data: bool = False


class RuleCreate(RuleCreateUpdateBase, ModelCreate[CreateRuleRequest]):
    """A full rule definition for `client.rules.create()`.

    Set `client_key` to reuse a rule across calls. Leave it unset for
    external rules. The rule applies to each asset in `asset_ids` and
    every asset with any tag in `asset_tag_ids`.
    """

    name: str
    description: str
    expression: str
    channel_references: list[ChannelReference]
    action: RuleAction | Webhook

    @field_validator("action", mode="after")
    @classmethod
    def _wrap_webhook(cls, value):
        return _wrap_webhook_action(value)

    def _get_proto_class(self) -> type[CreateRuleRequest]:
        return CreateRuleRequest


class RuleUpdate(RuleCreateUpdateBase, ModelUpdate[RuleProto]):
    """A partial rule update. Omit fields to keep their current values.

    For example, `RuleUpdate(description="New description")` only changes
    the description. Use `contextual_channels=[]` to clear the channels
    shown alongside annotations.
    """

    name: str | None = None
    description: str | None = None
    expression: str | None = None
    channel_references: list[ChannelReference] | None = None
    action: RuleAction | Webhook | None = None

    @field_validator("action", mode="after")
    @classmethod
    def _wrap_webhook(cls, value):
        return _wrap_webhook_action(value)

    is_archived: bool | None = None

    def _get_proto_class(self) -> type[RuleProto]:
        return RuleProto

    def _add_resource_id_to_proto(self, proto_msg: RuleProto):
        if self._resource_id is None:
            raise ValueError("Resource ID must be set before adding to proto")
        proto_msg.rule_id = self._resource_id


class RuleActionType(SiftEnum):
    """Enum for rule action kinds."""

    UNSPECIFIED = ActionKind.ACTION_KIND_UNSPECIFIED
    NOTIFICATION = ActionKind.NOTIFICATION
    ANNOTATION = ActionKind.ANNOTATION
    WEBHOOK = ActionKind.WEBHOOK

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return ActionKind.DESCRIPTOR

    @classmethod
    def from_str(cls, val: str) -> RuleActionType | None:
        """Convert string representation to RuleActionType.

        Args:
            val: String representation of RuleActionType.

        Returns:
            RuleActionType if conversion is successful, None otherwise.
        """
        if isinstance(val, str) and val.startswith("ACTION_KIND_"):
            for item in cls:
                if "ACTION_KIND_" + item.name == val:
                    return item

        return cls(int(val))


class RuleAnnotationType(SiftEnum):
    """Enum for rule annotation types."""

    UNSPECIFIED = 0
    DATA_REVIEW = 1
    PHASE = 2

    @classmethod
    def _proto_enum(cls) -> EnumDescriptor:
        return AnnotationTypeProto.DESCRIPTOR

    @classmethod
    def from_str(cls, val: str) -> RuleAnnotationType | None:
        """Convert string representation to RuleAnnotationType.

        Args:
            val: String representation of RuleAnnotationType.

        Returns:
            RuleAnnotationType if conversion is successful, None otherwise.
        """
        if isinstance(val, str) and val.startswith("ANNOTATION_TYPE_"):
            for item in cls:
                if "ANNOTATION_TYPE_" + item.name == val:
                    return item

        return cls(int(val))


def _webhook_id(webhook: str | Webhook | None) -> str:
    """Resolve a Webhook or webhook ID to the UUID string the proto expects."""
    if webhook is None:
        raise ValueError("webhook is required for a webhook action")
    raw = webhook._id_or_error if isinstance(webhook, Webhook) else webhook
    return str(UUID(raw))


class RuleAction(BaseType[RuleActionProto, "RuleAction"]):
    """An action to take when a rule is violated.

    Use `RuleAction.annotation()` or `RuleAction.webhook()` for new rules.
    For existing notification actions, `recipient_user_ids` lists the recipients.
    """

    action_type: RuleActionType
    condition_id: str | None = None
    created_date: datetime | None = None
    modified_date: datetime | None = None
    created_by_user_id: str | None = None
    modified_by_user_id: str | None = None
    version_id: str | None = None
    annotation_type: RuleAnnotationType | None = None
    tags_ids: list[str] | None = None
    default_assignee_user: str | None = None
    webhook_id: str | Webhook | None = None
    recipient_user_ids: list[str] | None = None

    @field_validator("webhook_id", mode="after")
    @classmethod
    def _validate_webhook_id(cls, value):
        if isinstance(value, str):
            UUID(value)
        return value

    @classmethod
    def webhook(cls, webhook: str | Webhook) -> RuleAction:
        """Create a webhook action.

        Args:
            webhook: The Webhook or webhook ID to call when the rule is violated.
        """
        return cls(action_type=RuleActionType.WEBHOOK, webhook_id=webhook)

    @classmethod
    def annotation(
        cls,
        annotation_type: RuleAnnotationType,
        tags: list[str | Tag],
        default_assignee_user: str | None = None,
    ) -> RuleAction:
        """Create an annotation action.

        Args:
            annotation_type: Type of annotation to create.
            default_assignee_user: User ID to assign the annotation to.
            tags: List of tags or tag IDs to add to the annotation.
        """
        validated_tags = (
            [str(UUID(tag.id_)) if isinstance(tag, Tag) else str(UUID(tag)) for tag in tags]
            if tags
            else None
        )

        return cls(
            action_type=RuleActionType.ANNOTATION,
            annotation_type=annotation_type,
            tags_ids=validated_tags,
            default_assignee_user=default_assignee_user,
        )

    @classmethod
    def _from_proto(
        cls, proto: RuleActionProto, sift_client: SiftClient | None = None
    ) -> RuleAction:
        action_type = RuleActionType(proto.action_type)
        return cls(
            proto=proto,
            condition_id=proto.rule_condition_id,
            created_date=proto.created_date.ToDatetime(tzinfo=timezone.utc),
            modified_date=proto.modified_date.ToDatetime(tzinfo=timezone.utc),
            created_by_user_id=proto.created_by_user_id,
            modified_by_user_id=proto.modified_by_user_id,
            version_id=proto.rule_action_version_id,
            tags_ids=(
                list(proto.configuration.annotation.tag_ids)
                if proto.configuration.annotation.tag_ids
                else None
            ),
            default_assignee_user=(
                proto.configuration.annotation.assigned_to_user_id
                if proto.configuration.annotation.assigned_to_user_id
                else None
            ),
            action_type=action_type,
            annotation_type=(
                RuleAnnotationType.from_str(
                    proto.configuration.annotation.annotation_type  # type: ignore
                )
                if action_type == RuleActionType.ANNOTATION
                else None
            ),
            webhook_id=(
                proto.configuration.webhook.webhook_id
                if action_type == RuleActionType.WEBHOOK
                else None
            ),
            recipient_user_ids=(
                list(proto.configuration.notification.recipient_user_ids)
                if action_type == RuleActionType.NOTIFICATION
                else None
            ),
            _client=sift_client,
        )

    def _to_update_request(self) -> UpdateActionRequest:
        tags_ids = [str(UUID(tag)) for tag in self.tags_ids] if self.tags_ids else None
        return UpdateActionRequest(
            action_type=self.action_type.value,
            configuration=RuleActionConfiguration(
                notification=(
                    NotificationActionConfiguration(recipient_user_ids=self.recipient_user_ids)
                    if self.action_type == RuleActionType.NOTIFICATION
                    else None
                ),
                annotation=(
                    AnnotationActionConfiguration(
                        assigned_to_user_id=self.default_assignee_user,
                        tag_ids=tags_ids,
                        annotation_type=self.annotation_type.value,  # type: ignore
                    )
                    if self.action_type == RuleActionType.ANNOTATION
                    else None
                ),
                webhook=(
                    WebhookActionConfiguration(webhook_id=_webhook_id(self.webhook_id))
                    if self.action_type == RuleActionType.WEBHOOK
                    else None
                ),
            ),
        )

    @property
    def tags(self) -> list[Tag]:
        """Get the tags that this rule action applies to."""
        return self.client.tags.list_(tag_ids=self.tags_ids) if self.tags_ids else []


class RuleVersion(BaseType[RuleVersionProto, "RuleVersion"]):
    """Model of a Rule Version."""

    rule_id: str
    rule_version_id: str
    version: str
    created_date: datetime
    created_by_user_id: str
    version_notes: str
    generated_change_message: str
    archived_date: datetime | None
    is_archived: bool

    @classmethod
    def _from_proto(
        cls, proto: RuleVersionProto, sift_client: SiftClient | None = None
    ) -> RuleVersion:
        return cls(
            proto=proto,
            rule_id=proto.rule_id,
            rule_version_id=proto.rule_version_id,
            version=proto.version,
            created_date=proto.created_date.ToDatetime(tzinfo=timezone.utc),
            created_by_user_id=proto.created_by_user_id,
            version_notes=proto.version_notes,
            generated_change_message=proto.generated_change_message,
            archived_date=(
                proto.archived_date.ToDatetime(tzinfo=timezone.utc) if proto.archived_date else None
            ),
            is_archived=proto.is_archived,
            _client=sift_client,
        )


class RulePreviewAnnotation(BaseModel):
    """An interval when a rule would generate an annotation.

    The evaluator uses the rule's name for the annotation. Start and end times
    preserve nanosecond precision.
    """

    # pandas.Timestamp has no pydantic schema, so it is validated with isinstance.
    model_config = ConfigDict(arbitrary_types_allowed=True)

    rule_name: str
    start_time: pd.Timestamp | datetime
    end_time: pd.Timestamp | datetime
    proto: Any | None = Field(default=None, exclude=True)

    @classmethod
    def _from_proto(cls, proto: DryRunAnnotationProto) -> RulePreviewAnnotation:
        return cls(
            proto=proto,
            rule_name=proto.name,
            start_time=to_timestamp_nanos(proto.start_time),
            end_time=to_timestamp_nanos(proto.end_time),
        )


class RulePreviewResult(BaseModel):
    """Predicted annotations for the selected rules.

    `annotation_count` includes all matches. The evaluator may omit details
    from `annotations` when a response is too large.
    """

    annotation_count: int
    annotations: list[RulePreviewAnnotation]

    @classmethod
    def _from_proto(cls, proto: EvaluateRulesPreviewResponse) -> RulePreviewResult:
        return cls(
            annotation_count=proto.created_annotation_count,
            annotations=[
                RulePreviewAnnotation._from_proto(annotation)
                for annotation in proto.dry_run_annotations
            ],
        )
