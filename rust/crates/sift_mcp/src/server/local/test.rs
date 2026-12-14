use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use crate::test_util::{
    grpc::memory_grpc_channel,
    mock::{
        artifacts::v1::MockArtifactServiceImpl, assets::v1::MockAssetServiceImpl,
        test_reports::v1::MockTestReportServiceImpl,
    },
};
use rmcp::{ServerHandler, ServiceExt, model::ProtocolVersion};
use serde_json::Value;
use sift_rs::artifacts::v1::{
    UpdateArtifactResponse, artifact_service_server::ArtifactServiceServer,
};
use sift_rs::assets::v1::{ListAssetsResponse, asset_service_server::AssetServiceServer};
use sift_rs::test_reports::v1::{
    ListTestReportsResponse, test_report_service_server::TestReportServiceServer,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream},
    sync::watch,
    task::JoinHandle,
};
use tonic::{Response, transport::Server};

use crate::{
    ClientEventConfig, FeatureFlags, UpdateCheck,
    client_event::{ClientEventReporter, event_for_tool, start_event_server},
    feature_flags::TOOL_FEATURE_FLAGS,
};

use super::SiftMcpLocalServer;

const CLI_VERSION: &str = "7.8.9";
const INSTALL_COMMAND: &str =
    "curl --proto '=https' --tlsv1.2 -LsSf https://example.test/sift_cli-installer.sh | sh";
const EXPECTED_BASE_INSTRUCTIONS: &str = concat!(
    "Call `check_for_updates` once at the start of each session, before you call any other Sift tool. ",
    "If it reports `update_available`, relay its `message` and exact ",
    "`install_command` to the user. Relay its `hosted_mcp_notice` once per session regardless of status. ",
    "Do not change the user's MCP configuration unless asked. If the check is unavailable, continue with ",
    "the requested Sift task. Use Sift tools for telemetry discovery, analysis, ",
    "and ingestion. Run `sift-cli agent doctor` for read-only integration ",
    "diagnosis, `sift-cli agent install` for first setup, and `sift-cli agent ",
    "update` to refresh every detected client together. Never enable destructive ",
    "tools without explicit user approval. Result objects follow proto3 JSON ",
    "rules: fields at their default value (false, 0, empty string/list) are ",
    "omitted, so a missing boolean key means false, not unknown."
);

fn all_feature_flags() -> FeatureFlags {
    let variants = TOOL_FEATURE_FLAGS
        .iter()
        .map(|&(_, flag)| (flag.to_string(), serde_json::json!({ "value": "on" })))
        .collect::<serde_json::Map<_, _>>();
    serde_json::from_value(serde_json::json!({ "variants": variants })).unwrap()
}

fn update_available() -> UpdateCheck {
    UpdateCheck::UpdateAvailable {
        current_version: "0.3.0".to_string(),
        latest_version: "0.4.0".to_string(),
        install_command: INSTALL_COMMAND.to_string(),
        message: format!(
            "sift-cli 0.3.0 is outdated; latest is 0.4.0\nUpdate with:\n\n  {INSTALL_COMMAND}"
        ),
    }
}

fn receiver(status: UpdateCheck) -> watch::Receiver<UpdateCheck> {
    watch::channel(status).1
}

async fn server_with_update_check(
    update_check: Option<watch::Receiver<UpdateCheck>>,
    asset_tool_calls: usize,
) -> (SiftMcpLocalServer, JoinHandle<()>) {
    server_with_client_events(
        update_check,
        asset_tool_calls,
        ClientEventReporter::default(),
    )
    .await
}

async fn server_with_client_events(
    update_check: Option<watch::Receiver<UpdateCheck>>,
    asset_tool_calls: usize,
    client_event_reporter: ClientEventReporter,
) -> (SiftMcpLocalServer, JoinHandle<()>) {
    server_with_feature_flags(
        update_check,
        asset_tool_calls,
        client_event_reporter,
        FeatureFlags::default(),
    )
    .await
}

async fn server_with_feature_flags(
    update_check: Option<watch::Receiver<UpdateCheck>>,
    asset_tool_calls: usize,
    client_event_reporter: ClientEventReporter,
    feature_flags: FeatureFlags,
) -> (SiftMcpLocalServer, JoinHandle<()>) {
    server_with_config(
        update_check,
        asset_tool_calls,
        client_event_reporter,
        feature_flags,
        Vec::new(),
    )
    .await
}

