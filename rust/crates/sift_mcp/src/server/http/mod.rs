use std::{sync::Arc, time::Instant};

use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    handler::server::tool::{ToolCallContext, ToolRouter},
    model::{
        CacheScope, CallToolRequestParams, CallToolResponse, Implementation, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    },
    service::RequestContext,
    transport::{
        StreamableHttpServerConfig, StreamableHttpService,
        streamable_http_server::session::local::LocalSessionManager,
    },
};

use tracing::Instrument;

use crate::{
    FeatureFlagProvider, FeatureFlags, feature_flags::is_flagged, grpc::GrpcChannelProvider,
    policy::RetryPolicy, server::SiftMcpCore, service::exports::ExportService,
};

#[cfg(test)]
mod test;

const INSTRUCTIONS: &str = concat!(
    "Use Sift tools for telemetry discovery and analysis. Result objects follow proto3 JSON ",
    "rules: fields at their default value (false, 0, empty string/list) are ",
    "omitted, so a missing boolean key means false, not unknown."
);

#[derive(Clone)]
pub struct SiftMcpHttpServer {
    pub(crate) core: SiftMcpCore,
    /// The HTTP-only tools. Core tools are in `core.tool_router`.
    pub(crate) tool_router: ToolRouter<Self>,
    feature_flags: Arc<dyn FeatureFlagProvider>,
    pub(crate) export_service: ExportService,
    pub(crate) hosted_charts: Option<crate::service::declarative::hosted::HostedCharts>,
}

impl ServerHandler for SiftMcpHttpServer {
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let is_http_tool = self.tool_router.has_route(request.name.as_ref());
        let router = if is_http_tool { "http" } else { "core" };

        // The streamable HTTP transport stores the request's HTTP parts in the context. Log the
        // request ID to link this tool call to the HTTP request log.
        let request_id = context
            .extensions
            .get::<http::request::Parts>()
            .and_then(|parts| parts.headers.get("x-request-id"))
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);

        let span = tracing::info_span!(
            "call_tool",
            tool = %request.name,
            router,
            request_id = request_id.as_deref(),
        );

        async move {
            let started = Instant::now();

            let result = self.dispatch(is_http_tool, request, context).await;

            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            match &result {
                Ok(CallToolResponse::Complete(result)) if result.is_error == Some(true) => {
                    tracing::warn!(latency_ms, "tool call returned an error result")
                }
                Ok(_) => tracing::info!(latency_ms, "tool call finished"),
                Err(err) => tracing::warn!(latency_ms, error = %err.message, "tool call failed"),
            }

            result
        }
        .instrument(span)
        .await
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        // Fail closed: a caller whose flags cannot be resolved gets no flagged tool.
        let flags = self
            .feature_flags
            .get(&context)
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(error = %format_args!("{error:#}"), "failed to resolve feature flags");
                FeatureFlags::default()
            });

        let tools = self
            .tools()
            .into_iter()
            .filter(|tool| flags.tool_enabled(tool.name.as_ref()))
            .collect();

        Ok(SiftMcpCore::list_tools_result(
            tools,
            &context,
            CacheScope::Private,
        ))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tool_router
            .get(name)
            .or_else(|| self.core.tool_router.get(name))
            .cloned()
    }

    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("SiftMcp", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

impl SiftMcpHttpServer {
    /// Builds a server whose services draw a gRPC channel from `channel_provider` on every RPC
    /// attempt. Create and destructive tools are always enabled. A tool behind a feature flag is
    /// listed and callable only when `feature_flags` enables the flag for the caller.
    /// Supplying `rest_uri` also registers the file-free chart tools. Only configuration and
    /// transport are shared; caller credentials are resolved independently for each call.
    pub fn new(
        channel_provider: impl GrpcChannelProvider,
        app_uri: String,
        rest_uri: Option<String>,
        feature_flags: impl FeatureFlagProvider,
    ) -> Self {
        let channel_provider: Arc<dyn GrpcChannelProvider> = Arc::new(channel_provider);
        let mut tool_router = Self::http_router();
        tool_router.merge(Self::http_artifacts_router());
        let hosted_charts = rest_uri.map(crate::service::declarative::hosted::HostedCharts::new);
        if hosted_charts.is_some() {
            tool_router.merge(Self::http_explore_router());
        }
        Self {
            export_service: ExportService::new(
                Arc::clone(&channel_provider),
                RetryPolicy::default(),
            ),
            core: SiftMcpCore::new(channel_provider, app_uri, true, true),
            tool_router,
            feature_flags: Arc::new(feature_flags),
            hosted_charts,
        }
    }

    async fn dispatch(
        &self,
        is_http_tool: bool,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if is_flagged(request.name.as_ref()) {
            let flags = self.feature_flags.get(&context).await.map_err(|error| {
                tracing::warn!(error = %format_args!("{error:#}"), "failed to resolve feature flags");
                ErrorData::internal_error("failed to resolve feature flags", None)
            })?;

            // The same error as an unregistered tool.
            if !flags.tool_enabled(request.name.as_ref()) {
                return Err(ErrorData::invalid_params("tool not found", None));
            }
        }

        if is_http_tool {
            let context = ToolCallContext::new(self, request, context);
            return self.tool_router.call(context).await;
        }
        self.core.call_tool(request, context).await
    }

    /// Wraps the server in the streamable HTTP transport, as a `tower` service to mount on an HTTP
    /// router. Each session gets a clone of this server.
    ///
    /// When either `session_manager` or `http_server_conf` are `None` they will fallback to the
    /// types' default implementation. See [LocalSessionManager] and [StreamableHttpServerConfig].
    pub fn into_service(
        self,
        session_manager: Option<LocalSessionManager>,
        http_server_conf: Option<StreamableHttpServerConfig>,
    ) -> StreamableHttpService<SiftMcpHttpServer, LocalSessionManager> {
        let session_manager = session_manager.unwrap_or_default();
        let http_server_conf = http_server_conf.unwrap_or_default();

        StreamableHttpService::new(
            move || Ok(Self::clone(&self)),
            session_manager.into(),
            http_server_conf,
        )
    }

    /// Every registered tool: the HTTP-only tools, then the core tools.
    pub(crate) fn tools(&self) -> Vec<Tool> {
        let mut tools = self.tool_router.list_all();
        tools.extend(self.core.tool_router.list_all());
        tools
    }
}
