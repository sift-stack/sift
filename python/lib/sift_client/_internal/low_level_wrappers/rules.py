from __future__ import annotations

import logging
from itertools import groupby
from typing import TYPE_CHECKING, Any, Sequence, cast

from sift.common.type.v1.resource_identifier_pb2 import (
    Ids,
    NamedResources,
    Names,
    ResourceIdentifier,
    ResourceIdentifiers,
)
from sift.rule_evaluation.v1.rule_evaluation_pb2 import (
    AssetsTimeRange,
    EvaluateRulesAnnotationOptions,
    EvaluateRulesFromCurrentRuleVersions,
    EvaluateRulesFromReportTemplate,
    EvaluateRulesFromRuleConfigs,
    EvaluateRulesFromRuleVersions,
    EvaluateRulesPreviewRequest,
    EvaluateRulesRequest,
    EvaluateRulesResponse,
    RunTimeRange,
)
from sift.rule_evaluation.v1.rule_evaluation_pb2_grpc import RuleEvaluationServiceStub
from sift.rules.v1.rules_pb2 import (
    ArchiveRuleRequest,
    BatchArchiveRulesRequest,
    BatchGetRulesRequest,
    BatchGetRuleVersionsRequest,
    BatchGetRuleVersionsResponse,
    BatchUnarchiveRulesRequest,
    BatchUpdateRulesRequest,
    BatchUpdateRulesResponse,
    CalculatedChannelConfig,
    ContextualChannels,
    CreateRuleRequest,
    CreateRuleResponse,
    GetRuleRequest,
    GetRuleResponse,
    GetRuleVersionRequest,
    GetRuleVersionResponse,
    ListRulesRequest,
    ListRuleVersionsRequest,
    ListRuleVersionsResponse,
    RuleAssetConfiguration,
    RuleConditionExpression,
    UnarchiveRuleRequest,
    UpdateActionRequest,
    UpdateConditionRequest,
    UpdateRuleRequest,
    UpdateRuleResponse,
)
from sift.rules.v1.rules_pb2 import (
    ChannelReference as ChannelReferenceProto,
)
from sift.rules.v1.rules_pb2 import (
    Rule as RuleProto,
)
from sift.rules.v1.rules_pb2_grpc import RuleServiceStub

from sift_client._internal.low_level_wrappers.base import DEFAULT_PAGE_SIZE, LowLevelClientBase
from sift_client._internal.low_level_wrappers.jobs import JobsLowLevelClient
from sift_client._internal.time import to_timestamp_pb
from sift_client._internal.util.util import count_non_none
from sift_client.sift_types.rule import (
    Rule,
    RuleAction,
    RuleCreate,
    RulePreviewResult,
    RuleUpdate,
    RuleVersion,
)
from sift_client.sift_types.tag import Tag
from sift_client.transport import GrpcClient, WithGrpcClient

if TYPE_CHECKING:
    from datetime import datetime

    from sift_client.sift_types.channel import ChannelReference
    from sift_client.sift_types.job import Job

# Configure logging
logger = logging.getLogger(__name__)

_RULE_LIST_METADATA_LIMIT = 25


def _channel_reference_to_proto(ref: ChannelReference) -> ChannelReferenceProto:
    # ChannelReference's validator normalizes calculated_channel to a version_id str
    # and guarantees exactly one of calculated_channel / channel_identifier is set.
    if ref.calculated_channel:
        return ChannelReferenceProto(
            calculated_channel_version_id=cast("str", ref.calculated_channel)
        )
    return ChannelReferenceProto(name=cast("str", ref.channel_identifier))


