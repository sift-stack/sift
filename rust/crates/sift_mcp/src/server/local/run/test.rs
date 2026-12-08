use crate::{DeclarativeService, RestConfig};

async fn server_with_schema_endpoint(
    rest_uri: String,
) -> (super::SiftMcpLocalServer, tempdir::TempDir) {
    let cache = tempdir::TempDir::new("schema-startup-test").unwrap();
    let (client, _server) = tokio::io::duplex(1024);
    let channel = crate::test_util::grpc::memory_grpc_channel(client).await;
    let mut server =
        super::SiftMcpLocalServer::new(channel, "https://app.example.test".into(), false, false);
    server.declarative_service =
        DeclarativeService::new(Some(RestConfig::new(rest_uri, "test-key".into())), "test")
            .with_cache_root(cache.path());
    (server, cache)
}

#[tokio::test]
async fn startup_download_populates_the_cache_file_before_any_schema_call() {
    let body = r#"{"$defs":{},"type":"object"}"#;
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let (rest_uri, http) = crate::client_event::start_http_server(response.into_bytes()).await;
    let (server, _cache) = server_with_schema_endpoint(rest_uri).await;
    let task = super::ChartSchemaDownload::start(&server, true).unwrap();
    task.await.unwrap();
    let request = tokio::time::timeout(std::time::Duration::from_secs(2), http)
        .await
        .expect("startup must contact the schema endpoint")
        .unwrap();
    assert!(String::from_utf8_lossy(&request).starts_with("GET /download/"));
    // The mock is now closed, so this can only succeed from the cache file.
    let path = server
        .declarative_service
        .chart_schema_path()
        .await
        .unwrap();
    assert!(path.is_absolute());
    assert!(path.is_file());
}

#[tokio::test]
async fn startup_download_is_skipped_without_rest_or_when_schema_tool_is_ignored() {
    let (mut server, _cache) = server_with_schema_endpoint("http://127.0.0.1:1".into()).await;
    assert!(super::ChartSchemaDownload::start(&server, false).is_none());
    server.tool_router.remove_route("get_chart_schema");
    assert!(super::ChartSchemaDownload::start(&server, true).is_none());
}

#[tokio::test]
async fn unavailable_schema_does_not_fail_startup() {
    let response = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let (rest_uri, http) = crate::client_event::start_http_server(response.to_vec()).await;
    let (server, _cache) = server_with_schema_endpoint(rest_uri).await;
    super::ChartSchemaDownload::start(&server, true)
        .unwrap()
        .await
        .expect("schema failure must not fail the background task or MCP startup");
    let request = tokio::time::timeout(std::time::Duration::from_secs(2), http)
        .await
        .expect("startup must contact the schema endpoint")
        .unwrap();
    assert!(String::from_utf8_lossy(&request).starts_with("GET /download/"));
}

#[tokio::test]
async fn stalled_schema_download_does_not_block_mcp_initialization_or_other_tools() {
    use rmcp::ServiceExt;
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rest_uri = format!("http://{}", listener.local_addr().unwrap());
    let (accepted, request) = tokio::sync::oneshot::channel();
    let http = tokio::spawn(async move {
        let _connection = listener.accept().await.unwrap();
        accepted.send(()).unwrap();
        std::future::pending::<()>().await;
    });
    let (server, _cache) = server_with_schema_endpoint(rest_uri).await;
    let download = super::ChartSchemaDownload::start(&server, true).unwrap();
    // Observe the startup fetch without making a schema tool call.
    tokio::time::timeout(Duration::from_secs(2), request)
        .await
        .unwrap()
        .unwrap();
    let (client, transport) = tokio::io::duplex(65536);
    let serving = tokio::spawn(async move {
        let service = server.serve(transport).await.unwrap();
        service.waiting().await.unwrap();
    });
    let (reader, mut writer) = tokio::io::split(client);
    let mut lines = BufReader::new(reader).lines();
    let requests = [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2024-11-05","capabilities":{},
            "clientInfo":{"name":"schema-startup-test","version":"1"}
        }}),
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
            "name":"explore_url","arguments":{"run_ids":["test-run"]}
        }}),
    ];
    for request in requests {
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let line = tokio::time::timeout(Duration::from_secs(2), lines.next_line())
            .await
            .expect("schema download must not block unrelated MCP requests")
            .unwrap()
            .unwrap();
        let response: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["id"], request["id"]);
        assert!(response.get("error").is_none(), "{response}");
        assert_ne!(response["result"]["isError"], true);
        if request["id"] == 1 {
            writer
                .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
                .await
                .unwrap();
        }
    }
    download.abort();
    assert!(download.await.unwrap_err().is_cancelled());
    http.abort();
    serving.abort();
}
