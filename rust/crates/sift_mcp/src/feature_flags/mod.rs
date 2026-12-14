use std::{collections::HashMap, future::Future, pin::Pin, time::Duration};

use anyhow::{Context, Result};
use reqwest::header::USER_AGENT;
use rmcp::{RoleServer, service::RequestContext};
use serde::Deserialize;

use crate::ClientName;

#[cfg(test)]
mod test;

const FEATURE_FLAGS_PATH: &str = "/api/v1/feature-flags/variants";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) static TOOL_FEATURE_FLAGS: &[(&str, &str)] = &[
    ("list_test_reports", "test-reports"),
    ("list_test_steps", "test-reports"),
    ("list_test_measurements", "test-reports"),
    ("count_test_steps", "test-reports"),
    ("count_test_measurements", "test-reports"),
    ("create_test_report", "test-reports"),
    ("append_test_measurements", "test-reports"),
    ("list_artifacts", "chat-agents-service"),
    ("list_artifact_versions", "chat-agents-service"),
    ("download_artifact", "chat-agents-service"),
    ("create_artifact", "chat-agents-service"),
    ("update_artifact", "chat-agents-service"),
    ("archive_artifact", "chat-agents-service"),
    ("unarchive_artifact", "chat-agents-service"),
];

#[derive(Clone, Debug, Default, Deserialize)]
pub struct FeatureFlags {
    #[serde(default)]
    variants: HashMap<String, FeatureFlagVariant>,
}

#[derive(Clone, Debug, Deserialize)]
struct FeatureFlagVariant {
    #[serde(default)]
    value: String,
}

impl FeatureFlags {
    pub fn enabled(&self, flag: &str) -> bool {
        self.variants
            .get(flag)
            .is_some_and(|variant| !variant.value.is_empty() && variant.value != "off")
    }

    /// True unless `tool` is behind a feature flag that is not enabled.
    pub(crate) fn tool_enabled(&self, tool: &str) -> bool {
        TOOL_FEATURE_FLAGS
            .iter()
            .filter(|&&(name, _)| name == tool)
            .all(|&(_, flag)| self.enabled(flag))
    }

    pub async fn fetch(
        rest_uri: &str,
        api_key: &str,
        client_name: ClientName,
        cli_version: &str,
    ) -> Result<Self> {
        FeatureFlagClient::new(rest_uri, client_name, cli_version)
            .fetch(api_key)
            .await
    }
}

pub(crate) fn is_flagged(tool: &str) -> bool {
    TOOL_FEATURE_FLAGS.iter().any(|&(name, _)| name == tool)
}

/// Fetches feature flags over REST. Reuse one client for repeated fetches.
#[derive(Clone)]
pub struct FeatureFlagClient {
    http: reqwest::Client,
    endpoint: String,
    user_agent: String,
}

impl FeatureFlagClient {
    pub fn new(rest_uri: &str, client_name: ClientName, version: &str) -> Self {
        Self {
            http: reqwest::Client::new(),
            endpoint: format!("{}{FEATURE_FLAGS_PATH}", rest_uri.trim_end_matches('/')),
            user_agent: format!("{}/{version}", client_name.as_str()),
        }
    }

    /// Fetches the flags of the caller that `api_key` identifies.
    pub async fn fetch(&self, api_key: &str) -> Result<FeatureFlags> {
        self.http
            .get(&self.endpoint)
            .timeout(REQUEST_TIMEOUT)
            .bearer_auth(api_key)
            .header(USER_AGENT, &self.user_agent)
            .send()
            .await
            .context("feature flag request failed")?
            .error_for_status()
            .context("feature flag request returned an error status")?
            .json()
            .await
            .context("failed to parse feature flag response")
    }
}

pub type FeatureFlagFuture<'a> = Pin<Box<dyn Future<Output = Result<FeatureFlags>> + Send + 'a>>;

/// Supplies the feature flags of the caller a request belongs to.
pub trait FeatureFlagProvider: Send + Sync + 'static {
    fn get<'a>(&'a self, context: &'a RequestContext<RoleServer>) -> FeatureFlagFuture<'a>;
}

/// The same flags for every caller.
impl FeatureFlagProvider for FeatureFlags {
    fn get<'a>(&'a self, _context: &'a RequestContext<RoleServer>) -> FeatureFlagFuture<'a> {
        Box::pin(std::future::ready(Ok(self.clone())))
    }
}
