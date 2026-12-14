use rmcp::{
    ErrorData, RoleServer,
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool, tool_router,
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    error::{self, from_anyhow},
    server::SiftMcpHttpServer,
    service::declarative::{ChartSurface, DeclarativeService, HttpError, SpecIssue},
};

#[cfg(test)]
mod test;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SchemaParams {
    /// Optional RFC6901 JSON Pointer, e.g. /properties or /$defs/Chart. Omit for the full schema (~95KB).
    pointer: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChartParams {
    /// Complete YAML or JSON chart specification, passed verbatim to the backend.
    spec: String,
    /// explore (default when omitted or blank), agents, canvas, or edge. Canvas/Edge return the spec without creating a share link.
    surface: Option<String>,
    /// Deliver only after the user accepts the returned validation warnings. Defaults to false.
    #[serde(default)]
    accept_warnings: bool,
}

impl SiftMcpHttpServer {
    fn charts_for(
        &self,
        context: &RequestContext<RoleServer>,
    ) -> Result<DeclarativeService, ErrorData> {
        self.hosted_charts
            .as_ref()
            .ok_or_else(|| {
                ErrorData::internal_error(
                    "declarative charts require a backend REST endpoint",
                    None,
                )
            })?
            .for_caller(context)
            .map_err(from_anyhow)
    }
}

fn validation_failure(error: anyhow::Error) -> error::McpResult {
    if let Some(http) = error.downcast_ref::<HttpError>()
        && http.is_invalid_argument()
    {
        return Ok(CallToolResult::structured(json!({
            "valid": false, "reason": "invalid_spec",
            "issues": [{"path": "", "message": http.message}],
            "next_step": "Fix the reported specification issue before submitting again.",
        })));
    }
    request_failure(error)
}

fn request_failure(error: anyhow::Error) -> error::McpResult {
    tracing::warn!(error = ?error, "hosted declarative chart request failed");
    if error.downcast_ref::<reqwest::Error>().is_some() {
        return stopped_request(
            "The Sift chart request failed. Stop; do not retry this tool in this prompt. Check backend connectivity and deployment health before another request.".into(),
            json!("BackendError"),
        );
    }
    if let Some(http) = error.downcast_ref::<HttpError>() {
        let guidance = if matches!(http.status.as_u16(), 401 | 403 | 404) {
            Some(format!(
                "Sift answered HTTP {}: {}. Stop; check caller access and deployment support before making another request.",
                http.status, http.message
            ))
        } else if http.status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            Some("The Sift chart backend is rate-limiting requests. Stop; do not retry this tool in this prompt. Wait for the limit to clear before another request.".into())
        } else if http.status.is_server_error() {
            Some("The Sift chart backend returned a server error. Stop; do not retry this tool in this prompt. Check backend health before another request.".into())
        } else {
            None
        };
        if let Some(guidance) = guidance {
            return stopped_request(guidance, json!(http.status.as_u16()));
        }
    }
    Err(from_anyhow(error))
}

fn stopped_request(guidance: String, reason: serde_json::Value) -> error::McpResult {
    Err(ErrorData::internal_error(
        guidance.clone(),
        Some(json!({"status": "stopped", "reason": reason, "guidance": guidance})),
    ))
}

