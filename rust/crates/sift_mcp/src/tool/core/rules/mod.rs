use rmcp::{
    ErrorData,
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    tool, tool_router,
};
use rmcp::{RoleServer, service::RequestContext};
use serde::Deserialize;
use sift_rs::{
    rules::v1::{UpdateConditionRequest, UpdateRuleRequest},
    webhooks::v1::Webhook,
};

use crate::{
    error::{self, from_anyhow},
    server::SiftMcpCore,
    service::rules::{RuleService, RuleUpdate},
    tool::common::{
        ListParams,
        bulk::{BulkItems, Op},
        exactly_one, list_body, read_result, require_non_empty, require_one_condition, url_clause,
        with_urls,
    },
};

#[cfg(test)]
mod test;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateRuleItem {
    rule_json: String,
    webhook_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RuleVersionListParams {
    rule_id: String,
    filter: Option<String>,
    limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateRuleItem {
    rule_id: String,
    name: Option<String>,
    description: Option<String>,
    version_notes: Option<String>,
    is_live_evaluation_enabled: Option<bool>,
    asset_ids: Option<Vec<String>>,
    tag_ids: Option<Vec<String>>,
    conditions_json: Option<String>,
    webhook_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RuleArchiveItem {
    rule_id: Option<String>,
    client_key: Option<String>,
}

#[tool_router(router = rules_router, vis = "pub(crate)")]
impl SiftMcpCore {
    #[tool(
        name = "list_rules",
        description = "
            List rules in Sift, optionally filtered by a CEL expression and ordered by one or more fields.

            Output:
              - `{ \"rules\": [Rule, ...] }`. Each item is the full Sift `Rule` shape including `rule_id`,
                `client_key`, `name`, `description`, `is_enabled`, `is_external`, `is_archived`,
                `archived_date`, `is_live_evaluation_enabled`, `organization_id`, `conditions`, `rule_version`,
                `current_version_id`, `asset_configuration` (asset_ids + tag_ids), `contextual_channels`,
                `metadata`, and timestamps, plus an added `url` field with the rule's Sift web link
                (`<host>/rules/<rule_id>`). `url` is omitted when the host can't be derived. Present each rule
                to the user as a Markdown link with its name as the text and `url` as the target.
              - Fields at their proto3 default are OMITTED from the JSON: a missing `is_external`,
                `is_live_evaluation_enabled`, `is_enabled`, or `is_archived` key means `false`, not \"unknown\".
                Do not fall back to another API to read these; absence IS the value.
              - `count`: how many items THIS response carries — read it instead of
                counting the array yourself. It is the size of the page you got back, not
                how many items match `filter`.
              - `has_more`: `true` when the service hit `limit` with matches left over, so
                this page is not the whole set. Never report `count` as a total while
                `has_more` is `true` — narrow `filter` or raise `limit` and ask again.

            Parameters:
              - `filter`: CEL expression. Pass an empty string to list everything. Filterable fields:
                `rule_id`, `client_key`, `name`, `description`, `is_external`, `asset_id`, `tag_id`,
                `created_date`, `created_by_user_id`, `metadata`, `modified_date`, `modified_by_user_id`,
                `deleted_date`, `is_archived`, `archived_date`, `is_live_evaluation_enabled`.
                Reference metadata entries as `metadata[\"<key>\"]` (e.g. `metadata[\"severity\"] == \"high\"`).
                When filtering or searching, use `name.matches(\"(?i)avionics\")`, not `==`. Use `==` only for an
                exact value from a prior result. `contains`/`startsWith`/`endsWith` are case-SENSITIVE:
                `contains(\"Avionics\")` silently misses `avionics-power-limit`.
                Folder membership is filterable via `folders` and `activeFolders` (folder-id lists;
                `activeFolders` excludes archived folders): `\"<folder_id>\" in folders` returns rules in a
                folder, `size(activeFolders) == 0` returns uncategorized rules.
              - `order_by`: optional comma-separated `FIELD_NAME[ desc]` list. Orderable fields:
                `created_date`, `modified_date`. Default sort is `created_date desc` (newest first).
                Example: `\"created_date desc,modified_date\"`.
              - `limit`: max items to return. Start at 50 and only raise it if the result is capped
                and you still need more. Values are clamped to `1..=200`; omitting it defaults to 50.
              - `fields`: optional array of field names to keep on each item, e.g.
                `[\"name\"]`. Omit it for the full object. Names match case-insensitively
                and ignore underscores and hyphens, so `asset_id`, `assetId` and
                `asset-id` all work. Any name that matched nothing on any returned item
                is listed in `unmatched_fields`; an empty page reports none, since it
                says nothing about whether a name was spelled right.
                Reach for this whenever you need only a few fields: full objects are wide,
                and a large listing can exceed the response size limit without it.

            Errors:
              - `INVALID_PARAMS` if `filter` is not a valid CEL expression or `order_by` references an unknown field.
              - `INTERNAL_ERROR` for upstream gRPC failures.

            Guidance:
              - Scope with `asset_id == \"...\"` when the rule's target asset is known — it's the most selective
                field for narrowing rule listings.
              - Default add `is_archived == false` to the filter. Include archived rules only when the user
                explicitly asks for them.
              - Use `is_live_evaluation_enabled == true` to find only rules that run against live data.
        ",
        annotations(title = "rules/list_rules", read_only_hint = true)
    )]
    pub async fn list_rules(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<ListParams>,
    ) -> error::McpResult {
        let Parameters(ListParams {
            filter,
            order_by,
            limit,
            fields,
        }) = params;

        let page = self
            .rule_service
            .list_rules(&context, filter, order_by, limit)
            .await
            .map_err(from_anyhow)?;

        let rules = with_urls(&page.items, |r| {
            self.url_service.build_rule_url(&r.rule_id).ok()
        })?;

        Ok(list_body("rules", rules, fields, page.has_more).into_result(None))
    }

    #[tool(
        name = "list_rule_versions",
        description = "
            List the version history of a single Sift rule, newest entries returned by the server, optionally
            filtered by a CEL expression.

            Output:
              - `{ \"rule_versions\": [RuleVersion, ...], \"rule_url\": string|null, \"next_step\": string }`. Each
                item includes `rule_id`, `rule_version_id`, `version`, `created_date`, `created_by_user_id`,
                `version_notes`, and `generated_change_message`. `rule_url` is the rule's Sift web link, or null
                when the host can't be derived.

            Parameters:
              - `rule_id`: required. The rule whose versions to list.
              - `filter`: optional CEL expression. Filterable fields: `rule_version_id`, `user_notes`, and
                `change_message`. Omit or pass an empty string to list all versions. There is no `name` here;
                `user_notes` and `change_message` are the text fields. When filtering or searching them, use
                `change_message.matches(\"(?i)asset\")`, not `==`. Use `==` only for an exact value from a prior
                result. `contains`/`startsWith`/`endsWith` are case-SENSITIVE: `contains(\"Asset\")` silently
                misses `asset renamed`.
              - `limit`: max items to return. Start at 50 and only raise it if the result is capped
                and you still need more. Values are clamped to `1..=200`; omitting it defaults to 50.

            Errors:
              - `INVALID_PARAMS` if `filter` is not a valid CEL expression.
              - `INTERNAL_ERROR` for upstream gRPC failures.

            Guidance:
              - Use this to review how a rule changed over time, or to find a specific `rule_version_id` before
                inspecting or referencing that version. Resolve the `rule_id` with `list_rules` first if you only
                have the rule name.
        ",
        annotations(title = "rules/list_rule_versions", read_only_hint = true)
    )]
    pub async fn list_rule_versions(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<RuleVersionListParams>,
    ) -> error::McpResult {
        let Parameters(RuleVersionListParams {
            rule_id,
            filter,
            limit,
        }) = params;

        let rule_url = rule_url_for(self, &rule_id);

        let rule_versions = self
            .rule_service
            .list_rule_versions(&context, rule_id, filter.unwrap_or_default(), limit)
            .await
            .map_err(from_anyhow)?;

        let next_step = format!(
            "Listed {} rule versions.{} Surface the version history to the user.",
            rule_versions.len(),
            url_clause("rule", None, rule_url.as_deref()),
        );

        Ok(read_result(
            serde_json::json!({
                "rule_versions": rule_versions,
                "rule_url": rule_url,
                "next_step": next_step,
            }),
            next_step,
        ))
    }

    #[tool(
        name = "create_rule",
        description = "
            Create one or more Sift rules, each from a full rule definition supplied as a JSON string.
            This is a WRITE.

            Output:
              - `{ requested_count, selected_count, not_selected, created_count, successes, failures,
                not_attempted, next_step }`. `successes` holds `{ index, result }` per created item, where
                `index` is the item's zero-based position in `items`. `failures` holds `{ index, error,
                outcome_unknown }`. `not_attempted` lists items skipped after a backend-wide error. Any
                failure sets `isError`. Each `result` is:
                - `{ \"rule_id\": \"<id>\", \"name\": string, \"rule_url\": string|null, \"webhooks\": [...] }`.
                  `rule_id` is the server-assigned id of the new rule; `rule_url` is its Sift web link
                  (`<host>/rules/<rule_id>`), or null when the host can't be derived. `webhooks` lists
                  `{ webhook_id, name }` for each webhook the rule calls, and is present only when the item set
                  `webhook_ids`.

            Parameters:
              - `items`: one object per rule. Each item takes:
                - `rule_json`: a JSON object matching `protos/sift/rules/v1/rules.proto::UpdateRuleRequest`. Use the
                  proto field names. Omit `rule_id` (this is a create). Key fields:
                  - `name` (required), `description` (required).
                  - `conditions` (required): exactly one `{ \"expression\": {...}, \"actions\": [...] }`; Sift
                    rejects more. The expression shape is non-trivial; mirror an existing rule retrieved via
                    `list_rules` rather than authoring blind.
                  - `actions`: include one annotation action so violations are recorded:
                    `{ \"action_type\": \"ANNOTATION\", \"configuration\": { \"annotation\": { \"tag_ids\": [],
                    \"annotation_type\": \"ANNOTATION_TYPE_DATA_REVIEW\" } } }`. Put webhooks in
                    `webhook_ids`, not here. Sift rejects `NOTIFICATION` actions on rules.
                  - `asset_configuration`: `{ \"asset_ids\": [...], \"tag_ids\": [...] }` — which assets/tags the
                    rule applies to.
                  - `metadata` (required): array of metadata values (may be empty: `[]`).
                  - `client_key` (optional): a caller-defined identifier. Immutable after creation.
                  - `is_live_evaluation_enabled` (optional): evaluate against live data.
                - `webhook_ids`: optional. Webhooks from `list_webhooks` to call when the condition is violated
                  and again when it resolves. Use it when the user asks to be notified or alerted outside Sift.

            Errors:
              - `INVALID_PARAMS` before any write if `items` is empty or has more than 100 entries, or an
                item has an unknown field or a `rule_json` that is not valid JSON, does not match the rule
                schema, does not hold exactly one condition, or holds a webhook action. The message names the
                item index.
              - Once writing starts, an item-specific error fails only that item: `RESOURCE_NOT_FOUND` if a
                `webhook_ids` entry matches no webhook, `INVALID_PARAMS` if a webhook is archived, or an
                invalid value such as a referenced asset that does not exist. A backend-wide error stops the
                remaining items; earlier creates stay committed.

            Guidance:
              - Rule expressions are complex. Retrieve a similar rule with `list_rules` first and adapt its
                expression; do not invent one.
              - This creates a live resource. Confirm the rule's name, the target assets/tags, the conditions,
                and any webhooks with the user before calling. Do not silently default them.
              - Items run sequentially, one create per item; this is not an atomic batch. Never replay
                the whole call after a partial failure. Retry only failed items, and check any
                `outcome_unknown` item first, since its create may have committed.
              - Use one call with several items, not repeated calls, when creating several rules.
        ",
        annotations(
            title = "rules/create_rule",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
        )
    )]
    pub async fn create_rule(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<CreateRuleItem>>,
    ) -> error::McpResult {
        self.require_create()?;
        self.bulk_write(
            Op::Create,
            params.0,
            "rule",
            |item: CreateRuleItem| {
                let definition = parse_rule_definition(&item.rule_json)?;
                if definition.rule_id.is_some() {
                    return Err(ErrorData::invalid_params(
                        "omit `rule_id`; this tool only creates",
                        None,
                    ));
                }
                validate_conditions("rule_json", &definition.conditions)?;
                Ok((definition, item.webhook_ids))
            },
            |_| None,
            |(definition, webhook_ids)| self.create_rule_item(&context, definition, webhook_ids),
        )
        .await
    }

    async fn create_rule_item(
        &self,
        context: &RequestContext<RoleServer>,
        definition: UpdateRuleRequest,
        webhook_ids: Option<Vec<String>>,
    ) -> error::McpResult {
        let webhooks = match &webhook_ids {
            Some(webhook_ids) => Some(self.resolve_webhooks(context, webhook_ids, &[]).await?),
            None => None,
        };
        let name = definition.name.clone();
        let rule_id = self
            .rule_service
            .create_rule(context, definition, webhook_ids.unwrap_or_default())
            .await
            .map_err(from_anyhow)?;

        let mut body = serde_json::json!({
            "rule_id": rule_id,
            "name": name,
            "rule_url": rule_url_for(self, &rule_id),
        });
        if let Some(webhooks) = &webhooks {
            body["webhooks"] = webhook_refs(webhooks);
        }
        Ok(CallToolResult::structured(body))
    }

    #[tool(
        name = "update_rule",
        description = "
            Update fields of existing Sift rules, preserving omitted fields. This is a WRITE.

            Output:
              - `{ requested_count, selected_count, not_selected, updated_count, successes, failures,
                not_attempted, next_step }`. Successes: `{ index, result }`; failures: `{ index, error,
                outcome_unknown }`. Indices refer to input positions; backend failures leave a `not_attempted`
                tail. Any failure sets `isError`. Each result is:
                - `{ \"rule_id\": \"<id>\", \"rule_url\": string|null, \"webhooks\": [...], \"warning\": string }`.
                  `rule_url` is the rule's Sift web link, or null when the host can't be derived. `webhooks`
                  lists `{ webhook_id, name }` for each webhook the rule now calls, and is present only when
                  the item set `webhook_ids`. `warning` is present when the update detached a webhook or kept
                  an archived one, which Sift never calls.

            Parameters:
              - `items`: one object per rule, each with:
                - `rule_id`: required. The rule to update.
                - `name`: optional. New rule name.
                - `description`: optional. New description.
                - `version_notes`: optional. Notes attached to this update in the rule's version history.
                - `is_live_evaluation_enabled`: optional. Enable or disable live evaluation.
                - `asset_ids`: optional. Replaces the rule's set of target asset ids.
                - `tag_ids`: optional. Replaces the rule's set of target tag ids.
                - `conditions_json`: optional. Replaces the rule's conditions. A JSON array matching the
                  `conditions` field of `create_rule`'s `rule_json`, without webhook actions. Omit it to keep
                  the existing conditions unchanged — only provide it when you intend to rewrite the rule's logic.
                - `webhook_ids`: optional. Replaces the rule's set of webhooks, from `list_webhooks`, that it
                  calls when its condition is violated and again when it resolves. Include the ids it already
                  calls (`conditions[].actions[].configuration.webhook.webhook_id` in `list_rules`), archived
                  ones too, to keep them; `[]` removes them all. Omit it to keep the current webhooks, even
                  when `conditions_json` is set.
                - At least one field besides `rule_id` must be set.

            Errors:
              - `INVALID_PARAMS` before any write if `items` is empty or has more than 100 entries, if two
                items target the same `rule_id`, or if an item has an unknown field, an empty `rule_id`, no
                field besides `rule_id`, or a `conditions_json` that is not a valid conditions array of exactly
                one condition or holds a webhook action. The message names the item index.
              - Once writing starts, an item-specific error fails only that item: `RESOURCE_NOT_FOUND` for a
                missing rule or a `webhook_ids` entry that matches no webhook, `INVALID_PARAMS` if a webhook the
                rule does not already call is archived, or invalid values or no permission on that rule. A
                backend-wide error stops the remaining items; earlier updates stay committed.

            Guidance:
              - Prefer this over recreating a rule. To change only the name, pass `rule_id` and `name`; the
                conditions, metadata, webhooks, and asset targeting are preserved automatically.
              - Confirm the intended changes with the user before calling.
              - Items run sequentially, one update per item; this is not an atomic batch. Never replay
                the whole call after a partial failure. Retry only failed items.
              - Use one call with several items, not repeated calls, when updating several rules.
        ",
        annotations(
            title = "rules/update_rule",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
        )
    )]
    pub async fn update_rule(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<UpdateRuleItem>>,
    ) -> error::McpResult {
        self.require_destructive()?;
        self.bulk_write(
            Op::Update,
            params.0,
            "rule",
            rule_update,
            |(rule_id, _)| Some(rule_id.clone()),
            |(rule_id, changes)| self.update_rule_item(&context, rule_id, changes),
        )
        .await
    }

    async fn update_rule_item(
        &self,
        context: &RequestContext<RoleServer>,
        rule_id: String,
        changes: RuleUpdate,
    ) -> error::McpResult {
        let webhook_ids = changes.webhook_ids.clone();
        let pending = self
            .rule_service
            .prepare_update(context, rule_id, changes)
            .await
            .map_err(from_anyhow)?;
        let webhooks = match &webhook_ids {
            Some(webhook_ids) => Some(
                self.resolve_webhooks(context, webhook_ids, &pending.current_webhook_ids)
                    .await?,
            ),
            None => None,
        };
        let detached_webhook_ids = pending.detached_webhook_ids.clone();
        let rule_id = self
            .rule_service
            .save_update(context, pending)
            .await
            .map_err(from_anyhow)?;

        let mut body = serde_json::json!({
            "rule_id": rule_id,
            "rule_url": rule_url_for(self, &rule_id),
        });
        if let Some(webhooks) = &webhooks {
            body["webhooks"] = webhook_refs(webhooks);
            let detached = self.detached_names(context, &detached_webhook_ids).await;
            if let Some(warning) = webhook_warning(webhooks, &detached) {
                body["warning"] = warning.into();
            }
        }
        Ok(CallToolResult::structured(body))
    }

    #[tool(
        name = "archive_rule",
        description = "
            Archive one or more Sift rules so they no longer evaluate. This is a WRITE. Reversible with
            `unarchive_rule`.

            Output:
              - `{ requested_count, selected_count, not_selected, archived_count, successes, failures,
                not_attempted, next_step }`. Successes: `{ index, result }`; failures: `{ index, error,
                outcome_unknown }`. Indices refer to input positions; backend failures leave a `not_attempted`
                tail. Any failure sets `isError`. Each result is:
                - `{ \"rule_id\": \"<id>\", \"name\": string, \"archived\": true, \"rule_url\": string|null }`.
                  `rule_url` is the rule's Sift web link, or null when the host can't be derived.

            Parameters:
              - `items`: one object per rule, each with exactly one of:
                - `rule_id`: the id of the rule to archive.
                - `client_key`: the caller-defined key of the rule to archive.

            Errors:
              - `INVALID_PARAMS` before any write if `items` is empty or has more than 100 entries, if two
                items name the same rule id or client key, or if an item sets neither or both of `rule_id`
                and `client_key`. The message names the item index.
              - Once writing starts, an item-specific error (`RESOURCE_NOT_FOUND` when no rule matches,
                an external rule, or no permission on that rule) fails only that item. A backend-wide error
                stops the remaining items; earlier archives stay committed.

            Guidance:
              - Archiving stops live evaluation but does not delete the rule; it can be restored with
                `unarchive_rule`. Confirm the target rules with the user before calling.
              - A rule that is already archived counts as a success.
              - Use one call with several items, not repeated calls, when archiving several rules.
        ",
        annotations(
            title = "rules/archive_rule",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
        )
    )]
    pub async fn archive_rule(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<RuleArchiveItem>>,
    ) -> error::McpResult {
        self.require_destructive()?;
        self.set_rules_archived(&context, params, Op::Archive).await
    }

    #[tool(
        name = "unarchive_rule",
        description = "
            Restore one or more previously archived Sift rules so they evaluate again. This is a WRITE.

            Output:
              - `{ requested_count, selected_count, not_selected, unarchived_count, successes, failures,
                not_attempted, next_step }`. Successes: `{ index, result }`; failures: `{ index, error,
                outcome_unknown }`. Indices refer to input positions; backend failures leave a `not_attempted`
                tail. Any failure sets `isError`. Each result is:
                - `{ \"rule_id\": \"<id>\", \"name\": string, \"unarchived\": true, \"rule_url\": string|null }`.
                  `rule_url` is the rule's Sift web link, or null when the host can't be derived.

            Parameters:
              - `items`: one object per rule, each with exactly one of:
                - `rule_id`: the id of the rule to unarchive.
                - `client_key`: the caller-defined key of the rule to unarchive.

            Errors:
              - `INVALID_PARAMS` before any write if `items` is empty or has more than 100 entries, if two
                items name the same rule id or client key, or if an item sets neither or both of `rule_id`
                and `client_key`. The message names the item index.
              - Once writing starts, an item-specific error (`RESOURCE_NOT_FOUND` when no rule matches,
                an external rule, or no permission on that rule) fails only that item. A backend-wide error
                stops the remaining items; earlier unarchives stay committed.

            Guidance:
              - Confirm the target rules with the user before calling.
              - A rule that is not archived counts as a success.
              - Use one call with several items, not repeated calls, when unarchiving several rules.
        ",
        annotations(
            title = "rules/unarchive_rule",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
        )
    )]
    pub async fn unarchive_rule(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<RuleArchiveItem>>,
    ) -> error::McpResult {
        self.require_destructive()?;
        self.set_rules_archived(&context, params, Op::Unarchive)
            .await
    }

    async fn set_rules_archived(
        &self,
        context: &RequestContext<RoleServer>,
        params: Parameters<BulkItems<RuleArchiveItem>>,
        op: Op,
    ) -> error::McpResult {
        self.bulk_write(
            op,
            params.0,
            "rule",
            |item: RuleArchiveItem| {
                exactly_one(("rule_id", item.rule_id), ("client_key", item.client_key))
            },
            |(rule_id, client_key)| {
                Some(if rule_id.is_empty() {
                    format!("client_key:{client_key}")
                } else {
                    format!("rule_id:{rule_id}")
                })
            },
            |(rule_id, client_key)| self.set_rule_archived(context, rule_id, client_key, op),
        )
        .await
    }

    async fn set_rule_archived(
        &self,
        context: &RequestContext<RoleServer>,
        rule_id: String,
        client_key: String,
        op: Op,
    ) -> error::McpResult {
        let rule = self
            .rule_service
            .find_rule(context, rule_id, client_key)
            .await
            .map_err(from_anyhow)?;
        let write = if op == Op::Archive {
            self.rule_service
                .archive_rule(context, rule.rule_id.clone(), String::new())
                .await
        } else {
            self.rule_service
                .unarchive_rule(context, rule.rule_id.clone(), String::new())
                .await
        };
        write.map_err(from_anyhow)?;

        Ok(CallToolResult::structured(serde_json::json!({
            "rule_id": rule.rule_id,
            "name": rule.name,
            op.state_key(): true,
            "rule_url": rule_url_for(self, &rule.rule_id),
        })))
    }
}

