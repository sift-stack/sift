use std::sync::{Arc, Mutex};

use axum::{
    extract::{Request, State},
    middleware::{self, Next},
    response::Response,
};
use clap::Parser;
use rmcp::{
    ServerHandler,
    model::{ServerCapabilities, ServerConfig},
    transport::{
        IntoTransport, StreamableHttpServerConfig, StreamableHttpService,
        streamable_http_server::session::local::LocalSessionManager,
    },
};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader, DuplexStream};

use super::{allow_write, endpoint, forward, hosted_transport};
use crate::cli::{Args, Cmd, McpArgs};

fn parse(args: &[&str]) -> Result<McpArgs, clap::Error> {
    let args = Args::try_parse_from(["sift-cli", "mcp"].iter().chain(args))?;
    let Some(Cmd::Mcp(args)) = args.cmd else {
        panic!("expected the MCP command");
    };
    Ok(args)
}

#[test]
fn endpoint_is_read_only_unless_writes_are_allowed() {
    assert_eq!(
        endpoint("https://api.test.local/", false).unwrap(),
        "https://api.test.local/mcp?read-only=true"
    );
    assert_eq!(
        endpoint("https://api.test.local", true).unwrap(),
        "https://api.test.local/mcp"
    );
    assert_eq!(
        endpoint("https://api.test.local/sift/", false).unwrap(),
        "https://api.test.local/sift/mcp?read-only=true"
    );
}

#[test]
fn endpoint_rejects_a_rest_uri_that_would_hide_the_read_only_query() {
    for rest_uri in [
        "https://api.test.local/mcp#fragment",
        "https://api.test.local?mode=x",
        "api.test.local",
    ] {
        assert!(endpoint(rest_uri, false).is_err(), "{rest_uri}");
    }
}

#[test]
fn access_flags_map_to_hosted_access() {
    assert!(!allow_write(&parse(&["--remote"]).unwrap()).unwrap());
    assert!(allow_write(&parse(&["--remote", "--allow-write"]).unwrap()).unwrap());
    assert!(allow_write(&parse(&["--remote", "--allow-destructive"]).unwrap()).unwrap());
    assert!(
        allow_write(&parse(&["--remote", "--allow-create", "--allow-destructive"]).unwrap())
            .unwrap()
    );

    let error = allow_write(&parse(&["--remote", "--allow-create"]).unwrap()).unwrap_err();
    assert!(error.to_string().contains("--allow-write"), "{error}");
}

#[test]
fn remote_flags_reject_unsupported_combinations() {
    assert!(parse(&["--allow-write"]).is_err());
    assert!(parse(&["--remote", "--ignore-tool", "ping"]).is_err());
    assert!(parse(&["--remote", "--chat"]).is_err());
    assert!(parse(&["--remote", "--disable-update-check"]).is_ok());
}

struct TestServer;

impl ServerHandler for TestServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
}

/// The query string and `Authorization` header of each hosted request.
type Seen = Arc<Mutex<Vec<(Option<String>, Option<String>)>>>;

async fn record(State(seen): State<Seen>, request: Request, next: Next) -> Response {
    let query = request.uri().query().map(str::to_string);
    let authorization = request
        .headers()
        .get(reqwest::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    seen.lock().unwrap().push((query, authorization));
    next.run(request).await
}

async fn hosted_server() -> (String, Seen) {
    let seen = Seen::default();
    let service = StreamableHttpService::new(
        || Ok(TestServer),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default(),
    );
    let app = axum::Router::new()
        .route_service("/mcp", service)
        .layer(middleware::from_fn_with_state(seen.clone(), record));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), seen)
}

/// Starts `forward` against `url` and returns the client's end of stdio.
fn start(url: String) -> (DuplexStream, tokio::task::JoinHandle<anyhow::Result<()>>) {
    let (client, proxy) = tokio::io::duplex(64 * 1024);
    let remote = hosted_transport(&url, "test-key".to_string()).unwrap();
    let task = tokio::spawn(async move {
        forward(tokio::io::split(proxy).into_transport(), remote, &url).await
    });
    (client, task)
}

async fn send(write: &mut (impl AsyncWrite + Unpin), message: Value) {
    let mut line = serde_json::to_vec(&message).unwrap();
    line.push(b'\n');
    write.write_all(&line).await.unwrap();
}

async fn receive(reader: &mut BufReader<tokio::io::ReadHalf<DuplexStream>>) -> Value {
    let mut line = String::new();
    reader.read_line(&mut line).await.unwrap();
    serde_json::from_str(&line).unwrap()
}

fn initialize(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "0"},
        },
    })
}

#[tokio::test]
async fn forwards_requests_with_the_profile_key() {
    let (base, seen) = hosted_server().await;
    let (client, task) = start(endpoint(&base, false).unwrap());
    let (read, mut write) = tokio::io::split(client);
    let mut reader = BufReader::new(read);

    send(&mut write, initialize(1)).await;
    let response = receive(&mut reader).await;
    assert_eq!(response["id"], 1, "{response}");
    assert!(
        response["result"]["capabilities"]["tools"].is_object(),
        "{response}"
    );

    send(
        &mut write,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;
    send(
        &mut write,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    )
    .await;
    let response = receive(&mut reader).await;
    assert_eq!(response["id"], 2, "{response}");
    assert!(response["result"]["tools"].is_array(), "{response}");

    // Closing the client's stdin ends the session.
    write.shutdown().await.unwrap();
    task.await.unwrap().unwrap();

    let seen = seen.lock().unwrap();
    assert!(!seen.is_empty());
    for (query, authorization) in seen.iter() {
        assert_eq!(query.as_deref(), Some("read-only=true"));
        assert_eq!(authorization.as_deref(), Some("Bearer test-key"));
    }
}

#[tokio::test]
async fn unreachable_server_answers_initialize_with_an_error() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    drop(listener);

    let (mut client, task) = start(url.clone());
    send(&mut client, initialize(7)).await;
    let (read, _write) = tokio::io::split(client);
    let response = receive(&mut BufReader::new(read)).await;

    assert_eq!(response["id"], 7, "{response}");
    let message = response["error"]["message"].as_str().unwrap();
    assert!(message.contains(&url), "{message}");
    assert!(message.contains("hosted MCP is enabled"), "{message}");
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn redirects_are_not_followed() {
    let seen = Seen::default();
    let app = axum::Router::new()
        .route(
            "/mcp",
            axum::routing::post(|| async { axum::response::Redirect::temporary("/mcp/") }),
        )
        .route(
            "/mcp/",
            axum::routing::post(|| async { axum::http::StatusCode::OK }),
        )
        .layer(middleware::from_fn_with_state(seen.clone(), record));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let (mut client, task) = start(endpoint(&format!("http://{address}"), false).unwrap());
    send(&mut client, initialize(3)).await;
    let (read, _write) = tokio::io::split(client);
    let response = receive(&mut BufReader::new(read)).await;

    assert_eq!(response["id"], 3, "{response}");
    assert!(response["error"].is_object(), "{response}");
    task.await.unwrap().unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "the redirect was followed");
    assert_eq!(seen[0].0.as_deref(), Some("read-only=true"));
}