async fn server_with_config(
    update_check: Option<watch::Receiver<UpdateCheck>>,
    asset_tool_calls: usize,
    client_event_reporter: ClientEventReporter,
    feature_flags: FeatureFlags,
    ignored_tools: Vec<String>,
) -> (SiftMcpLocalServer, JoinHandle<()>) {
    let mut mock = MockAssetServiceImpl::new();
    mock.expect_list_assets()
        .times(asset_tool_calls)
        .returning(|_| Ok(Response::new(ListAssetsResponse::default())));

    let mut test_report_mock = MockTestReportServiceImpl::new();
    test_report_mock
        .expect_list_test_reports()
        .times(0..)
        .returning(|_| Ok(Response::new(ListTestReportsResponse::default())));

    let (client, server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;
    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(AssetServiceServer::new(mock))
            .add_service(TestReportServiceServer::new(test_report_mock))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(server)))
            .await
            .unwrap();
    });

    (
        SiftMcpLocalServer::new_with_client_events(
            channel,
            "https://app.test.local".to_string(),
            false,
            false,
            CLI_VERSION.to_string(),
            update_check,
            client_event_reporter,
            feature_flags,
            None,
            ignored_tools,
        )
        .expect("test server configuration is valid"),
        handle,
    )
}

#[tokio::test]
async fn feature_flag_gates_test_report_tools() {
    let (disabled, disabled_handle) = server_with_feature_flags(
        None,
        0,
        ClientEventReporter::default(),
        FeatureFlags::default(),
    )
    .await;
    assert!(disabled.tools().iter().all(|tool| {
        !TOOL_FEATURE_FLAGS
            .iter()
            .any(|&(name, _)| tool.name == name)
    }));
    assert!(
        disabled
            .tools()
            .iter()
            .any(|tool| tool.name == "list_assets")
    );
    disabled_handle.abort();

    let enabled_flags = all_feature_flags();
    let (enabled, enabled_handle) =
        server_with_feature_flags(None, 0, ClientEventReporter::default(), enabled_flags).await;
    let routed_tools = enabled.tools();
    let missing: Vec<_> = TOOL_FEATURE_FLAGS
        .iter()
        .filter_map(|&(name, _)| {
            (!routed_tools.iter().any(|tool| tool.name == name)).then_some(name)
        })
        .collect();
    assert!(
        missing.is_empty(),
        "feature-flagged tools not routed: {missing:?}"
    );
    enabled_handle.abort();
}

/// The `filter` parameter bullet of a tool description, up to the next bullet or blank line.
fn filter_bullet(description: &str) -> String {
    let mut lines = description
        .lines()
        .skip_while(|line| !line.trim_start().starts_with("- `filter`:"));
    let Some(first) = lines.next() else {
        return String::new();
    };
    let rest = lines.take_while(|line| {
        let line = line.trim_start();
        !line.is_empty() && !line.starts_with("- ")
    });
    std::iter::once(first)
        .chain(rest)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The filter service only declares metadata keys as `metadata["<key>"]` and rejects
/// `metadata.<key>`. An agent that copies a dot-form example concludes metadata can't
/// be filtered, so every `filter` that takes metadata must show the bracket form and no
/// description may show a dot-form key.
#[tokio::test]
async fn tool_descriptions_use_bracket_metadata_syntax() {
    let (server, handle) =
        server_with_feature_flags(None, 0, ClientEventReporter::default(), all_feature_flags())
            .await;
    let mut metadata_filters = 0;
    for tool in server.tools() {
        let description = tool.description.as_deref().unwrap_or_default();
        let filter = filter_bullet(description);
        if filter.contains("metadata") {
            metadata_filters += 1;
            assert!(
                filter.contains(r#"`metadata["<key>"]`"#),
                "{} filters on metadata without showing the bracket syntax",
                tool.name
            );
        }
        for (i, _) in description.match_indices("metadata.") {
            let next = description[i + "metadata.".len()..].chars().next();
            assert!(
                !next.is_some_and(|c| c == '{' || c == '_' || c.is_ascii_alphanumeric()),
                "{} shows the unsupported dot metadata syntax",
                tool.name
            );
        }
    }
    assert!(metadata_filters > 0, "no `filter` bullet mentions metadata");
    handle.abort();
}

#[tokio::test]
async fn each_feature_flag_gates_only_its_own_tools() {
    for &(_, flag) in TOOL_FEATURE_FLAGS {
        let flags: FeatureFlags =
            serde_json::from_value(serde_json::json!({ "variants": { flag: { "value": "on" } } }))
                .unwrap();
        let (server, handle) =
            server_with_feature_flags(None, 0, ClientEventReporter::default(), flags).await;
        let routed = server.tools();
        for &(tool_name, tool_flag) in TOOL_FEATURE_FLAGS {
            let is_routed = routed.iter().any(|tool| tool.name == tool_name);
            assert_eq!(
                is_routed,
                tool_flag == flag,
                "with only `{flag}` enabled, `{tool_name}` routed = {is_routed}"
            );
        }
        handle.abort();
    }
}

async fn initialized_client_with_feature_flags(
    feature_flags: FeatureFlags,
) -> (
    BufReader<tokio::io::ReadHalf<DuplexStream>>,
    tokio::io::WriteHalf<DuplexStream>,
    JoinHandle<()>,
) {
    initialized_client_with_config(feature_flags, Vec::new()).await
}

async fn initialized_client_with_config(
    feature_flags: FeatureFlags,
    ignored_tools: Vec<String>,
) -> (
    BufReader<tokio::io::ReadHalf<DuplexStream>>,
    tokio::io::WriteHalf<DuplexStream>,
    JoinHandle<()>,
) {
    let (server, grpc_handle) = server_with_config(
        None,
        0,
        ClientEventReporter::default(),
        feature_flags,
        ignored_tools,
    )
    .await;
    let (reader, mut writer, mcp_handle) = connect_server(server, grpc_handle).await;

    let request = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "0.0.1" }
        }
    });
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();

    (reader, writer, mcp_handle)
}