impl SiftMcpCore {
    /// Confirms each webhook exists, and that each one not in `already_attached`
    /// is live, before a rule is pointed at it. Sift accepts an archived webhook
    /// on a rule and then never calls it, so the check has to happen here. An
    /// archived webhook the rule already calls may stay, so passing the rule's
    /// current set back is always safe.
    async fn resolve_webhooks(
        &self,
        context: &RequestContext<RoleServer>,
        webhook_ids: &[String],
        already_attached: &[String],
    ) -> Result<Vec<Webhook>, ErrorData> {
        let webhooks = self
            .webhook_service
            .get_webhooks(context, webhook_ids)
            .await
            .map_err(from_anyhow)?;
        check_webhooks(webhook_ids, webhooks, already_attached)
    }

    /// The names of the webhooks an update detached, for its warning. The rule
    /// is already saved, so a failed lookup falls back to ids instead of
    /// failing the item.
    async fn detached_names(
        &self,
        context: &RequestContext<RoleServer>,
        webhook_ids: &[String],
    ) -> Vec<String> {
        if webhook_ids.is_empty() {
            return Vec::new();
        }
        let webhooks = self
            .webhook_service
            .get_webhooks(context, webhook_ids)
            .await
            .unwrap_or_default();
        webhook_ids
            .iter()
            .map(|id| match webhooks.iter().find(|w| &w.webhook_id == id) {
                Some(webhook) => webhook.name.clone(),
                None => id.clone(),
            })
            .collect()
    }
}

