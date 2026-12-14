use rmcp::{ServerHandler, model::CallToolRequestParams};

use crate::{
    FeatureFlagFuture, FeatureFlagProvider, FeatureFlags, SimpleGrpcChannelProvider,
    feature_flags::TOOL_FEATURE_FLAGS,
    test_util::{grpc::memory_grpc_channel, request_context},
};

use super::SiftMcpHttpServer;

struct FailingFlags;

impl FeatureFlagProvider for FailingFlags {
    fn get<'a>(
        &'a self,
        _context: &'a rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> FeatureFlagFuture<'a> {
        Box::pin(std::future::ready(Err(anyhow::anyhow!("unavailable"))))
    }
}

fn all_feature_flags() -> FeatureFlags {
    let variants = TOOL_FEATURE_FLAGS
        .iter()
        .map(|&(_, flag)| (flag.to_string(), serde_json::json!({ "value": "on" })))
        .collect::<serde_json::Map<_, _>>();
    serde_json::from_value(serde_json::json!({ "variants": variants })).unwrap()
}

async fn server(feature_flags: impl FeatureFlagProvider) -> SiftMcpHttpServer {
    let (client, _server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;
    SiftMcpHttpServer::new(
        SimpleGrpcChannelProvider::new(channel),
        "https://app.test.local".to_string(),
        None,
        feature_flags,
    )
}

async fn listed(server: &SiftMcpHttpServer) -> Vec<String> {
    server
        .list_tools(None, request_context())
        .await
        .unwrap()
        .tools
        .into_iter()
        .map(|tool| tool.name.to_string())
        .collect()
}

fn flagged_tools_on(server: &SiftMcpHttpServer) -> Vec<&'static str> {
    TOOL_FEATURE_FLAGS
        .iter()
        .map(|&(name, _)| name)
        .filter(|name| server.get_tool(name).is_some())
        .collect()
}

#[tokio::test]
async fn list_tools_follows_the_callers_flags() {
    let disabled = server(FeatureFlags::default()).await;
    let flagged = flagged_tools_on(&disabled);
    assert!(!flagged.is_empty());

    let tools = listed(&disabled).await;
    assert!(tools.contains(&"list_assets".to_string()));
    assert!(
        flagged
            .iter()
            .all(|name| !tools.contains(&name.to_string()))
    );

    let tools = listed(&server(all_feature_flags()).await).await;
    assert!(flagged.iter().all(|name| tools.contains(&name.to_string())));
}

#[tokio::test]
async fn list_tools_hides_flagged_tools_when_flags_fail() {
    let server = server(FailingFlags).await;
    let tools = listed(&server).await;

    assert!(tools.contains(&"list_assets".to_string()));
    assert!(
        flagged_tools_on(&server)
            .iter()
            .all(|name| !tools.contains(&name.to_string()))
    );
}

#[tokio::test]
async fn call_tool_rejects_a_tool_the_caller_has_no_flag_for() {
    let disabled = server(FeatureFlags::default()).await;
    let tool = flagged_tools_on(&disabled)[0];

    let error = disabled
        .call_tool(CallToolRequestParams::new(tool), request_context())
        .await
        .unwrap_err();
    assert_eq!(error.message, "tool not found");

    let error = server(FailingFlags)
        .await
        .call_tool(CallToolRequestParams::new(tool), request_context())
        .await
        .unwrap_err();
    assert_eq!(error.message, "failed to resolve feature flags");
}