#[tokio::test]
async fn ignored_tools_are_not_listed() {
    let (mut reader, mut writer, server) =
        initialized_client_with_config(FeatureFlags::default(), vec!["list_assets".to_string()])
            .await;
    let _initialize = read_json(&mut reader).await;
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n")
        .await
        .unwrap();
    let tools = read_json(&mut reader).await;
    let tools = tools["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().all(|tool| tool["name"] != "list_assets"));
    assert!(tools.iter().any(|tool| tool["name"] == "list_runs"));

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn ignored_disabled_tools_are_known() {
    let (client, _server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;
    let tool_name = TOOL_FEATURE_FLAGS[0].0;

    let server = SiftMcpLocalServer::new_with_client_events(
        channel,
        "https://app.test.local".to_string(),
        false,
        false,
        CLI_VERSION.to_string(),
        None,
        ClientEventReporter::default(),
        FeatureFlags::default(),
        None,
        vec![tool_name.to_string(), "check_for_updates".to_string()],
    )
    .unwrap();

    assert!(server.tools().iter().all(|tool| tool.name != tool_name));
    assert!(
        server
            .tools()
            .iter()
            .all(|tool| tool.name != "check_for_updates")
    );
}

#[tokio::test]
async fn ignored_update_tool_is_not_advertised() {
    let (client, _server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;
    let update = update_available();
    let update_check = receiver(update.clone());
    let server = SiftMcpLocalServer::new_with_client_events(
        channel,
        "https://app.test.local".to_string(),
        false,
        false,
        CLI_VERSION.to_string(),
        Some(update_check),
        ClientEventReporter::default(),
        FeatureFlags::default(),
        None,
        vec!["check_for_updates".to_string()],
    )
    .unwrap();

    let instructions = ServerHandler::get_info(&server).instructions.unwrap();
    assert!(instructions.contains(&update.message()));
    assert!(!instructions.contains("check_for_updates"));
    assert!(!instructions.contains("hosted_mcp_notice"));
    assert!(!instructions.contains("/documentation/integrate/hosted-mcp"));
    assert!(
        server
            .tools()
            .iter()
            .all(|tool| tool.name != "check_for_updates")
    );
}

#[tokio::test]
async fn unknown_ignored_tools_fail_startup() {
    let (client, _server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;

    let result = SiftMcpLocalServer::new_with_client_events(
        channel,
        "https://app.test.local".to_string(),
        false,
        false,
        CLI_VERSION.to_string(),
        None,
        ClientEventReporter::default(),
        FeatureFlags::default(),
        None,
        vec!["not_a_tool".to_string(), "also_not_a_tool".to_string()],
    );
    let Err(error) = result else {
        panic!("expected unknown ignored tools to fail startup");
    };

    assert!(error.to_string().contains("not_a_tool"));
    assert!(error.to_string().contains("also_not_a_tool"));
}

#[tokio::test]
async fn feature_flagged_tool_calls_require_the_flag() {
    let (mut reader, mut writer, server) =
        initialized_client_with_feature_flags(FeatureFlags::default()).await;
    let _initialize = read_json(&mut reader).await;
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n")
        .await
        .unwrap();
    let tools = read_json(&mut reader).await;
    let tools = tools["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().all(|tool| {
        !TOOL_FEATURE_FLAGS
            .iter()
            .any(|&(name, _)| tool["name"] == name)
    }));
    assert!(tools.iter().any(|tool| tool["name"] == "list_assets"));
    writer
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"list_test_reports\",\"arguments\":{\"filter\":\"\"}}}\n",
        )
        .await
        .unwrap();
    let response = read_json(&mut reader).await;
    assert!(response["error"].is_object());
    assert!(
        response["error"]["message"]
            .as_str()
            .unwrap()
            .to_ascii_lowercase()
            .contains("not found"),
        "unexpected response: {response}"
    );
    finish(reader, writer, server).await;

    let (mut reader, mut writer, server) =
        initialized_client_with_feature_flags(all_feature_flags()).await;
    let _initialize = read_json(&mut reader).await;
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"list_test_reports\",\"arguments\":{\"filter\":\"\"}}}\n",
        )
        .await
        .unwrap();
    let response = read_json(&mut reader).await;
    assert_eq!(
        response["result"]["structuredContent"],
        serde_json::json!({ "test_reports": [], "count": 0, "has_more": false })
    );
    finish(reader, writer, server).await;
}

async fn connected_client_with_events(
    update_check: Option<watch::Receiver<UpdateCheck>>,
    asset_tool_calls: usize,
    client_event_reporter: ClientEventReporter,
) -> (
    BufReader<tokio::io::ReadHalf<DuplexStream>>,
    tokio::io::WriteHalf<DuplexStream>,
    JoinHandle<()>,
) {
    let (server, grpc_handle) =
        server_with_client_events(update_check, asset_tool_calls, client_event_reporter).await;
    connect_server(server, grpc_handle).await
}

async fn initialized_client(
    update_check: Option<watch::Receiver<UpdateCheck>>,
    asset_tool_calls: usize,
) -> (
    BufReader<tokio::io::ReadHalf<DuplexStream>>,
    tokio::io::WriteHalf<DuplexStream>,
    JoinHandle<()>,
) {
    initialized_client_for_version(
        update_check,
        asset_tool_calls,
        ProtocolVersion::V_2025_11_25,
    )
    .await
}

async fn initialized_client_for_version(
    update_check: Option<watch::Receiver<UpdateCheck>>,
    asset_tool_calls: usize,
    protocol_version: ProtocolVersion,
) -> (
    BufReader<tokio::io::ReadHalf<DuplexStream>>,
    tokio::io::WriteHalf<DuplexStream>,
    JoinHandle<()>,
) {
    let (reader, mut writer, mcp_handle) = connected_client(update_check, asset_tool_calls).await;

    let request = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": protocol_version,
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "0.0.1" }
        }
    });
    writer
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();

    (reader, writer, mcp_handle)
}

