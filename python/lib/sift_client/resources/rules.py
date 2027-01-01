from __future__ import annotations

import warnings
from typing import TYPE_CHECKING, Any, Sequence

from sift_client._internal.low_level_wrappers.rules import RulesLowLevelClient
from sift_client.errors import SiftWarning
from sift_client.resources._base import ResourceBase
from sift_client.sift_types.asset import Asset
from sift_client.sift_types.report_template import ReportTemplate
from sift_client.sift_types.rule import Rule, RuleCreate, RulePreviewResult, RuleUpdate, RuleVersion
from sift_client.sift_types.run import Run
from sift_client.util import cel_utils as cel

if TYPE_CHECKING:
    import re
    from datetime import datetime

    from sift_client.client import SiftClient
    from sift_client.sift_types.tag import Tag


class RulesAPIAsync(ResourceBase):
    """High-level API for interacting with rules.

    This class provides a Pythonic, notebook-friendly interface for interacting with the RulesAPI.
    It handles automatic handling of gRPC services, seamless type conversion, and clear error handling.

    All methods in this class use the Rule class from the low-level wrapper, which is a user-friendly
    representation of a rule using standard Python data structures and types.
    """

    def __init__(self, sift_client: SiftClient):
        """Initialize the RulesAPI.

        Args:
            sift_client: The Sift client to use.
        """
        super().__init__(sift_client)
        self._low_level_client = RulesLowLevelClient(grpc_client=self.client.grpc_client)

    async def get(
        self,
        *,
        rule_id: str | None = None,
        client_key: str | None = None,
    ) -> Rule:
        """Get a Rule.

        Args:
            rule_id: The ID of the rule.
            client_key: The client key of the rule.

        Returns:
            The Rule.
        """
        rule = await self._low_level_client.get_rule(rule_id=rule_id, client_key=client_key)
        return self._apply_client_to_instance(rule)

    async def list_(
        self,
        *,
        name: str | None = None,
        names: list[str] | None = None,
        name_contains: str | None = None,
        name_regex: str | re.Pattern | None = None,
        # self ids
        rule_ids: list[str] | None = None,
        client_keys: list[str] | None = None,
        # created/modified ranges
        created_after: datetime | None = None,
        created_before: datetime | None = None,
        modified_after: datetime | None = None,
        modified_before: datetime | None = None,
        # created/modified users
        created_by: Any | str | None = None,
        modified_by: Any | str | None = None,
        # metadata
        metadata: list[Any] | None = None,
        # rule specific
        assets: list[str] | list[Asset] | None = None,
        asset_tags: list[str | Tag] | None = None,
        # common filters
        description_contains: str | None = None,
        include_archived: bool = False,
        filter_query: str | None = None,
        order_by: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[Rule]:
        """List rules with optional filtering.

        Args:
            name: Exact name of the rule.
            names: List of rule names to filter by.
            name_contains: Partial name of the rule.
            name_regex: Regular expression string to filter rules by name.
            client_keys: Client keys of rules to filter to.
            rule_ids: IDs of rules to filter to.
            created_after: Rules created after this datetime.
            created_before: Rules created before this datetime.
            modified_after: Rules modified after this datetime.
            modified_before: Rules modified before this datetime.
            created_by: Filter rules created by this User or user ID.
            modified_by: Filter rules last modified by this User or user ID.
            metadata: Filter rules by metadata criteria.
            assets: Filter rules associated with any of these Assets.
            asset_tags: Filter rules associated with any Assets that have these Tag IDs.
            description_contains: Partial description of the rule.
            include_archived: If True, include archived rules in results.
            filter_query: Explicit CEL query to filter rules.
            order_by: Field and direction to order results by.
            limit: Maximum number of rules to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the SDK default.

        Returns:
            A list of Rules that matches the filter.
        """
        filter_parts = [
            *self._build_name_cel_filters(
                name=name,
                names=names,
                name_contains=name_contains,
                name_regex=name_regex,
            ),
            *self._build_time_cel_filters(
                created_after=created_after,
                created_before=created_before,
                modified_after=modified_after,
                modified_before=modified_before,
                created_by=created_by,
                modified_by=modified_by,
            ),
            *self._build_tags_metadata_cel_filters(tag_ids=asset_tags, metadata=metadata),
            *self._build_common_cel_filters(
                description_contains=description_contains,
                include_archived=include_archived,
                filter_query=filter_query,
            ),
        ]
        if rule_ids:
            filter_parts.append(cel.in_("rule_id", rule_ids))
        if client_keys:
            filter_parts.append(cel.in_("client_key", client_keys))
        if assets:
            ids = [a._id_or_error if isinstance(a, Asset) else a or "" for a in assets]
            filter_parts.append(cel.in_("asset_id", ids))
        query_filter = cel.and_(*filter_parts)
        rules = await self._low_level_client.list_all_rules(
            filter_query=query_filter,
            order_by=order_by,
            max_results=limit,
            **({"page_size": page_size} if page_size is not None else {}),
        )
        return self._apply_client_to_instances(rules)

    async def find(self, **kwargs) -> Rule | None:
        """Find a single rule matching the given query. Takes the same arguments as `list`. If more than one rule is found,
        raises an error.

        Args:
            **kwargs: Keyword arguments to pass to `list`.

        Returns:
            The Rule found or None.
        """
        rules = await self.list_(**kwargs)
        if len(rules) > 1:
            raise ValueError("Multiple rules found for query")
        elif len(rules) == 1:
            return rules[0]
        return None

    async def preview(
        self,
        *,
        run: Run | str,
        rules: Rule | str | Sequence[Rule | str] | None = None,
        rule_configs: Sequence[RuleCreate | dict] | None = None,
        report_template: ReportTemplate | str | None = None,
        start_time: datetime | str | int | float | None = None,
        end_time: datetime | str | int | float | None = None,
        organization_id: str | None = None,
    ) -> RulePreviewResult:
        """Preview the annotations rules would generate on a run.

        Choose exactly one rule source. Preview evaluates drafts inline and
        creates no rules, rule versions, reports, or annotations. To limit the
        time window, pass either or both bounds as datetimes, ISO 8601 strings,
        or Unix timestamps in seconds.

        Args:
            run: Run or run ID to evaluate.
            rules: A saved Rule, a rule ID, or a sequence of either. A Rule uses
                its loaded version. An ID uses the current version. Use
                `get(client_key=...)` to look up a rule by client key or
                `get_rule_version(...)` to preview a specific version.
            rule_configs: Unsaved RuleCreate objects or dictionaries as accepted by
                `create`. Each draft must specify `asset_ids` or `asset_tag_ids`.
                Drafts with different asset selections are sent as separate requests.
                The client combines the results automatically.
            report_template: Report template or template ID selecting the rules.
            start_time: Start of the preview window. Defaults to the run start.
            end_time: End of the preview window. Defaults to the run end.
            organization_id: Organization ID for users in multiple organizations.

        Returns:
            The predicted annotation count and available annotation details.

        Raises:
            ValueError: The run is missing, the rule selection is empty or ambiguous,
                or a draft has no asset or tag selection.

        Examples:
            ```python
            rule = client.rules.get(client_key="high-temperature")
            saved = client.rules.preview(run=run, rules=rule)
            preview = client.rules.preview(run=run, rule_configs=[draft])
            for annotation in preview.annotations:
                print(annotation.rule_name, annotation.start_time, annotation.end_time)
            ```
        """
        if isinstance(rules, (Rule, str)):
            rules = [rules]
        for source in (rules, rule_configs):
            if source is not None and (
                isinstance(source, (str, bytes)) or not isinstance(source, Sequence)
            ):
                raise ValueError("Pass a saved rule or ID, or a sequence of rules or drafts.")

        return await self._low_level_client.evaluate_rules_preview(
            run_id=run._id_or_error if isinstance(run, Run) else run,
            rules=rules,
            rule_configs=[RuleCreate.model_validate(config) for config in rule_configs]
            if rule_configs is not None
            else None,
            report_template_id=report_template._id_or_error
            if isinstance(report_template, ReportTemplate)
            else report_template,
            start_time=start_time,
            end_time=end_time,
            organization_id=organization_id,
        )

    async def create(
        self,
        create: RuleCreate | dict | Sequence[RuleCreate | dict],
        *,
        override_expression_validation: bool = True,
    ) -> Rule | list[Rule]:
        """Save one or more rule definitions.

        Reusing a `client_key` updates the same rule and keeps its metadata.
        Omit the key to create a new rule each time. To change only a few
        fields, use `update()`.

        Note:
            Use separate `create()` calls for new rules with and without a `client_key`.

        Args:
            create: A RuleCreate, a dictionary, or a sequence of either.
            override_expression_validation: Allow saving rules with expression errors.

        Warnings:
            SiftWarning: If fewer rules are returned than requested.

        Returns:
            One Rule for a single definition, or a list in input order for a
            sequence, even if the sequence contains only one definition.
        """
        rules: list[RuleCreate] = []
        if isinstance(create, Sequence):
            for c in create:
                if isinstance(c, dict):
                    rules.append(RuleCreate.model_validate(c))
                else:
                    rules.append(c)
        elif isinstance(create, dict):
            rules.append(RuleCreate.model_validate(create))
        else:
            rules.append(create)

        created_rules = await self.batch_update_or_create_rules(
            rules=rules, override_expression_validation=override_expression_validation
        )
        if len(created_rules) != len(rules):
            warnings.warn(
                f"Failed to create all rules: got {len(created_rules)} but expected {len(rules)}",
                SiftWarning,
                stacklevel=2,
            )

        # If there is only one rule to create provided as a dict or RuleCreate, return the single rule.
        if len(created_rules) == 1 and not isinstance(create, Sequence):
            return created_rules[0]

        # Otherwise, return the list of created rules.
        return created_rules

    async def update(
        self,
        rule: Rule | str,
        update: RuleUpdate | dict,
        *,
        version_notes: str | None = None,
    ) -> Rule:
        """Change only the supplied fields of a saved rule.

        For example, `client.rules.update(rule, {"description": "New description"})`
        keeps the existing action, channels, asset selection, and metadata.
        The service does not allow edits to external rules.

        Args:
            rule: The Rule or rule ID to update.
            update: Updates to apply to the Rule.
            version_notes: Notes to include in the rule version.

        Returns:
            The updated Rule.
        """
        rule_obj: Rule
        if isinstance(rule, str):
            rule_obj = await self.get(rule_id=rule)
        else:
            rule_obj = rule

        if isinstance(update, dict):
            update = RuleUpdate.model_validate(update)

        updated_rule = await self._low_level_client.update_rule(
            rule=rule_obj, update=update, version_notes=version_notes
        )
        return self._apply_client_to_instance(updated_rule)

    async def archive(self, rule: str | Rule) -> Rule:
        """Archive a rule.

        Args:
            rule: The id or Rule object of the rule to archive.

        Returns:
            The archived Rule.
        """
        return await self.update(rule=rule, update=RuleUpdate(is_archived=True))

    async def unarchive(self, rule: str | Rule) -> Rule:
        """Unarchive a rule.

        Args:
            rule: The id or Rule object of the rule to unarchive.

        Returns:
            The unarchived Rule.
        """
        return await self.update(rule=rule, update=RuleUpdate(is_archived=False))

    async def batch_update_or_create_rules(
        self,
        rules: Sequence[RuleCreate | RuleUpdate],
        *,
        override_expression_validation: bool = False,
    ) -> list[Rule]:
        """Save full rule definitions and partial updates in one request.

        When creating new rules with and without keys, use separate calls.

        Args:
            rules: RuleCreate definitions and RuleUpdate changes. Set
                `update.resource_id = rule.id_` for each partial update.
            override_expression_validation: Allow saving rules with expression errors.

        Warnings:
            SiftWarning: If not all rules are created or updated.

        Returns:
            The saved rules in input order.

        Raises:
            ValueError: If validation fails or an update has no matching rule.
        """
        # If there are no rules to update/create, return an empty list immediately
        # to avoid unnecessary RPC calls.
        if not rules:
            return []

        # Update/create the rules.
        response = await self._low_level_client.batch_update_rules(
            rules=rules, override_expression_validation=override_expression_validation
        )

        if not response.success:
            raise ValueError(f"Failed to update/create rules {response.validation_results}")

        # Ensure all rules were updated/created.
        if response.rules_created_count + response.rules_updated_count != len(rules):
            warnings.warn(
                f"Not all rules were updated/created: got {response.rules_created_count + response.rules_updated_count} but expected {len(rules)}",
                SiftWarning,
                stacklevel=2,
            )

        # A create with an existing client key updates the rule and returns no new ID.
        client_keys = [r.client_key for r in rules if isinstance(r, RuleCreate) and r.client_key]
        update_ids = [r.resource_id for r in rules if isinstance(r, RuleUpdate)]
        keyless_ids = [i.rule_id for i in response.created_rule_identifiers if not i.client_key]
        saved = await self._low_level_client.batch_get_rules(
            rule_ids=update_ids + keyless_ids, client_keys=client_keys
        )

        # Restore request order when the batch mixes IDs and client keys.
        by_id = {r.id_: r for r in saved}
        by_key = {r.client_key: r for r in saved if r.client_key}
        created_ids = iter(keyless_ids)
        updated_rules = []
        for rule in rules:
            if isinstance(rule, RuleUpdate):
                result = by_id.get(rule.resource_id)
            elif rule.client_key:
                result = by_key.get(rule.client_key)
            else:
                result = by_id.get(next(created_ids, None))
            if result is not None:
                updated_rules.append(result)
        return self._apply_client_to_instances(updated_rules)

    async def list_rule_versions(
        self,
        rule: Rule | str,
        *,
        user_notes_contains: str | None = None,
        change_message_contains: str | None = None,
        rule_version_ids: list[str] | None = None,
        filter_query: str | None = None,
        limit: int | None = None,
        page_size: int | None = None,
    ) -> list[RuleVersion]:
        """List versions of a rule with optional filtering.

        Args:
            rule: The Rule instance or rule ID.
            user_notes_contains: Filter by user notes (notes for a given version) containing this string.
            change_message_contains: Filter by change messages containing this string.
            rule_version_ids: Limit to these rule version IDs.
            filter_query: Raw CEL filter (fields: rule_version_id, user_notes, change_message).
            limit: Maximum number of versions to return. If None, returns all matches.
            page_size: Number of results to fetch per request. Lower this if you hit gRPC
                message size limits on responses. If None, uses the SDK default.

        Returns:
            A list of RuleVersion objects matching the filters, ordered by newest versions first.
        """
        if isinstance(rule, Rule):
            rule_id = rule._id_or_error
        else:
            rule_id = rule

        filter_parts: list[str] = []
        if user_notes_contains:
            filter_parts.append(cel.contains("user_notes", user_notes_contains))
        if change_message_contains:
            filter_parts.append(cel.contains("change_message", change_message_contains))
        if rule_version_ids:
            filter_parts.append(cel.in_("rule_version_id", rule_version_ids))
        if filter_query:
            filter_parts.append(filter_query)
        query_filter = cel.and_(*filter_parts) if filter_parts else None

        return await self._low_level_client.list_all_rule_versions(
            rule_id=rule_id,
            filter_query=query_filter,
            max_results=limit,
            **({"page_size": page_size} if page_size is not None else {}),
        )

    async def get_rule_version(self, rule_version: RuleVersion | str) -> Rule:
        """Get a rule at a specific version by rule version ID.

        Args:
            rule_version: The RuleVersion instance or rule version ID.

        Returns:
            The Rule at that version.
        """
        if isinstance(rule_version, RuleVersion):
            rule_version_id = rule_version.rule_version_id
        else:
            rule_version_id = rule_version
        rule = await self._low_level_client.get_rule_version(rule_version_id=rule_version_id)
        return self._apply_client_to_instance(rule)

    async def batch_get_rule_versions(
        self, rule_versions: list[RuleVersion] | list[str]
    ) -> list[Rule]:
        """Get multiple rules at specific versions by rule version IDs.

        Args:
            rule_versions: List of RuleVersion instances or rule version IDs.

        Returns:
            List of Rules at those versions.
        """
        rule_version_ids = [
            rv.rule_version_id if isinstance(rv, RuleVersion) else rv for rv in rule_versions
        ]
        rules = await self._low_level_client.batch_get_rule_versions(
            rule_version_ids=rule_version_ids
        )
        return self._apply_client_to_instances(rules)
