use anyhow::Result;
use rmcp::{RoleServer, service::RequestContext};
use tonic::Status;

use super::DeclarativeService;
use crate::{ClientName, service::remote_files::RestConfig};

/// Retains configuration and an HTTP connection pool, never a caller key or a spec/result cache.
#[derive(Clone)]
pub(crate) struct HostedCharts {
    rest_uri: String,
    http: reqwest::Client,
}

impl HostedCharts {
    pub(crate) fn new(rest_uri: String) -> Self {
        Self {
            rest_uri,
            http: reqwest::Client::new(),
        }
    }

    /// A new request-local service prevents the local service's fixed-key caches crossing callers.
    pub(crate) fn for_caller(
        &self,
        context: &RequestContext<RoleServer>,
    ) -> Result<DeclarativeService> {
        let value = context
            .extensions
            .get::<http::request::Parts>()
            .and_then(|parts| parts.headers.get(http::header::AUTHORIZATION))
            .and_then(|header| header.to_str().ok())
            .ok_or_else(|| Status::unauthenticated("current caller authorization is required"))?;
        let mut pieces = value.split_ascii_whitespace();
        let scheme = pieces.next().unwrap_or_default();
        let token = pieces.next().unwrap_or_default();
        if !scheme.eq_ignore_ascii_case("bearer") || token.is_empty() || pieces.next().is_some() {
            return Err(
                Status::unauthenticated("a current caller Bearer token is required").into(),
            );
        }
        Ok(DeclarativeService::with_client(
            RestConfig {
                rest_uri: self.rest_uri.clone(),
                api_key: token.to_owned(),
                client_name: ClientName::SiftHostedMcp,
            },
            env!("CARGO_PKG_VERSION"),
            self.http.clone(),
        ))
    }
}