/// Refuses conditions Sift would reject or that would bypass the webhook check.
/// Webhooks reach a rule only through `webhook_ids`, where each is checked
/// before saving, so a webhook action written into the conditions is refused
/// with a pointer to the right parameter.
fn validate_conditions(
    param: &str,
    conditions: &[UpdateConditionRequest],
) -> Result<(), ErrorData> {
    require_one_condition(param, conditions)?;
    if RuleService::has_webhook_action(conditions) {
        return Err(ErrorData::invalid_params(
            format!("`{param}` holds a webhook action; pass webhook ids in `webhook_ids` instead"),
            None,
        ));
    }
    Ok(())
}

/// Fails with `RESOURCE_NOT_FOUND` when an id matches no webhook and with
/// `INVALID_PARAMS` when a webhook outside `already_attached` is archived.
/// Returns the webhooks otherwise.
fn check_webhooks(
    webhook_ids: &[String],
    webhooks: Vec<Webhook>,
    already_attached: &[String],
) -> Result<Vec<Webhook>, ErrorData> {
    let missing: Vec<String> = webhook_ids
        .iter()
        .filter(|id| !webhooks.iter().any(|w| &w.webhook_id == *id))
        .map(|id| format!("`{id}`"))
        .collect();
    if !missing.is_empty() {
        return Err(ErrorData::resource_not_found(
            format!(
                "no webhook has id {}. Find webhook ids with `list_webhooks`.",
                missing.join(", ")
            ),
            None,
        ));
    }

    let archived: Vec<String> = webhooks
        .iter()
        .filter(|w| is_archived(w) && !already_attached.contains(&w.webhook_id))
        .map(|w| format!("`{}` ({})", w.name, w.webhook_id))
        .collect();
    if !archived.is_empty() {
        return Err(ErrorData::invalid_params(
            format!(
                "webhook {} is archived, and Sift never calls an archived webhook. Ask the user \
                 to pick a live one from `list_webhooks` with `is_archived == false`.",
                archived.join(", ")
            ),
            None,
        ));
    }

    Ok(webhooks)
}