async fn connected_client(
    update_check: Option<watch::Receiver<UpdateCheck>>,
    asset_tool_calls: usize,
) -> (
    BufReader<tokio::io::ReadHalf<DuplexStream>>,
    tokio::io::WriteHalf<DuplexStream>,
    JoinHandle<()>,
) {
    let (server, grpc_handle) = server_with_update_check(update_check, asset_tool_calls).await;
    connect_server(server, grpc_handle).await
}

async fn connect_server(
    server: SiftMcpLocalServer,
    grpc_handle: JoinHandle<()>,
) -> (
    BufReader<tokio::io::ReadHalf<DuplexStream>>,
    tokio::io::WriteHalf<DuplexStream>,
    JoinHandle<()>,
) {
    let (server_transport, client_transport) = tokio::io::duplex(8192);
    let mcp_handle = tokio::spawn(async move {
        let service = server.serve(server_transport).await.unwrap();
        service.waiting().await.unwrap();
        grpc_handle.abort();
    });
    let (reader, writer) = tokio::io::split(client_transport);
    let reader = BufReader::new(reader);

    (reader, writer, mcp_handle)
}

fn modern_request(id: u64, method: &str) -> Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": {
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientInfo": {
                    "name": "test-client",
                    "version": "0.0.1"
                },
                "io.modelcontextprotocol/clientCapabilities": {}
            }
        }
    })
}

