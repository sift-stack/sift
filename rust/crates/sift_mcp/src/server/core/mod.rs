use std::sync::Arc;

use rmcp::{
    ErrorData, RoleServer,
    handler::server::tool::{ToolCallContext, ToolRouter},
    model::{
        CacheScope, CallToolRequestParams, CallToolResponse, ListToolsResult, ProtocolVersion, Tool,
    },
    service::RequestContext,
};

use crate::{
    grpc::GrpcChannelProvider,
    policy::RetryPolicy,
    service::{
        annotations::AnnotationService, artifacts::ArtifactService, assets::AssetService,
        calculated_channels::CalculatedChannelService, channels::ChannelService, docs::DocsService,
        ping::PingService, remote_files::RemoteFileService,
        report_templates::ReportTemplateService, reports::ReportService,
        rule_evaluation::RuleEvaluationService, rules::RuleService, runs::RunService,
        test_reports::TestReportService, url::UrlService,
        user_defined_functions::UserDefinedFunctionService, users::UserService,
        webhooks::WebhookService,
    },
    tool::common::bulk_create::Selection,
};

/// The services and tools that work the same way for every transport. A server variant embeds one
/// core, adds the services and tools only it supports, and routes a tool call to the core when
/// the tool is not its own.
///
/// Nothing here may touch the local filesystem or depend on a credential other than the gRPC
/// channel provider, because [`crate::server::SiftMcpHttpServer`] serves the core to remote callers.
#[derive(Clone)]
pub struct SiftMcpCore {
    pub tool_router: ToolRouter<Self>,

    pub annotation_service: AnnotationService,
    pub artifact_service: ArtifactService,
    pub asset_service: AssetService,
    pub calculated_channel_service: CalculatedChannelService,
    pub channel_service: ChannelService,
    pub docs_service: DocsService,
    pub ping_service: PingService,
    pub remote_file_service: RemoteFileService,
    pub report_service: ReportService,
    pub report_template_service: ReportTemplateService,
    pub rule_service: RuleService,
    pub rule_evaluation_service: RuleEvaluationService,
    pub run_service: RunService,
    pub test_report_service: TestReportService,
    pub url_service: UrlService,
    pub user_defined_function_service: UserDefinedFunctionService,
    pub user_service: UserService,
    pub webhook_service: WebhookService,

    pub allow_create: bool,
    /// Reject creates without an approval mask. Set when a Sift chat pod hosts this server.
    require_selection: bool,
    pub allow_destructive: bool,
}

impl SiftMcpCore {
    pub fn new(
        channel_provider: Arc<dyn GrpcChannelProvider>,
        app_uri: String,
        allow_create: bool,
        allow_destructive: bool,
    ) -> Self {
        // Add more routers here as new core tool groups are introduced.
        let mut tool_router = Self::assets_router();
        tool_router.merge(Self::runs_router());
        tool_router.merge(Self::channels_router());
        tool_router.merge(Self::calculated_channels_router());
        tool_router.merge(Self::reports_router());
        tool_router.merge(Self::report_templates_router());
        tool_router.merge(Self::explore_router());
        tool_router.merge(Self::ping_router());
        tool_router.merge(Self::rules_router());
        tool_router.merge(Self::rule_evaluation_router());
        tool_router.merge(Self::annotations_router());
        tool_router.merge(Self::artifacts_router());
        tool_router.merge(Self::file_attachments_router());
        tool_router.merge(Self::test_reports_router());
        tool_router.merge(Self::docs_router());
        tool_router.merge(Self::user_defined_functions_router());
        tool_router.merge(Self::users_router());
        tool_router.merge(Self::webhooks_router());

        let policy = RetryPolicy::default();

        Self {
            tool_router,
            annotation_service: AnnotationService::new(
                Arc::clone(&channel_provider),
                policy.clone(),
            ),
            artifact_service: ArtifactService::new(Arc::clone(&channel_provider), policy.clone()),
            asset_service: AssetService::new(Arc::clone(&channel_provider), policy.clone()),
            calculated_channel_service: CalculatedChannelService::new(
                Arc::clone(&channel_provider),
                policy.clone(),
            ),
            channel_service: ChannelService::new(Arc::clone(&channel_provider), policy.clone()),
            docs_service: DocsService::new(Arc::clone(&channel_provider), policy.clone()),
            ping_service: PingService::new(Arc::clone(&channel_provider), policy.clone()),
            remote_file_service: RemoteFileService::new(
                Arc::clone(&channel_provider),
                policy.clone(),
            ),
            report_service: ReportService::new(Arc::clone(&channel_provider), policy.clone()),
            report_template_service: ReportTemplateService::new(
                Arc::clone(&channel_provider),
                policy.clone(),
            ),
            rule_service: RuleService::new(Arc::clone(&channel_provider), policy.clone()),
            rule_evaluation_service: RuleEvaluationService::new(
                Arc::clone(&channel_provider),
                policy.clone(),
            ),
            run_service: RunService::new(Arc::clone(&channel_provider), policy.clone()),
            test_report_service: TestReportService::new(
                Arc::clone(&channel_provider),
                policy.clone(),
            ),
            url_service: UrlService::new(app_uri),
            user_defined_function_service: UserDefinedFunctionService::new(
                Arc::clone(&channel_provider),
                policy.clone(),
            ),
            user_service: UserService::new(Arc::clone(&channel_provider), policy.clone()),
            webhook_service: WebhookService::new(channel_provider, policy),
            allow_create,
            require_selection: false,
            allow_destructive,
        }
    }