def _conditions_for_update(proto: RuleProto, update: RuleUpdate) -> list[UpdateConditionRequest]:
    """Keep the original expressions and actions unless the caller replaces them."""
    fields = update.model_fields_set
    conditions = [
        UpdateConditionRequest(
            rule_condition_id=condition.rule_condition_id or None,
            expression=condition.expression if condition.HasField("expression") else None,
            actions=[
                UpdateActionRequest(
                    rule_action_id=action.rule_action_id or None,
                    action_type=action.action_type,
                    configuration=action.configuration
                    if action.HasField("configuration")
                    else None,
                )
                for action in condition.actions
            ],
        )
        for condition in proto.conditions
    ]
    if fields.isdisjoint({"expression", "channel_references", "action"}):
        return conditions
    if not conditions:
        conditions.append(UpdateConditionRequest())

    condition = conditions[0]
    if fields.intersection({"expression", "channel_references"}):
        calc = condition.expression.calculated_channel
        if "expression" in fields:
            calc.expression = update.expression or ""
        if "channel_references" in fields:
            calc.ClearField("channel_references")
            for ref in update.channel_references or []:
                calc.channel_references[ref.channel_reference].CopyFrom(
                    _channel_reference_to_proto(ref)
                )
        if bool(calc.expression) != bool(calc.channel_references):
            raise ValueError(
                "Expression and channel_references must both be provided or both be None"
            )
        if not calc.expression:
            condition.ClearField("expression")
    if "action" in fields:
        if condition.actions:
            del condition.actions[0]
        if update.action:
            condition.actions.insert(0, cast("RuleAction", update.action)._to_update_request())
    return conditions


def _saved_rule_source(
    *,
    rule_ids: Sequence[str] | None = None,
    rule_version_ids: Sequence[str] | None = None,
    report_template_id: str | None = None,
) -> dict[str, Any]:
    """Build the saved-rule selection shared by evaluation and preview."""
    if rule_ids:
        identifiers = ResourceIdentifiers(ids=Ids(ids=rule_ids))
        return {"rules": EvaluateRulesFromCurrentRuleVersions(rules=identifiers)}
    if rule_version_ids:
        return {"rule_versions": EvaluateRulesFromRuleVersions(rule_version_ids=rule_version_ids)}
    if report_template_id:
        return {
            "report_template": EvaluateRulesFromReportTemplate(
                report_template=ResourceIdentifier(id=report_template_id)
            )
        }
    return {}


def _saved_rule_preview_sources(rules: Sequence[Rule | str]) -> list[dict[str, Any]]:
    """Build separate requests for current rule IDs and loaded versions."""
    rule_ids: list[str] = []
    versions: dict[str, str] = {}
    sources = []
    for rule in rules:
        rule_id = rule._id_or_error if isinstance(rule, Rule) else rule
        if not isinstance(rule_id, str) or not rule_id.strip():
            raise ValueError("Rule IDs must be non-empty strings.")
        version = rule.rule_version if isinstance(rule, Rule) else None
        if not version or not version.rule_version_id:
            rule_ids.append(rule_id)
            continue

        # The evaluator keys assets by rule ID. Keep versions of the same
        # rule separate so one version cannot overwrite the other's assets.
        if rule_id in versions:
            sources.append(_saved_rule_source(rule_version_ids=list(versions.values())))
            versions.clear()
        versions[rule_id] = version.rule_version_id

    if rule_ids:
        sources.append(_saved_rule_source(rule_ids=rule_ids))
    if versions:
        sources.append(_saved_rule_source(rule_version_ids=list(versions.values())))
    return sources


