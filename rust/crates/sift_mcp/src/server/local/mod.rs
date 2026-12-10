use std::{collections::HashSet, sync::Arc};

use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    handler::server::router::prompt::PromptRouter,
    handler::server::tool::{ToolCallContext, ToolRouter},
    model::{
        CacheScope, CallToolRequestParams, CallToolResponse, Implementation, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    },
    prompt_handler,
    service::RequestContext,
};
#[cfg(test)]
use tokio::sync::watch;

#[cfg(test)]
use crate::UpdateCheck;
use crate::{
    FeatureFlags, UpdateCheckReceiver,
    client_event::ClientEventReporter,
    feature_flags::TOOL_FEATURE_FLAGS,
    grpc::{GrpcChannel, SimpleGrpcChannelProvider},
    policy::RetryPolicy,
    server::SiftMcpCore,
    service::{
        data::DataService,
        declarative::DeclarativeService,
        ingest::IngestService,
        remote_files::{RemoteFileUploader, RestConfig},
    },
};

pub mod prompt;
pub mod run;
pub mod startup;
pub mod update;

#[cfg(test)]
mod test;

const UPDATE_CHECK_INSTRUCTIONS: &str = concat!(
    "Call `check_for_updates` once at the start of each session, before you call any other Sift tool. ",
    "If it reports `update_available`, relay its `message` and exact ",
    "`install_command` to the user. Relay its `hosted_mcp_notice` once per session regardless of status. ",
    "Do not change the user's MCP configuration unless asked. If the check is unavailable, continue with ",
    "the requested Sift task. "
);
const UPDATE_AVAILABLE_INSTRUCTIONS: &str = concat!(
    "Tell the user about this update before doing any other Sift work. ",
    "Repeat the notice in every session until the installed version is current. "
);
pub(crate) const BASE_INSTRUCTIONS: &str = concat!(
    "Use Sift tools for telemetry discovery, analysis, ",
    "and ingestion. Run `sift-cli agent doctor` for read-only integration ",
    "diagnosis, `sift-cli agent install` for first setup, and `sift-cli agent ",
    "update` to refresh every detected client together. Never enable destructive ",
    "tools without explicit user approval. Result objects follow proto3 JSON ",
    "rules: fields at their default value (false, 0, empty string/list) are ",
    "omitted, so a missing boolean key means false, not unknown."
);

/// The server `sift-cli mcp` runs on the user's machine. It serves the core tools plus the tools
/// that read and write local files.
#[derive(Clone)]
pub struct SiftMcpLocalServer {
    pub core: SiftMcpCore,
    /// The local-only tools. Core tools are in `core.tool_router`.
    pub tool_router: ToolRouter<Self>,
    pub prompt_router: PromptRouter<Self>,

    pub data_service: DataService,
    pub declarative_service: DeclarativeService,
    pub ingest_service: IngestService,

    cli_version: String,
    pub update_check: Option<UpdateCheckReceiver>,
    update_tool_registered: bool,
    client_event_reporter: ClientEventReporter,
}

#[prompt_handler(router = self.prompt_router)]
impl ServerHandler for SiftMcpLocalServer {
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let _ = self
            .client_event_reporter
            .send(request.name.as_ref(), request.arguments.as_ref())
            .await;

        if self.tool_router.has_route(request.name.as_ref()) {
            let context = ToolCallContext::new(self, request, context);
            return self.tool_router.call(context).await;
        }
        self.core.call_tool(request, context).await
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(SiftMcpCore::list_tools_result(
            self.tools(),
            &context,
            CacheScope::Public,
        ))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tool_router
            .get(name)
            .or_else(|| self.core.tool_router.get(name))
            .cloned()
    }

    fn get_info(&self) -> ServerConfig {
        let instructions = match &self.update_check {
            Some(receiver) => {
                let update_check = receiver.borrow();
                let base = if self.update_tool_registered {
                    format!("{UPDATE_CHECK_INSTRUCTIONS}{BASE_INSTRUCTIONS}")
                } else {
                    BASE_INSTRUCTIONS.to_string()
                };
                match update_check.update_message() {
                    Some(message) => {
                        format!("{message}\n\n{UPDATE_AVAILABLE_INSTRUCTIONS}{base}")
                    }
                    None => base,
                }
            }
            None => BASE_INSTRUCTIONS.to_string(),
        };

        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .build(),
        )
        .with_server_info(Implementation::new("SiftMcp", self.cli_version.clone()))
        .with_instructions(instructions)
    }
}