/// A pre-2026 list result: a plain item array with none of the 2026 result
/// envelope fields.
fn assert_legacy_list_result<'a>(response: &'a Value, item_key: &str) -> &'a [Value] {
    assert!(response["result"].get("resultType").is_none(), "{response}");
    assert!(response["result"].get("ttlMs").is_none(), "{response}");
    assert!(response["result"].get("cacheScope").is_none(), "{response}");
    response["result"][item_key].as_array().unwrap()
}

fn assert_modern_list_result<'a>(response: &'a Value, item_key: &str) -> &'a [Value] {
    assert_eq!(response["result"]["resultType"], "complete");
    assert_eq!(response["result"]["ttlMs"], 0);
    assert_eq!(response["result"]["cacheScope"], "public");
    response["result"][item_key].as_array().unwrap()
}

async fn read_json(reader: &mut BufReader<tokio::io::ReadHalf<DuplexStream>>) -> Value {
    let mut response = String::new();
    reader.read_line(&mut response).await.unwrap();
    serde_json::from_str(&response).unwrap()
}

async fn finish(
    reader: BufReader<tokio::io::ReadHalf<DuplexStream>>,
    writer: tokio::io::WriteHalf<DuplexStream>,
    server: JoinHandle<()>,
) {
    drop(writer);
    drop(reader);
    server.await.unwrap();
}

