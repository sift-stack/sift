use crate::grpc::GrpcChannelProvider;
use crate::policy::{RetryPolicy, once, with_retry};
use crate::service::common;
use anyhow::{Context, Result};
use rmcp::{RoleServer, service::RequestContext};
use sift_rs::rules::v1::{
    ActionKind, ArchiveRuleRequest, CreateRuleRequest, GetRuleRequest, ListRuleVersionsRequest,
    ListRuleVersionsResponse, ListRulesRequest, ListRulesResponse, Rule, RuleAction,
    RuleActionConfiguration, RuleCondition, RuleVersion, UnarchiveRuleRequest, UpdateActionRequest,
    UpdateConditionRequest, UpdateRuleRequest, WebhookActionConfiguration,
    rule_action_configuration::Configuration, rule_service_client::RuleServiceClient,
};
use std::sync::Arc;
use tonic::Status;

#[cfg(test)]
mod test;

#[derive(Clone)]
pub struct RuleService {
    channel_provider: Arc<dyn GrpcChannelProvider>,
    policy: RetryPolicy,
}

/// A partial set of changes to apply to an existing rule. Every field is
/// optional; `None` means "leave unchanged". This is what makes an update
/// safe: only the fields set here are touched, everything else on the rule is
/// preserved across the full-replace `UpdateRule` RPC.
#[derive(Debug, Default)]
pub struct RuleUpdate {
    pub name: Option<String>,
    pub description: Option<String>,
    pub version_notes: Option<String>,
    pub is_live_evaluation_enabled: Option<bool>,
    pub asset_ids: Option<Vec<String>>,
    pub tag_ids: Option<Vec<String>>,
    pub conditions: Option<Vec<UpdateConditionRequest>>,
    /// Replaces the set of webhooks the rule calls. `None` keeps the current
    /// set, including when `conditions` replaces the actions they sat on.
    pub webhook_ids: Option<Vec<String>>,
}

/// An update merged over the current rule and ready to save with
/// [`RuleService::save_update`]. Splitting the fetch from the save lets the
/// caller check the new webhooks against the ones the rule already calls
/// without fetching the rule twice.
#[derive(Debug)]
pub struct PendingRuleUpdate {
    update: UpdateRuleRequest,
    /// Webhooks the rule calls before the update.
    pub current_webhook_ids: Vec<String>,
    /// Webhooks the rule calls before the update and will no longer call.
    pub detached_webhook_ids: Vec<String>,
}

impl RuleService {
    pub fn new(channel_provider: Arc<dyn GrpcChannelProvider>, policy: RetryPolicy) -> Self {
        Self {
            channel_provider,
            policy,
        }
    }

    pub async fn list_rules(
        &self,
        context: &RequestContext<RoleServer>,
        filter: String,
        order_by: Option<String>,
        limit: Option<u32>,
    ) -> Result<common::Page<Rule>> {
        let (page_size, record_limit) = common::paging(limit);

        let mut page_token = String::new();
        let mut results = Vec::new();
        let mut has_more = false;

        let order_by = order_by.unwrap_or_default();

        loop {
            let channel_provider = Arc::clone(&self.channel_provider);
            let filter = filter.clone();
            let order_by = order_by.clone();
            let token = page_token.clone();

            let resp = with_retry(&self.policy, move || {
                let channel = channel_provider.get(context);
                let filter = filter.clone();
                let order_by = order_by.clone();
                let token = token.clone();
                async move {
                    let mut client = RuleServiceClient::new(channel);
                    client
                        .list_rules(ListRulesRequest {
                            filter,
                            page_size,
                            page_token: token,
                            order_by,
                        })
                        .await
                        .map(|resp| resp.into_inner())
                }
            })
            .await
            .context("failed to query rules")?;

            let ListRulesResponse {
                rules,
                next_page_token,
            } = resp;
            if rules.is_empty() {
                break;
            }
            results.extend(rules);

            if results.len() >= record_limit {
                // The cap, not the end of the data: report that more exist so the
                // caller does not read this page's size as the match total.
                has_more = results.len() > record_limit || !next_page_token.is_empty();
                break;
            }
            if next_page_token.is_empty() {
                break;
            }
            page_token = next_page_token;
        }

        results.truncate(record_limit);

        Ok(common::Page {
            items: results,
            has_more,
        })
    }