class RulesLowLevelClient(LowLevelClientBase, WithGrpcClient):
    """Low-level client for the RulesAPI.

    This class provides a thin wrapper around the autogenerated bindings for the RulesAPI.
    """

    def __init__(self, grpc_client: GrpcClient):
        """Initialize the RulesLowLevelClient.

        Args:
            grpc_client: The gRPC client to use for making API calls.
        """
        super().__init__(grpc_client)

    async def get_rule(self, rule_id: str | None = None, client_key: str | None = None) -> Rule:
        """Get a rule by rule_id or client_key.

        Args:
            rule_id: The rule ID to get.
            client_key: The client key to get.

        Returns:
            The Rule.

        Raises:
            ValueError: If neither rule_id nor client_key is provided.
        """
        request_kwargs: dict[str, Any] = {}
        if rule_id is not None:
            request_kwargs["rule_id"] = rule_id
        if client_key is not None:
            request_kwargs["client_key"] = client_key

        request = GetRuleRequest(**request_kwargs)
        response = await self._grpc_client.get_stub(RuleServiceStub).GetRule(request)
        grpc_rule = cast("GetRuleResponse", response).rule
        return Rule._from_proto(grpc_rule)

    def _update_rule_request_from_create(self, create: RuleCreate) -> UpdateRuleRequest:
        """Create an UpdateRuleRequest from a RuleCreate object.

        Args:
            create: The RuleCreate model with the rule configuration.

        Returns:
            The UpdateRuleRequest proto message.
        """
        expression_proto = RuleConditionExpression(
            calculated_channel=CalculatedChannelConfig(
                expression=create.expression,
                channel_references={
                    c.channel_reference: _channel_reference_to_proto(c)
                    for c in create.channel_references
                },
            )
        )
        conditions_request = [
            UpdateConditionRequest(
                expression=expression_proto,
                actions=[cast("RuleAction", create.action)._to_update_request()],
            )
        ]
        update_request = UpdateRuleRequest(
            name=create.name,
            description=create.description,
            organization_id=create.organization_id or "",
            client_key=create.client_key,
            is_external=create.is_external,
            is_live_evaluation_enabled=create.evaluate_on_live_data,
            conditions=conditions_request,
            asset_configuration=RuleAssetConfiguration(
                asset_ids=cast("list[str]", create.asset_ids or []),
                tag_ids=create.asset_tag_ids or [],
            ),
            contextual_channels=ContextualChannels(
                channels=[ChannelReferenceProto(name=c) for c in create.contextual_channels or []]
            ),  # type: ignore
        )
        return update_request

    async def batch_get_rules(
        self, rule_ids: list[str] | None = None, client_keys: list[str] | None = None
    ) -> list[Rule]:
        """Get multiple rules by rule_ids or client_keys.

        Args:
            rule_ids: List of rule IDs to get.
            client_keys: List of client keys to get.

        Returns:
            List of Rules.

        Raises:
            ValueError: If neither rule_ids nor client_keys is provided.
        """
        if rule_ids is None and client_keys is None:
            raise ValueError("Either rule_ids or client_keys must be provided")

        request_kwargs: dict[str, Any] = {}
        if rule_ids is not None:
            request_kwargs["rule_ids"] = rule_ids
        if client_keys is not None:
            request_kwargs["client_keys"] = client_keys

        request = BatchGetRulesRequest(**request_kwargs)
        response = await self._grpc_client.get_stub(RuleServiceStub).BatchGetRules(request)
        return [Rule._from_proto(rule) for rule in response.rules]

    async def create_rule(
        self,
        *,
        create: RuleCreate,
    ) -> Rule:
        """Create a new rule.

        Args:
            create: The RuleCreate model with the rule configuration.

        Returns:
            The created Rule.
        """
        update_request = self._update_rule_request_from_create(create)
        request = CreateRuleRequest(update=update_request)
        created_rule = cast(
            "CreateRuleResponse",
            await self._grpc_client.get_stub(RuleServiceStub).CreateRule(request),
        )
        return await self.get_rule(rule_id=created_rule.rule_id, client_key=create.client_key)

    def _update_rule_request_from_update(
        self, rule: Rule, update: RuleUpdate, version_notes: str | None = None
    ) -> UpdateRuleRequest:
        """Build a complete UpdateRuleRequest. The service does not accept a field mask."""
        if rule.proto is None:
            raise ValueError("A saved rule is required to build an update request")
        fields = update.model_fields_set
        context = None
        if "contextual_channels" in fields:
            context = ContextualChannels(
                channels=[ChannelReferenceProto(name=n) for n in update.contextual_channels or []]
            )
        elif rule.proto.HasField("contextual_channels"):
            context = rule.proto.contextual_channels

        asset_ids = update.asset_ids if "asset_ids" in fields else rule.asset_ids
        tag_ids = update.asset_tag_ids if "asset_tag_ids" in fields else rule.asset_tag_ids
        return UpdateRuleRequest(
            rule_id=rule.id_,
            name=rule.name if update.name is None else update.name,
            description=rule.description if update.description is None else update.description,
            organization_id=update.organization_id or "",
            client_key=update.client_key,
            version_notes=version_notes or "",
            conditions=_conditions_for_update(rule.proto, update),
            asset_configuration=RuleAssetConfiguration(
                asset_ids=cast("list[str]", asset_ids or []),
                tag_ids=tag_ids or [],
            ),
            is_external=update.is_external if "is_external" in fields else rule.is_external,
            is_archived=rule.is_archived if update.is_archived is None else update.is_archived,
            is_live_evaluation_enabled=(
                update.evaluate_on_live_data
                if "evaluate_on_live_data" in fields
                else rule.evaluate_on_live_data
            ),
            contextual_channels=context,
            metadata=rule.proto.metadata,
        )

    async def _full_rule_for_update(self, rule: Rule) -> Rule:
        # ListRules and BatchGetRules cap metadata per rule. A partial list would erase the rest.
        if rule.proto is None or len(rule.proto.metadata) == _RULE_LIST_METADATA_LIMIT:
            return await self.get_rule(rule_id=rule._id_or_error)
        return rule

    async def update_rule(
        self, rule: Rule, update: RuleUpdate, version_notes: str | None = None
    ) -> Rule:
        """Update a rule. Also handles archive/unarchive to behave similar to other low-level clients.

        Args:
            rule: The rule to update.
            update: The update to apply.
            version_notes: Notes to include in the rule version.

        Returns:
            The updated Rule.
        """

        update.resource_id = rule.id_
        if update.model_fields_set - {"is_archived"}:
            rule = await self._full_rule_for_update(rule)
            update_request = self._update_rule_request_from_update(rule, update, version_notes)

            response = await self._grpc_client.get_stub(RuleServiceStub).UpdateRule(update_request)
            _ = cast("UpdateRuleResponse", response)

        if update.is_archived is not None:
            if update.is_archived:
                await self.archive_rule(rule_id=rule.id_)
            else:
                await self.unarchive_rule(rule_id=rule.id_)

        # Get the updated rule
        return await self.get_rule(rule_id=rule.id_)

    async def batch_update_rules(
        self,
        rules: Sequence[RuleCreate | RuleUpdate],
        validate_only: bool = False,
        override_expression_validation: bool = False,
    ) -> BatchUpdateRulesResponse:
        """Batch update or create rules.

        Args:
            rules: List of rule creates or updates to apply. RuleUpdate objects must have
                resource_id set.

        Returns:
            The batch update response.

        Raises:
            ValueError: If any RuleUpdate objects are missing resource_id or the rule is not found for updating.
        """
        # A create can also update an existing rule by client key.
        rule_ids: list[str] = []
        client_keys: list[str] = []
        for rule in rules:
            if isinstance(rule, RuleUpdate):
                if rule.resource_id is None:
                    raise ValueError("RuleUpdate objects must have resource_id set")
                rule_ids.append(rule.resource_id)
            elif rule.client_key:
                client_keys.append(rule.client_key)

        existing_rules = (
            await self.batch_get_rules(rule_ids=rule_ids, client_keys=client_keys)
            if rule_ids or client_keys
            else []
        )
        by_id = {r.id_: r for r in existing_rules}
        by_key = {r.client_key: r for r in existing_rules if r.client_key}

        # Build update requests maintaining the input order
        update_requests: list[UpdateRuleRequest] = []
        for rule in rules:
            if isinstance(rule, RuleCreate):
                update_request = self._update_rule_request_from_create(rule)
                # RuleCreate has no metadata field. An empty list would erase saved metadata.
                if rule.client_key and rule.client_key in by_key:
                    saved = await self._full_rule_for_update(by_key[rule.client_key])
                    if saved.proto is None:
                        raise ValueError("Cannot preserve metadata without the saved rule")
                    update_request.metadata.extend(saved.proto.metadata)
            else:
                existing_rule = by_id.get(rule.resource_id)
                if existing_rule is None:
                    raise ValueError(
                        f"Rule with resource_id {rule.resource_id} not found for update"
                    )
                existing_rule = await self._full_rule_for_update(existing_rule)
                update_request = self._update_rule_request_from_update(existing_rule, rule)
            update_requests.append(update_request)

        # Call the batch update request
        request = BatchUpdateRulesRequest(
            rules=update_requests,
            validate_only=validate_only,
            override_expression_validation=override_expression_validation,
        )  # type: ignore
        response = await self._grpc_client.get_stub(RuleServiceStub).BatchUpdateRules(request)
        return cast("BatchUpdateRulesResponse", response)

    async def archive_rule(self, rule_id: str | None = None, client_key: str | None = None) -> None:
        """Archive a rule.

        Args:
            rule_id: The rule ID to archive.
            client_key: The client key to archive.

        Raises:
            ValueError: If neither rule_id nor client_key is provided.
        """
        if rule_id is None and client_key is None:
            raise ValueError("Either rule_id or client_key must be provided")

        request_kwargs: dict[str, Any] = {}
        if rule_id is not None:
            request_kwargs["rule_id"] = rule_id
        if client_key is not None:
            request_kwargs["client_key"] = client_key

        request = ArchiveRuleRequest(**request_kwargs)
        await self._grpc_client.get_stub(RuleServiceStub).ArchiveRule(request)

    async def batch_archive_rules(
        self, rule_ids: list[str] | None = None, client_keys: list[str] | None = None
    ) -> None:
        """Batch archive rules.

        Args:
            rule_ids: List of rule IDs to archive.
            client_keys: List of client keys to archive. If both are provided, rule_ids will be used.

        Raises:
            ValueError: If neither rule_ids nor client_keys is provided.
        """
        if rule_ids is None and client_keys is None:
            raise ValueError("Either rule_ids or client_keys must be provided")

        request_kwargs: dict[str, Any] = {}
        if rule_ids is not None:
            request_kwargs["rule_ids"] = rule_ids
        if client_keys is not None:
            request_kwargs["client_keys"] = client_keys

        request = BatchArchiveRulesRequest(**request_kwargs)
        await self._grpc_client.get_stub(RuleServiceStub).BatchArchiveRules(request)

    async def unarchive_rule(
        self, rule_id: str | None = None, client_key: str | None = None
    ) -> Rule:
        """Unarchive a rule.

        Args:
            rule_id: The rule ID to unarchive.
            client_key: The client key to unarchive.

        Returns:
            The unarchived Rule.

        Raises:
            ValueError: If neither rule_id nor client_key is provided.
        """
        request_kwargs: dict[str, Any] = {}
        if rule_id is not None:
            request_kwargs["rule_id"] = rule_id
        if client_key is not None:
            request_kwargs["client_key"] = client_key

        request = UnarchiveRuleRequest(**request_kwargs)
        await self._grpc_client.get_stub(RuleServiceStub).UnarchiveRule(request)
        # Get the unarchived rule
        return await self.get_rule(rule_id=rule_id, client_key=client_key)

    async def batch_unarchive_rules(
        self, rule_ids: list[str] | None = None, client_keys: list[str] | None = None
    ) -> None:
        """Batch unarchive rules.

        Args:
            rule_ids: List of rule IDs to unarchive.
            client_keys: List of client keys to unarchive.

        Raises:
            ValueError: If neither rule_ids nor client_keys is provided.
        """
        request_kwargs: dict[str, Any] = {}
        if rule_ids is not None:
            request_kwargs["rule_ids"] = rule_ids
        if client_keys is not None:
            request_kwargs["client_keys"] = client_keys

        request = BatchUnarchiveRulesRequest(**request_kwargs)
        await self._grpc_client.get_stub(RuleServiceStub).BatchUnarchiveRules(request)

    async def list_rules(
        self,
        *,
        filter_query: str | None = None,
        order_by: str | None = None,
        page_size: int | None = None,
        page_token: str | None = None,
    ) -> tuple[list[Rule], str | None]:
        """List rules."""
        request_kwargs: dict[str, Any] = {}
        if filter_query is not None:
            request_kwargs["filter"] = filter_query
        if order_by is not None:
            request_kwargs["order_by"] = order_by
        if page_size is not None:
            request_kwargs["page_size"] = page_size
        if page_token is not None:
            request_kwargs["page_token"] = page_token

        request = ListRulesRequest(**request_kwargs)
        response = await self._grpc_client.get_stub(RuleServiceStub).ListRules(request)
        return [Rule._from_proto(rule) for rule in response.rules], response.next_page_token

    async def list_all_rules(
        self,
        *,
        filter_query: str | None = None,
        order_by: str | None = None,
        max_results: int | None = None,
        page_size: int | None = DEFAULT_PAGE_SIZE,
    ) -> list[Rule]:
        """List all rules."""
        return await self._handle_pagination(
            self.list_rules,
            kwargs={"filter_query": filter_query},
            page_size=page_size,
            order_by=order_by,
            max_results=max_results,
        )

    async def list_rule_versions(
        self,
        rule_id: str,
        *,
        filter_query: str | None = None,
        order_by: str | None = None,
        page_size: int | None = None,
        page_token: str | None = None,
    ) -> tuple[list[RuleVersion], str]:
        """List rule versions for a rule.

        Args:
            rule_id: The rule ID to list versions for.
            filter_query: Optional CEL filter (fields: rule_version_id, user_notes, change_message).
            order_by: Unused, for _handle_pagination compatibility.
            page_size: Maximum number of versions per page.
            page_token: Token for the next page.

        Returns:
            Tuple of (list of RuleVersions, next page token or empty string).
        """
        _ = order_by
        request_kwargs: dict[str, Any] = {
            "rule_id": rule_id,
            "page_size": page_size or DEFAULT_PAGE_SIZE,
            "page_token": page_token or "",
        }
        if filter_query:
            request_kwargs["filter"] = filter_query
        request = ListRuleVersionsRequest(**request_kwargs)
        response = await self._grpc_client.get_stub(RuleServiceStub).ListRuleVersions(request)
        response = cast("ListRuleVersionsResponse", response)
        versions = [RuleVersion._from_proto(p) for p in response.rule_versions]
        return versions, response.next_page_token or ""

    async def list_all_rule_versions(
        self,
        rule_id: str,
        *,
        filter_query: str | None = None,
        max_results: int | None = None,
        page_size: int | None = DEFAULT_PAGE_SIZE,
    ) -> list[RuleVersion]:
        """List all rule versions for a rule, with optional CEL filter."""
        return await self._handle_pagination(
            self.list_rule_versions,
            kwargs={"rule_id": rule_id, "filter_query": filter_query},
            page_size=page_size,
            max_results=max_results,
        )

    async def evaluate_rules(
        self,
        *,
        run_id: str | None = None,
        asset_ids: list[str] | None = None,
        all_applicable_rules: bool | None = None,
        start_time: datetime | None = None,
        end_time: datetime | None = None,
        rule_ids: list[str] | None = None,
        rule_version_ids: list[str] | None = None,
        report_template_id: str | None = None,
        report_name: str | None = None,
        tags: list[str | Tag] | None = None,
        organization_id: str | None = None,
    ) -> tuple[int, str | None, Job | None]:
        """Evaluate rules.

        Args:
            run_id: The run ID to evaluate.
            asset_ids: The asset IDs to evaluate.
            start_time: The start time of the run.
            end_time: The end time of the run.
            all_applicable_rules: Whether to evaluate all rules applicable to the selected run, assets, or time range.
            rule_ids: The rule IDs to evaluate.
            rule_version_ids: The rule version IDs to evaluate.
            report_template_id: The report template ID to evaluate.
            report_name: The name of the report to create.
            tags: Optional tags to add to generated annotations.
            organization_id: The organization ID to evaluate.

        Returns:
            The annotation_count, report_id, and job for the pending report.
        """
        if count_non_none(run_id, asset_ids) > 1:
            raise ValueError(
                "Pick only one run_id or asset_ids to select what to evaluate against."
            )

        all_applicable_rules = (
            None if not all_applicable_rules else True
        )  # Cast to None if False so we don't count it against other filters if they aren't opting in.
        if count_non_none(rule_ids, rule_version_ids, report_template_id, all_applicable_rules) > 1:
            raise ValueError(
                "Pick only one rule_ids, rule_version_ids, report_template_id, or all_applicable_rules to further filter which rules to evaluate."
            )

        kwargs = _saved_rule_source(
            rule_ids=rule_ids,
            rule_version_ids=rule_version_ids,
            report_template_id=report_template_id,
        )
        # Time frame filters are run(ID), run_time_range(ID + start/end time), or assets(asset_ids + start/end time)
        if start_time and end_time:
            if run_id:
                kwargs["run_time_range"] = RunTimeRange(
                    run=ResourceIdentifier(id=run_id),
                    start_time=to_timestamp_pb(start_time),
                    end_time=to_timestamp_pb(end_time),
                )
            elif asset_ids:
                kwargs["assets"] = AssetsTimeRange(
                    assets={"ids": {"ids": asset_ids}},  # type: ignore
                    start_time=to_timestamp_pb(start_time),
                    end_time=to_timestamp_pb(end_time),
                )
        elif run_id:
            kwargs["run"] = ResourceIdentifier(id=run_id)
        if all_applicable_rules:
            kwargs["all_applicable_rules"] = all_applicable_rules
        if tags:
            tag_names = [tag.name if isinstance(tag, Tag) else tag for tag in tags]
            kwargs["annotation_options"] = EvaluateRulesAnnotationOptions(
                tags=NamedResources(names=Names(names=tag_names))  # type: ignore[arg-type]
            )
        if report_name:
            kwargs["report_name"] = report_name
        if organization_id:
            kwargs["organization_id"] = organization_id

        request = EvaluateRulesRequest(**kwargs)
        response = await self._grpc_client.get_stub(RuleEvaluationServiceStub).EvaluateRules(
            request
        )
        response = cast("EvaluateRulesResponse", response)
        job_id = response.job_id

        if job_id:
            job = await JobsLowLevelClient(self._grpc_client).get_job(job_id=job_id)
        else:
            job = None
        return response.created_annotation_count, response.report_id, job

    async def evaluate_rules_preview(
        self,
        *,
        run_id: str,
        rules: Sequence[Rule | str] | None = None,
        report_template_id: str | None = None,
        rule_configs: Sequence[RuleCreate] | None = None,
        start_time: datetime | str | int | float | None = None,
        end_time: datetime | str | int | float | None = None,
        organization_id: str | None = None,
    ) -> RulePreviewResult:
        """Preview rules against a run without creating rules or a report."""
        if not isinstance(run_id, str) or not run_id.strip():
            raise ValueError("A run is required for rule preview.")
        if count_non_none(rules, rule_configs, report_template_id) != 1:
            raise ValueError("Provide exactly one of rules, rule_configs, or report_template.")
        if not (rules or report_template_id or rule_configs):
            raise ValueError("The rule selection cannot be empty.")

        if rules:
            sources = _saved_rule_preview_sources(rules)
        elif report_template_id:
            if not isinstance(report_template_id, str) or not report_template_id.strip():
                raise ValueError("The report template ID must be a non-empty string.")
            sources = [_saved_rule_source(report_template_id=report_template_id)]
        else:
            configs = []
            for draft in rule_configs or ():
                if not draft.asset_ids and not draft.asset_tag_ids:
                    raise ValueError(
                        f"Draft rule {draft.name!r} requires asset_ids or asset_tag_ids for preview."
                    )
                configs.append(self._update_rule_request_from_create(draft))

            # The evaluator indexes assets by rule ID. Drafts share an empty ID, so
            # batch only consecutive drafts with the same asset and tag selection.
            sources = [
                {"rule_configs": EvaluateRulesFromRuleConfigs(configs=batch)}
                for _, batch in groupby(configs, key=lambda config: config.asset_configuration)
            ]

        kwargs: dict[str, Any] = {"organization_id": organization_id or ""}
        run = ResourceIdentifier(id=run_id)
        if start_time is not None or end_time is not None:
            kwargs["run_time_range"] = RunTimeRange(
                run=run,
                start_time=to_timestamp_pb(start_time) if start_time is not None else None,
                end_time=to_timestamp_pb(end_time) if end_time is not None else None,
            )
        else:
            kwargs["run"] = run
        stub = self._grpc_client.get_stub(RuleEvaluationServiceStub)
        combined = RulePreviewResult(annotation_count=0, annotations=[])
        for source in sources:
            request = EvaluateRulesPreviewRequest(**source, **kwargs)
            result = RulePreviewResult._from_proto(await stub.EvaluateRulesPreview(request))
            combined.annotation_count += result.annotation_count
            combined.annotations.extend(result.annotations)
        return combined

    async def get_rule_version(self, rule_version_id: str) -> Rule:
        """Get a rule at a specific version by rule_version_id.

        Args:
            rule_version_id: The rule version ID to get.

        Returns:
            The Rule at that version.
        """
        request = GetRuleVersionRequest(rule_version_id=rule_version_id)
        response = await self._grpc_client.get_stub(RuleServiceStub).GetRuleVersion(request)
        grpc_rule = cast("GetRuleVersionResponse", response).rule
        return Rule._from_proto(grpc_rule)

    async def batch_get_rule_versions(self, rule_version_ids: list[str]) -> list[Rule]:
        """Get multiple rules at specific versions by rule_version_ids.

        Args:
            rule_version_ids: The rule version IDs to get.

        Returns:
            List of Rules at those versions (order may match request order).
        """
        request = BatchGetRuleVersionsRequest(rule_version_ids=rule_version_ids)
        response = await self._grpc_client.get_stub(RuleServiceStub).BatchGetRuleVersions(request)
        response = cast("BatchGetRuleVersionsResponse", response)
        return [Rule._from_proto(r) for r in response.rules]