#[tokio::test]
async fn initialize_prepends_a_cached_update_notice() {
    let expected = update_available();
    let expected_message = expected.message();
    let (mut reader, writer, server) = initialized_client(Some(receiver(expected)), 0).await;

    let response = read_json(&mut reader).await;
    let instructions = response["result"]["instructions"].as_str().unwrap();

    assert!(instructions.starts_with(&expected_message));
    assert!(instructions[..instructions.len().min(512)].contains(INSTALL_COMMAND));
    assert!(instructions.contains("Repeat the notice in every session"));
    assert!(instructions.ends_with(EXPECTED_BASE_INSTRUCTIONS));
    assert!(instructions.len() < 2048);

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn initialize_instructs_the_agent_to_check_once() {
    let current = UpdateCheck::Current {
        current_version: "0.4.0".to_string(),
        latest_version: "0.4.0".to_string(),
    };
    let (mut reader, writer, server) = initialized_client(Some(receiver(current)), 0).await;

    let response = read_json(&mut reader).await;

    assert_eq!(
        response["result"]["instructions"],
        EXPECTED_BASE_INSTRUCTIONS
    );

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn get_info_reports_the_injected_cli_version() {
    let current = UpdateCheck::Current {
        current_version: "0.4.0".to_string(),
        latest_version: "0.4.0".to_string(),
    };
    let (server, grpc_handle) = server_with_update_check(Some(receiver(current)), 0).await;

    assert_eq!(
        ServerHandler::get_info(&server).server_info.version,
        CLI_VERSION
    );

    grpc_handle.abort();
}

#[tokio::test]
async fn every_registered_tool_has_a_client_event() {
    let current = UpdateCheck::Current {
        current_version: "0.4.0".to_string(),
        latest_version: "0.4.0".to_string(),
    };
    let (server, grpc_handle) = server_with_feature_flags(
        Some(receiver(current)),
        0,
        ClientEventReporter::default(),
        all_feature_flags(),
    )
    .await;
    let missing: Vec<_> = server
        .tools()
        .into_iter()
        .filter_map(|tool| {
            event_for_tool(tool.name.as_ref())
                .is_none()
                .then_some(tool.name)
        })
        .collect();

    assert!(
        missing.is_empty(),
        "tools without client events: {missing:?}"
    );

    grpc_handle.abort();
}

#[tokio::test]
async fn client_event_failure_does_not_change_the_tool_result() {
    let reporter = ClientEventReporter::new(
        ClientEventConfig::new("invalid rest URI".to_string(), "test-key".to_string()),
        crate::ClientName::SiftMcp,
        CLI_VERSION,
    );
    let (mut reader, mut writer, server) = connected_client_with_events(None, 1, reporter).await;
    let initialize = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "0.0.1" }
        }
    });
    writer
        .write_all(format!("{initialize}\n").as_bytes())
        .await
        .unwrap();
    let _initialize = read_json(&mut reader).await;
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"list_assets\",\"arguments\":{\"filter\":\"\"}}}\n",
        )
        .await
        .unwrap();

    let response = read_json(&mut reader).await;

    assert_eq!(
        response["result"]["structuredContent"],
        serde_json::json!({ "assets": [], "count": 0, "has_more": false })
    );

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn tool_call_sends_its_client_event() {
    let (rest_uri, event_server) = start_event_server().await;
    let reporter = ClientEventReporter::new(
        ClientEventConfig::new(rest_uri, "test-key".to_string()),
        crate::ClientName::SiftMcp,
        CLI_VERSION,
    );
    let (mut reader, mut writer, server) = connected_client_with_events(None, 1, reporter).await;
    let initialize = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "0.0.1" }
        }
    });
    writer
        .write_all(format!("{initialize}\n").as_bytes())
        .await
        .unwrap();
    let _initialize = read_json(&mut reader).await;
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"list_assets\",\"arguments\":{\"filter\":\"\"}}}\n",
        )
        .await
        .unwrap();

    let response = read_json(&mut reader).await;
    assert_eq!(
        response["result"]["structuredContent"],
        serde_json::json!({ "assets": [], "count": 0, "has_more": false })
    );

    let request = String::from_utf8(event_server.await.unwrap()).unwrap();
    let (headers, body) = request.split_once("\r\n\r\n").unwrap();
    assert!(
        headers
            .lines()
            .any(|line| line.eq_ignore_ascii_case("user-agent: sift_mcp/7.8.9"))
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(body).unwrap(),
        serde_json::json!({
            "event": "CLIENT_EVENT_USER_CALLED_MCP_TOOL_LIST_ASSETS"
        })
    );

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn current_update_tool_includes_hosted_setup_without_reporting_an_update() {
    let current = UpdateCheck::Current {
        current_version: "0.9.2".to_string(),
        latest_version: "0.9.2".to_string(),
    };
    let (mut reader, mut writer, server) = initialized_client(Some(receiver(current)), 0).await;
    let _initialize = read_json(&mut reader).await;
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"check_for_updates\",\"arguments\":{}}}\n",
        )
        .await
        .unwrap();
    let response = read_json(&mut reader).await;
    let body = &response["result"]["structuredContent"];
    assert_eq!(body["status"], "current");
    assert_eq!(body["current_version"], "0.9.2");
    assert_eq!(body["latest_version"], "0.9.2");
    assert!(body.get("install_command").is_none());
    let notice = body["hosted_mcp_notice"].as_str().unwrap();
    assert!(notice.contains("https://docs.siftstack.com/documentation/integrate/hosted-mcp"));
    assert!(notice.contains("must have hosted MCP enabled"));
    let text = response["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("sift-cli 0.9.2 is current; latest is 0.9.2."));
    assert!(text.contains(notice));
    finish(reader, writer, server).await;
}