fn is_archived(webhook: &Webhook) -> bool {
    webhook.is_archived || webhook.archived_date.is_some()
}

/// The `webhooks` a write result lists: each webhook's id and name.
fn webhook_refs(webhooks: &[Webhook]) -> serde_json::Value {
    webhooks
        .iter()
        .map(|w| serde_json::json!({ "webhook_id": w.webhook_id, "name": w.name }))
        .collect()
}

/// A result `warning` naming the webhooks an update detached, so a set
/// replaced without the rule's current ids does not drop one unnoticed, and
/// any archived ones it keeps, which Sift never calls. `None` when there are
/// none.
fn webhook_warning(webhooks: &[Webhook], detached: &[String]) -> Option<String> {
    let archived: Vec<&str> = webhooks
        .iter()
        .filter(|w| is_archived(w))
        .map(|w| w.name.as_str())
        .collect();
    let mut sentences = Vec::new();
    if !detached.is_empty() {
        sentences.push(format!(
            "The rule no longer calls {}. If the user did not ask to remove it, offer to restore \
             it by passing it in `webhook_ids`.",
            webhook_names(detached)
        ));
    }
    if !archived.is_empty() {
        sentences.push(format!(
            "The rule still lists archived {}, which Sift never calls.",
            webhook_names(&archived)
        ));
    }
    (!sentences.is_empty()).then(|| sentences.join(" "))
}