    /// Creates a rule from a full rule definition that calls each of
    /// `webhook_ids` when it fires. Returns the new `rule_id`.
    pub async fn create_rule(
        &self,
        context: &RequestContext<RoleServer>,
        mut update: UpdateRuleRequest,
        webhook_ids: Vec<String>,
    ) -> Result<String> {
        Self::attach_webhooks(&mut update.conditions, &webhook_ids);

        let channel_provider = Arc::clone(&self.channel_provider);

        let resp = once(move || async move {
            let mut client = RuleServiceClient::new(channel_provider.get(context));
            client
                .create_rule(CreateRuleRequest {
                    update: Some(update),
                })
                .await
                .map(|resp| resp.into_inner())
        })
        .await
        .context("failed to create rule")?;

        Ok(resp.rule_id)
    }

    /// Fetches the rule and overlays only the fields set in `changes`. The
    /// `UpdateRule` RPC is a full replace, so fields not named in `changes` are
    /// carried over from the current rule. Nothing is written until
    /// [`Self::save_update`].
    pub async fn prepare_update(
        &self,
        context: &RequestContext<RoleServer>,
        rule_id: String,
        changes: RuleUpdate,
    ) -> Result<PendingRuleUpdate> {
        let current = self.find_rule(context, rule_id, String::new()).await?;

        let mut update = Self::rule_to_update_request(current);
        let current_webhook_ids = Self::webhook_ids_in(&update.conditions);

        let RuleUpdate {
            name,
            description,
            version_notes,
            is_live_evaluation_enabled,
            asset_ids,
            tag_ids,
            conditions,
            webhook_ids,
        } = changes;

        if let Some(name) = name {
            update.name = name;
        }
        if let Some(description) = description {
            update.description = description;
        }
        if let Some(version_notes) = version_notes {
            update.version_notes = version_notes;
        }
        if let Some(live) = is_live_evaluation_enabled {
            update.is_live_evaluation_enabled = Some(live);
        }
        if asset_ids.is_some() || tag_ids.is_some() {
            let mut asset_configuration = update.asset_configuration.unwrap_or_default();
            if let Some(asset_ids) = asset_ids {
                asset_configuration.asset_ids = asset_ids;
            }
            if let Some(tag_ids) = tag_ids {
                asset_configuration.tag_ids = tag_ids;
            }
            update.asset_configuration = Some(asset_configuration);
        }
        if let Some(conditions) = conditions {
            update.conditions = conditions;
        }
        let detached_webhook_ids = match webhook_ids {
            Some(webhook_ids) => {
                Self::set_webhooks(&mut update.conditions, &webhook_ids);
                current_webhook_ids
                    .iter()
                    .filter(|id| !webhook_ids.contains(id))
                    .cloned()
                    .collect()
            }
            // Re-attaches the current webhooks when `conditions` replaced the
            // actions they sat on, and changes nothing otherwise.
            None => {
                Self::attach_webhooks(&mut update.conditions, &current_webhook_ids);
                Vec::new()
            }
        };

        Ok(PendingRuleUpdate {
            update,
            current_webhook_ids,
            detached_webhook_ids,
        })
    }

    /// Saves an update from [`Self::prepare_update`]. Returns the `rule_id`.
    pub async fn save_update(
        &self,
        context: &RequestContext<RoleServer>,
        pending: PendingRuleUpdate,
    ) -> Result<String> {
        let update = pending.update;
        let channel_provider = Arc::clone(&self.channel_provider);
        let resp = with_retry(&self.policy, move || {
            let channel = channel_provider.get(context);
            let update = update.clone();
            async move {
                let mut client = RuleServiceClient::new(channel);
                client
                    .update_rule(update)
                    .await
                    .map(|resp| resp.into_inner())
            }
        })
        .await
        .context("failed to update rule")?;

        Ok(resp.rule_id)
    }

    /// Retrieves the latest version of a rule by `rule_id` or `client_key` (the
    /// caller sets exactly one). A missing rule is a `NotFound` status.
    pub async fn find_rule(
        &self,
        context: &RequestContext<RoleServer>,
        rule_id: String,
        client_key: String,
    ) -> Result<Rule> {
        let channel_provider = Arc::clone(&self.channel_provider);
        let target = if rule_id.is_empty() {
            format!("client key '{client_key}'")
        } else {
            format!("id '{rule_id}'")
        };

        let resp = with_retry(&self.policy, move || {
            let channel = channel_provider.get(context);
            let rule_id = rule_id.clone();
            let client_key = client_key.clone();
            async move {
                let mut client = RuleServiceClient::new(channel);
                client
                    .get_rule(GetRuleRequest {
                        rule_id,
                        client_key,
                    })
                    .await
                    .map(|resp| resp.into_inner())
            }
        })
        .await
        .context("failed to fetch rule")?;

        resp.rule
            .ok_or_else(|| Status::not_found(format!("no rule with {target}")).into())
    }