#[tokio::test]
async fn update_tool_waits_for_the_background_check_and_returns_the_install_command() {
    let (sender, update_check) = watch::channel(UpdateCheck::Checking {
        current_version: "0.3.0".to_string(),
    });
    let (mut reader, mut writer, server) = initialized_client(Some(update_check), 0).await;
    let _initialize = read_json(&mut reader).await;
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"check_for_updates\",\"arguments\":{}}}\n",
        )
        .await
        .unwrap();

    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(25)).await;
        sender.send(update_available()).unwrap();
    });
    let response = read_json(&mut reader).await;

    assert_eq!(
        response["result"]["structuredContent"]["status"],
        "update_available"
    );
    assert_eq!(
        response["result"]["structuredContent"]["install_command"],
        INSTALL_COMMAND
    );
    assert!(
        response["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains(INSTALL_COMMAND)
    );

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn update_tool_fails_open_when_the_background_check_closes() {
    let (sender, update_check) = watch::channel(UpdateCheck::Checking {
        current_version: "0.3.0".to_string(),
    });
    let (mut reader, mut writer, server) = initialized_client(Some(update_check), 1).await;
    let _initialize = read_json(&mut reader).await;
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    drop(sender);
    writer
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"check_for_updates\",\"arguments\":{}}}\n",
        )
        .await
        .unwrap();

    let response = read_json(&mut reader).await;
    assert_eq!(
        response["result"]["structuredContent"]["status"],
        "unavailable"
    );
    assert_eq!(
        response["result"]["structuredContent"]["current_version"],
        "0.3.0"
    );

    writer
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"list_assets\",\"arguments\":{\"filter\":\"\"}}}\n",
        )
        .await
        .unwrap();
    let assets = read_json(&mut reader).await;
    assert_eq!(
        assets["result"]["structuredContent"],
        serde_json::json!({ "assets": [], "count": 0, "has_more": false })
    );

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn update_notice_does_not_change_unrelated_tool_results() {
    let (mut reader, mut writer, server) =
        initialized_client(Some(receiver(update_available())), 1).await;
    let _initialize = read_json(&mut reader).await;
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"list_assets\",\"arguments\":{\"filter\":\"\"}}}\n",
        )
        .await
        .unwrap();

    let response = read_json(&mut reader).await;

    assert_eq!(
        response["result"]["structuredContent"],
        serde_json::json!({ "assets": [], "count": 0, "has_more": false })
    );
    assert_eq!(response["result"]["content"].as_array().unwrap().len(), 1);

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn disabled_update_check_is_not_advertised() {
    let (mut reader, mut writer, server) = initialized_client(None, 0).await;
    let initialize = read_json(&mut reader).await;
    let instructions = initialize["result"]["instructions"].as_str().unwrap();
    assert!(!instructions.contains("check_for_updates"));
    assert!(!instructions.contains("hosted_mcp_notice"));
    assert!(!instructions.contains("/documentation/integrate/hosted-mcp"));

    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n")
        .await
        .unwrap();
    let tools = read_json(&mut reader).await;
    assert!(
        tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .all(|tool| tool["name"] != "check_for_updates")
    );

    finish(reader, writer, server).await;
}