    /// Require an approval mask on every create, as an approval host does.
    pub fn with_require_selection(mut self, require_selection: bool) -> Self {
        self.require_selection = require_selection;
        self
    }

    pub(crate) fn selection(&self, indices: Option<Vec<usize>>) -> Selection {
        Selection {
            indices,
            required: self.require_selection,
        }
    }

    pub(crate) fn require_create(&self) -> Result<(), ErrorData> {
        if self.allow_create || self.allow_destructive {
            return Ok(());
        }
        Err(ErrorData::invalid_request(
            "This is a create tool. The MCP server was launched without \
             `--allow-create`, so tools that create new resources are disabled. \
             Ask the user for explicit approval to enable them. If they approve, \
             run `sift-cli agent update --allow-create` to update every detected \
             client together, then ask the user to reload or restart their MCP \
             client. Do not retry until they confirm the client has restarted.",
            Some(serde_json::json!({
                "status": "stopped",
                "reason": "CreateToolsDisabled",
                "requires_user_approval": true,
                "remediation_command": "sift-cli agent update --allow-create",
                "restart_required": true,
            })),
        ))
    }

    pub(crate) fn require_destructive(&self) -> Result<(), ErrorData> {
        if self.allow_destructive {
            return Ok(());
        }
        Err(ErrorData::invalid_request(
            "This is a destructive tool. The MCP server was launched without \
             `--allow-destructive`, so tools that modify or archive resources \
             are disabled. Ask the user for explicit approval to enable them. \
             If they approve, run `sift-cli agent update --allow-destructive` \
             to update every detected client together, then ask the user to \
             reload or restart their MCP client. Do not retry until they \
             confirm the client has restarted.",
            Some(serde_json::json!({
                "status": "stopped",
                "reason": "DestructiveToolsDisabled",
                "requires_user_approval": true,
                "remediation_command": "sift-cli agent update --allow-destructive",
                "restart_required": true,
            })),
        ))
    }

    /// Calls a core tool. The embedding server calls this for any tool that is not its own.
    pub(crate) async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let context = ToolCallContext::new(self, request, context);
        self.tool_router.call(context).await
    }

    /// Builds the `tools/list` result every server variant returns: `tools` sorted by annotation
    /// title, with cache hints for a client that understands them.
    pub(crate) fn list_tools_result(
        mut tools: Vec<Tool>,
        context: &RequestContext<RoleServer>,
        cache_scope: CacheScope,
    ) -> ListToolsResult {
        tools.sort_by(|a, b| Self::sort_key(a).cmp(Self::sort_key(b)));
        let mut result = ListToolsResult::with_all_items(tools);
        if context
            .protocol_version()
            .is_some_and(|version| version >= ProtocolVersion::V_2026_07_28)
        {
            result = result.with_ttl_ms(0).with_cache_scope(cache_scope);
        }
        result
    }

    fn sort_key(tool: &Tool) -> &str {
        tool.annotations
            .as_ref()
            .and_then(|annotations| annotations.title.as_deref())
            .unwrap_or(tool.name.as_ref())
    }
}