    /// Lists the version history for a single rule.
    pub async fn list_rule_versions(
        &self,
        context: &RequestContext<RoleServer>,
        rule_id: String,
        filter: String,
        limit: Option<u32>,
    ) -> Result<Vec<RuleVersion>> {
        let (page_size, record_limit) = common::paging(limit);

        let mut page_token = String::new();
        let mut results = Vec::new();

        loop {
            let channel_provider = Arc::clone(&self.channel_provider);
            let rule_id = rule_id.clone();
            let filter = filter.clone();
            let token = page_token.clone();

            let resp = with_retry(&self.policy, move || {
                let channel = channel_provider.get(context);
                let rule_id = rule_id.clone();
                let filter = filter.clone();
                let token = token.clone();
                async move {
                    let mut client = RuleServiceClient::new(channel);
                    client
                        .list_rule_versions(ListRuleVersionsRequest {
                            rule_id,
                            page_size,
                            page_token: token,
                            filter,
                        })
                        .await
                        .map(|resp| resp.into_inner())
                }
            })
            .await
            .context("failed to query rule versions")?;

            let ListRuleVersionsResponse {
                rule_versions,
                next_page_token,
            } = resp;
            if rule_versions.is_empty() {
                break;
            }
            results.extend(rule_versions);

            if results.len() >= record_limit || next_page_token.is_empty() {
                break;
            }
            page_token = next_page_token;
        }

        results.truncate(record_limit);

        Ok(results)
    }

    /// Archives a rule, identified by either `rule_id` or `client_key` (the
    /// caller guarantees exactly one is non-empty).
    pub async fn archive_rule(
        &self,
        context: &RequestContext<RoleServer>,
        rule_id: String,
        client_key: String,
    ) -> Result<()> {
        let channel_provider = Arc::clone(&self.channel_provider);

        with_retry(&self.policy, move || {
            let channel = channel_provider.get(context);
            let rule_id = rule_id.clone();
            let client_key = client_key.clone();
            async move {
                let mut client = RuleServiceClient::new(channel);
                client
                    .archive_rule(ArchiveRuleRequest {
                        rule_id,
                        client_key,
                    })
                    .await
                    .map(|resp| resp.into_inner())
            }
        })
        .await
        .context("failed to archive rule")?;

        Ok(())
    }

    /// Unarchives a rule, identified by either `rule_id` or `client_key` (the
    /// caller guarantees exactly one is non-empty).
    pub async fn unarchive_rule(
        &self,
        context: &RequestContext<RoleServer>,
        rule_id: String,
        client_key: String,
    ) -> Result<()> {
        let channel_provider = Arc::clone(&self.channel_provider);

        with_retry(&self.policy, move || {
            let channel = channel_provider.get(context);
            let rule_id = rule_id.clone();
            let client_key = client_key.clone();
            async move {
                let mut client = RuleServiceClient::new(channel);
                client
                    .unarchive_rule(UnarchiveRuleRequest {
                        rule_id,
                        client_key,
                    })
                    .await
                    .map(|resp| resp.into_inner())
            }
        })
        .await
        .context("failed to unarchive rule")?;

        Ok(())
    }

    /// Converts a fetched [`Rule`] into the [`UpdateRuleRequest`] shape so it can be
    /// resent through the full-replace `UpdateRule` RPC. Every meaningful field is
    /// carried over verbatim; this is the base that `prepare_update` overlays changes
    /// onto so unspecified fields survive the round-trip.
    fn rule_to_update_request(rule: Rule) -> UpdateRuleRequest {
        UpdateRuleRequest {
            rule_id: Some(rule.rule_id),
            name: rule.name,
            description: rule.description,
            // `is_enabled` is deprecated in favor of archive / live-evaluation state,
            // both carried below; leave it at its default rather than touch the
            // deprecated field.
            conditions: rule
                .conditions
                .into_iter()
                .map(Self::condition_to_update)
                .collect(),
            organization_id: rule.organization_id,
            client_key: (!rule.client_key.is_empty()).then_some(rule.client_key),
            asset_configuration: rule.asset_configuration,
            contextual_channels: rule.contextual_channels,
            is_external: rule.is_external,
            metadata: rule.metadata,
            is_archived: rule.is_archived,
            is_live_evaluation_enabled: Some(rule.is_live_evaluation_enabled),
            ..Default::default()
        }
    }