#[tool_router(router = http_explore_router, vis = "pub(crate)")]
impl SiftMcpHttpServer {
    #[tool(
        name = "get_chart_schema",
        description = "Read the deployment's declarative chart JSON Schema as structured JSON, never a pod-local file path. Optional pointer is an RFC6901 JSON Pointer; use /properties first, then /$defs/<definition> to limit context. Omit pointer for the full schema (about 95KB). Requires current caller credentials and backend schema support. Read this schema before creating a declarative chart.",
        annotations(
            title = "explore/get_chart_schema",
            read_only_hint = true,
            idempotent_hint = true
        )
    )]
    pub async fn get_chart_schema(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<SchemaParams>,
    ) -> error::McpResult {
        let pointer = params.0.pointer.unwrap_or_default();
        if !pointer.is_empty() && !pointer.starts_with('/') {
            return Err(ErrorData::invalid_params(
                "pointer must be empty or begin with /; drop the leading # from schema references (RFC6901 JSON Pointer)",
                None,
            ));
        }
        let service = self.charts_for(&context)?;
        let schema = match service.chart_schema_json().await {
            Ok(schema) => schema,
            Err(error) => return request_failure(error),
        };
        let fragment = schema.pointer(&pointer).ok_or_else(|| {
            ErrorData::invalid_params(
                "pointer does not identify a value in the chart schema",
                None,
            )
        })?;
        Ok(CallToolResult::structured(json!({
            "schema_version": 0, "pointer": pointer, "schema": fragment,
            "next_step": "Use the schema to author the spec, then call create_declarative_chart. Resolve real IDs with list_runs/list_channels.",
        })))
    }

    #[tool(
        name = "create_declarative_chart",
        description = "Validate a complete YAML/JSON declarative chart spec with the current caller's backend authorization. surface defaults to explore when omitted or blank; explore/agents create a content-addressed share link using the existing backend API. This saves a chart view, not telemetry, a reusable named exploration or a Canvas document. Approval policy treats this saved-view workflow as read-only, matching the CLI, although share links persist backend state. Canvas/Edge only validate and return the spec for the client to load. No output/file_path argument and no MCP filesystem. Validation warnings prevent delivery unless the user explicitly accepted them with accept_warnings:true. Present returned exploreUrl as a descriptive link. Authentication/permission/unsupported-endpoint errors stop the call; no automatic request retries or cross-caller result cache.",
        annotations(
            title = "explore/create_declarative_chart",
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    pub async fn create_declarative_chart(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<ChartParams>,
    ) -> error::McpResult {
        let params = params.0;
        let name = params
            .surface
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("explore")
            .to_ascii_lowercase();
        let surface = ChartSurface::ALL
            .into_iter()
            .find(|surface| surface.as_str() == name)
            .ok_or_else(|| {
                ErrorData::invalid_params("surface must be explore, agents, canvas or edge", None)
            })?;
        if surface.shares_link() {
            self.core.url_service.build_share_url("")?;
        }
        let service = self.charts_for(&context)?;
        let check = match service.check_spec(&params.spec, surface).await {
            Ok(check) => check,
            Err(error) => return validation_failure(error),
        };
        if !check.valid {
            let issues = if check.errors.is_empty() {
                vec![SpecIssue::root(
                    "Sift rejected the specification without further details.",
                )]
            } else {
                check.errors
            };
            return Ok(CallToolResult::structured(json!({
                "valid": false, "reason": "invalid_spec", "issues": issues,
                "next_step": "Fix the reported issues and resend the complete specification.",
            })));
        }
        let mut body = json!({"valid":true, "surface":surface.as_str(), "surfaceGapsChecked":check.surface_gaps_checked});
        if !check.surface_gaps_checked {
            body["warning"] = json!(
                "This deployment did not confirm rendering support for the requested surface; only schema validity is established."
            );
        }
        let accepted_warnings = params.accept_warnings && !check.warnings.is_empty();
        if !check.warnings.is_empty() {
            body["warnings"] = json!(check.warnings);
            if !params.accept_warnings {
                body["delivered"] = json!(false);
                body["reason"] = json!("warnings");
                body["next_step"] = json!(
                    "Nothing was delivered. Explain the warnings and ask the user; resend with accept_warnings:true only after they accept."
                );
                return Ok(CallToolResult::structured(body));
            }
        }
        let next_step = if surface.shares_link() {
            let short_link = match service.create_share_link(&params.spec).await {
                Ok(link) => link,
                Err(error) => return request_failure(error),
            };
            body["exploreUrl"] = json!(self.core.url_service.build_share_url(&short_link)?);
            body["shortLink"] = json!(short_link);
            "Present exploreUrl as a descriptive Markdown link. This is a saved chart view, not a named reusable exploration."
        } else {
            body["spec"] = json!(params.spec);
            "The spec is validated. The client can load/paste it in the requested surface; no document or server file was created."
        };
        body["next_step"] = if accepted_warnings {
            json!(format!(
                "{next_step} Disclose the accepted validation warnings to the user."
            ))
        } else {
            json!(next_step)
        };
        body["delivered"] = json!(true);
        Ok(CallToolResult::structured(body))
    }
}