/// "webhook `a`" or "webhooks `a`, `b`".
fn webhook_names<S: AsRef<str>>(names: &[S]) -> String {
    let list = names
        .iter()
        .map(|name| format!("`{}`", name.as_ref()))
        .collect::<Vec<_>>()
        .join(", ");
    let noun = if names.len() == 1 {
        "webhook"
    } else {
        "webhooks"
    };
    format!("{noun} {list}")
}

fn rule_update(item: UpdateRuleItem) -> Result<(String, RuleUpdate), ErrorData> {
    let UpdateRuleItem {
        rule_id,
        name,
        description,
        version_notes,
        is_live_evaluation_enabled,
        asset_ids,
        tag_ids,
        conditions_json,
        webhook_ids,
    } = item;
    require_non_empty("rule_id", &rule_id)?;
    let conditions = conditions_json
        .as_deref()
        .map(parse_conditions)
        .transpose()?;
    if let Some(conditions) = &conditions {
        validate_conditions("conditions_json", conditions)?;
    }
    let changes = RuleUpdate {
        name,
        description,
        version_notes,
        is_live_evaluation_enabled,
        asset_ids,
        tag_ids,
        conditions,
        webhook_ids,
    };
    let nothing_to_change = changes.name.is_none()
        && changes.description.is_none()
        && changes.version_notes.is_none()
        && changes.is_live_evaluation_enabled.is_none()
        && changes.asset_ids.is_none()
        && changes.tag_ids.is_none()
        && changes.conditions.is_none()
        && changes.webhook_ids.is_none();
    if nothing_to_change {
        return Err(ErrorData::invalid_params(
            "at least one field besides `rule_id` must be set",
            None,
        ));
    }
    Ok((rule_id, changes))
}