    fn condition_to_update(condition: RuleCondition) -> UpdateConditionRequest {
        UpdateConditionRequest {
            rule_condition_id: (!condition.rule_condition_id.is_empty())
                .then_some(condition.rule_condition_id),
            expression: condition.expression,
            actions: condition
                .actions
                .into_iter()
                .map(Self::action_to_update)
                .collect(),
        }
    }

    fn action_to_update(action: RuleAction) -> UpdateActionRequest {
        UpdateActionRequest {
            rule_action_id: (!action.rule_action_id.is_empty()).then_some(action.rule_action_id),
            action_type: action.action_type,
            configuration: action.configuration,
        }
    }

    /// Makes every condition call exactly `webhook_ids`. Sift fires a webhook from
    /// the condition that holds it and allows one condition per rule, so every
    /// condition is that one. Every other webhook action is dropped, including one
    /// typed `WEBHOOK` that names no webhook, which Sift saves but cannot call.
    /// Non-webhook actions are left alone.
    fn set_webhooks(conditions: &mut [UpdateConditionRequest], webhook_ids: &[String]) {
        for condition in conditions.iter_mut() {
            condition.actions.retain(|action| {
                !Self::is_webhook_action(action)
                    || Self::webhook_id(action)
                        .is_some_and(|id| webhook_ids.iter().any(|w| w == id))
            });
        }
        Self::attach_webhooks(conditions, webhook_ids);
    }

    /// Attaches each of `webhook_ids` that a condition does not already call. An
    /// action for a webhook already attached keeps its `rule_action_id`, since
    /// Sift deletes any action an update leaves out, and a repeated id is attached
    /// once because Sift rejects the rule otherwise.
    fn attach_webhooks(conditions: &mut [UpdateConditionRequest], webhook_ids: &[String]) {
        for condition in conditions {
            for id in webhook_ids {
                let attached = condition
                    .actions
                    .iter()
                    .any(|action| Self::webhook_id(action) == Some(id.as_str()));
                if !attached {
                    condition.actions.push(Self::webhook_action(id.clone()));
                }
            }
        }
    }

    /// Whether any condition carries a webhook action. The rule tools take
    /// webhooks only through `webhook_ids`, so each one is checked before saving.
    pub fn has_webhook_action(conditions: &[UpdateConditionRequest]) -> bool {
        conditions
            .iter()
            .flat_map(|condition| &condition.actions)
            .any(Self::is_webhook_action)
    }

    /// Whether an action is a webhook action by its type or its configuration.
    /// Sift checks a configuration only when one is set, so an action typed
    /// `WEBHOOK` with no configuration still saves, as a webhook action with no
    /// webhook.
    fn is_webhook_action(action: &UpdateActionRequest) -> bool {
        action.action_type == ActionKind::Webhook as i32 || Self::webhook_id(action).is_some()
    }

    /// The webhooks the conditions call, in order, each once.
    fn webhook_ids_in(conditions: &[UpdateConditionRequest]) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        for id in conditions
            .iter()
            .flat_map(|condition| &condition.actions)
            .filter_map(Self::webhook_id)
        {
            if !ids.iter().any(|existing| existing == id) {
                ids.push(id.to_string());
            }
        }
        ids
    }

    /// The webhook an action calls, or `None` for any other kind of action.
    fn webhook_id(action: &UpdateActionRequest) -> Option<&str> {
        match action.configuration.as_ref()?.configuration.as_ref()? {
            Configuration::Webhook(webhook) => Some(webhook.webhook_id.as_str()),
            _ => None,
        }
    }

    fn webhook_action(webhook_id: String) -> UpdateActionRequest {
        UpdateActionRequest {
            rule_action_id: None,
            action_type: ActionKind::Webhook as i32,
            configuration: Some(RuleActionConfiguration {
                configuration: Some(Configuration::Webhook(WebhookActionConfiguration {
                    webhook_id,
                })),
            }),
        }
    }
}