impl SiftMcpLocalServer {
    #[cfg(test)]
    pub fn new(
        channel: GrpcChannel,
        app_uri: String,
        allow_create: bool,
        allow_destructive: bool,
    ) -> Self {
        let version = env!("CARGO_PKG_VERSION").to_string();
        let update_check = watch::channel(UpdateCheck::Current {
            current_version: version.clone(),
            latest_version: version.clone(),
        })
        .1;
        Self::new_with_client_events(
            channel,
            app_uri,
            allow_create,
            allow_destructive,
            version,
            Some(update_check),
            ClientEventReporter::default(),
            FeatureFlags::default(),
            None,
            Vec::new(),
        )
        .expect("test server configuration is valid")
    }

    /// Test-only: route artifact file uploads at a mock REST endpoint.
    #[cfg(test)]
    pub fn with_artifact_uploader(mut self, uploader: RemoteFileUploader) -> Self {
        self.core.artifact_service = self.core.artifact_service.with_uploader(uploader);
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_with_client_events(
        channel: GrpcChannel,
        app_uri: String,
        allow_create: bool,
        allow_destructive: bool,
        cli_version: String,
        update_check: Option<UpdateCheckReceiver>,
        client_event_reporter: ClientEventReporter,
        feature_flags: FeatureFlags,
        rest_config: Option<RestConfig>,
        ignored_tools: Vec<String>,
    ) -> anyhow::Result<Self> {
        let channel_provider = SimpleGrpcChannelProvider::shared(channel);
        let mut core = SiftMcpCore::new(
            Arc::clone(&channel_provider),
            app_uri,
            allow_create,
            allow_destructive,
        );

        // Add more routers here as new local tool groups are introduced.
        let mut tool_router = Self::data_router();
        tool_router.merge(Self::explore_router());
        tool_router.merge(Self::artifacts_router());
        tool_router.merge(Self::update_router());

        let registered_tools: HashSet<String> = tool_router
            .list_all()
            .into_iter()
            .chain(core.tool_router.list_all())
            .map(|tool| tool.name.to_string())
            .collect();
        let unknown_tools: Vec<_> = ignored_tools
            .iter()
            .filter(|tool_name| !registered_tools.contains(tool_name.as_str()))
            .collect();
        if !unknown_tools.is_empty() {
            anyhow::bail!(
                "unknown tools to ignore: {}",
                unknown_tools
                    .iter()
                    .map(|tool_name| tool_name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        if update_check.is_none() {
            tool_router.remove_route("check_for_updates");
        }
        // A tool is in one router or the other, so remove it from both.
        for &(tool_name, flag) in TOOL_FEATURE_FLAGS {
            if !feature_flags.enabled(flag) {
                tool_router.remove_route(tool_name);
                core.tool_router.remove_route(tool_name);
            }
        }
        for tool_name in ignored_tools {
            tool_router.remove_route(&tool_name);
            core.tool_router.remove_route(&tool_name);
        }
        let update_tool_registered = tool_router.has_route("check_for_updates");

        let prompt_router = Self::prompt_router();

        let declarative_service = DeclarativeService::new(rest_config.clone(), &cli_version);
        if let Some(rest_config) = rest_config {
            core.artifact_service = core
                .artifact_service
                .with_uploader(RemoteFileUploader::new(rest_config, &cli_version));
        }
        let data_service = DataService::new(Arc::clone(&channel_provider), RetryPolicy::default());
        let ingest_service = IngestService::new(channel_provider);

        Ok(Self {
            core,
            tool_router,
            prompt_router,
            data_service,
            declarative_service,
            ingest_service,
            cli_version,
            update_check,
            update_tool_registered,
            client_event_reporter,
        })
    }

    /// Require an approval mask on every create, as an approval host does.
    pub fn with_require_selection(mut self, require_selection: bool) -> Self {
        self.core = self.core.with_require_selection(require_selection);
        self
    }

    /// Every registered tool: the local tools, then the core tools.
    pub(crate) fn tools(&self) -> Vec<Tool> {
        let mut tools = self.tool_router.list_all();
        tools.extend(self.core.tool_router.list_all());
        tools
    }
}