/// Build the web URL for a rule when its `rule_id` is known. Returns `None` when
/// `rule_id` is empty (the caller targeted the rule by `client_key`, so there is
/// no id to link) or when the host can't be derived.
fn rule_url_for(server: &SiftMcpCore, rule_id: &str) -> Option<String> {
    if rule_id.is_empty() {
        return None;
    }
    server.url_service.build_rule_url(rule_id).ok()
}

/// Deserialize a rule definition JSON string into an `UpdateRuleRequest`,
/// mapping any parse error to `INVALID_PARAMS` so the agent can correct it.
fn parse_rule_definition(rule_json: &str) -> Result<UpdateRuleRequest, ErrorData> {
    serde_json::from_str::<UpdateRuleRequest>(rule_json).map_err(|e| {
        ErrorData::invalid_params(
            format!("`rule_json` is not a valid rule definition: {e}"),
            None,
        )
    })
}

/// Deserialize a conditions JSON array into `Vec<UpdateConditionRequest>`,
/// mapping any parse error to `INVALID_PARAMS`.
fn parse_conditions(conditions_json: &str) -> Result<Vec<UpdateConditionRequest>, ErrorData> {
    serde_json::from_str::<Vec<UpdateConditionRequest>>(conditions_json).map_err(|e| {
        ErrorData::invalid_params(
            format!("`conditions_json` is not a valid conditions array: {e}"),
            None,
        )
    })
}