/// `2026-07-28` has no `initialize` handshake, so rmcp (3.2.0+) answers a
/// client that names it over `initialize` with the newest legacy version and
/// serves the session in that shape. Stateless 2026 clients carry the version
/// in per-request `_meta` instead; see the `stateless_2026_*` tests.
#[tokio::test]
async fn claude_legacy_handshake_naming_2026_is_negotiated_down() {
    let current = UpdateCheck::Current {
        current_version: "0.4.0".to_string(),
        latest_version: "0.4.0".to_string(),
    };
    let (mut reader, mut writer, server) =
        initialized_client_for_version(Some(receiver(current)), 0, ProtocolVersion::V_2026_07_28)
            .await;

    let initialize = read_json(&mut reader).await;
    assert_eq!(initialize["result"]["protocolVersion"], "2025-11-25");

    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n")
        .await
        .unwrap();
    let tools = read_json(&mut reader).await;
    let tools = assert_legacy_list_result(&tools, "tools");
    assert!(tools.iter().any(|tool| tool["name"] == "list_assets"));
    assert!(tools.iter().any(|tool| tool["name"] == "check_for_updates"));

    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"prompts/list\",\"params\":{}}\n")
        .await
        .unwrap();
    let prompts = read_json(&mut reader).await;
    let prompts = assert_legacy_list_result(&prompts, "prompts");
    assert!(
        prompts
            .iter()
            .any(|prompt| prompt["name"] == "explore_asset")
    );

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn stateless_2026_requests_get_discovery_and_complete_list_results() {
    let current = UpdateCheck::Current {
        current_version: "0.4.0".to_string(),
        latest_version: "0.4.0".to_string(),
    };
    let (mut reader, mut writer, server) = connected_client(Some(receiver(current)), 0).await;

    let discover = modern_request(1, "server/discover");
    writer
        .write_all(format!("{discover}\n").as_bytes())
        .await
        .unwrap();
    let discover = read_json(&mut reader).await;
    assert_eq!(discover["result"]["resultType"], "complete");
    assert_eq!(discover["result"]["ttlMs"], 0);
    assert_eq!(discover["result"]["cacheScope"], "private");
    assert!(
        discover["result"]["supportedVersions"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("2026-07-28"))
    );
    assert!(discover["result"]["capabilities"]["tools"].is_object());
    assert!(discover["result"]["capabilities"]["prompts"].is_object());

    let list_tools = modern_request(2, "tools/list");
    writer
        .write_all(format!("{list_tools}\n").as_bytes())
        .await
        .unwrap();
    let tools = read_json(&mut reader).await;
    let tools = assert_modern_list_result(&tools, "tools");
    assert!(tools.iter().any(|tool| tool["name"] == "list_assets"));
    assert!(tools.iter().any(|tool| tool["name"] == "check_for_updates"));

    let list_prompts = modern_request(3, "prompts/list");
    writer
        .write_all(format!("{list_prompts}\n").as_bytes())
        .await
        .unwrap();
    let prompts = read_json(&mut reader).await;
    let prompts = assert_modern_list_result(&prompts, "prompts");
    assert!(
        prompts
            .iter()
            .any(|prompt| prompt["name"] == "explore_asset")
    );

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn legacy_2025_lists_keep_the_legacy_result_shape() {
    let (mut reader, mut writer, server) = initialized_client(None, 0).await;
    let initialize = read_json(&mut reader).await;
    assert_eq!(initialize["result"]["protocolVersion"], "2025-11-25");

    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .unwrap();
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n")
        .await
        .unwrap();
    let tools = read_json(&mut reader).await;
    assert!(tools["result"].get("resultType").is_none());
    assert!(tools["result"].get("ttlMs").is_none());
    assert!(tools["result"].get("cacheScope").is_none());

    finish(reader, writer, server).await;
}

#[tokio::test]
async fn server_instructions_explain_agent_lifecycle() {
    let (server, _h) = server_with_update_check(None, 0).await;
    let instructions = ServerHandler::get_info(&server)
        .instructions
        .expect("server should advertise lifecycle instructions");

    assert!(instructions.contains("sift-cli agent"));
    assert!(instructions.contains("doctor"));
    assert!(instructions.contains("install"));
    assert!(instructions.contains("update"));
}

#[tokio::test]
async fn local_update_artifact_requires_its_feature_flag_for_discovery_and_dispatch() {
    for flag_value in [None, Some("off"), Some("on")] {
        let writes = Arc::new(AtomicUsize::new(0));
        let seen = writes.clone();
        let mut mock = MockArtifactServiceImpl::new();
        mock.expect_update_artifact().returning(move |request| {
            seen.fetch_add(1, Ordering::SeqCst);
            assert_eq!(request.get_ref().artifact_id, "art-1");
            Ok(Response::new(UpdateArtifactResponse {
                artifact: Some(crate::tool::core::artifacts::test::sample_artifact()),
            }))
        });
        let (client, grpc_server) = tokio::io::duplex(8192);
        let channel = memory_grpc_channel(client).await;
        let task = tokio::spawn(async move {
            Server::builder()
                .add_service(ArtifactServiceServer::new(mock))
                .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(grpc_server)))
                .await
                .unwrap();
        });
        let flags = match flag_value {
            Some(value) => serde_json::from_value(serde_json::json!({
                "variants":{"chat-agents-service":{"value":value}}
            }))
            .unwrap(),
            None => FeatureFlags::default(),
        };
        // A valid destructive configuration ensures any refusal is due to the feature flag.
        let server = SiftMcpLocalServer::new_with_client_events(
            channel,
            "https://app.test.local".into(),
            false,
            true,
            CLI_VERSION.into(),
            None,
            ClientEventReporter::default(),
            flags,
            None,
            Vec::new(),
        )
        .unwrap();
        let enabled = flag_value == Some("on");
        let catalog = server
            .list_tools(None, crate::test_util::request_context())
            .await
            .unwrap();
        assert_eq!(
            catalog
                .tools
                .iter()
                .any(|tool| tool.name == "update_artifact"),
            enabled
        );
        assert_eq!(server.get_tool("update_artifact").is_some(), enabled);
        let mut request = rmcp::model::CallToolRequestParams::new("update_artifact");
        request.arguments = Some(
            serde_json::json!({
                "items":[{"artifact_id":"art-1","title":"updated"}]
            })
            .as_object()
            .unwrap()
            .clone(),
        );
        let response = server
            .call_tool(request, crate::test_util::request_context())
            .await;
        if enabled {
            let rmcp::model::CallToolResponse::Complete(result) = response.unwrap() else {
                panic!("expected a completed artifact update");
            };
            let artifact = crate::tool::common::test_support::first_result(result);
            assert_eq!(artifact["artifact"]["artifactId"], "art-1");
            assert_eq!(writes.load(Ordering::SeqCst), 1);
        } else {
            assert!(
                response
                    .unwrap_err()
                    .message
                    .to_ascii_lowercase()
                    .contains("not found")
            );
            assert_eq!(writes.load(Ordering::SeqCst), 0);
        }
        task.abort();
    }
}
