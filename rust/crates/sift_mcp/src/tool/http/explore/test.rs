use super::*;
use crate::{
    FeatureFlags, SimpleGrpcChannelProvider,
    service::declarative::test::{http_response, start_sequence_server},
    test_util::{grpc::memory_grpc_channel, request_context},
};
use rmcp::ServerHandler;

fn caller(key: &str) -> RequestContext<RoleServer> {
    authorization(&format!("Bearer {key}"))
}

fn authorization(value: &str) -> RequestContext<RoleServer> {
    let mut context = request_context();
    let (parts, _) = http::Request::builder()
        .header("authorization", value)
        .body(())
        .unwrap()
        .into_parts();
    context.extensions.insert(parts);
    context
}

async fn setup(rest_uri: String) -> SiftMcpHttpServer {
    setup_with_app_uri(rest_uri, "https://app.invalid".into()).await
}

async fn setup_with_app_uri(rest_uri: String, app_uri: String) -> SiftMcpHttpServer {
    let (client, _server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;
    SiftMcpHttpServer::new(
        SimpleGrpcChannelProvider::new(channel),
        app_uri,
        Some(rest_uri),
        FeatureFlags::default(),
    )
}

fn chart() -> Parameters<ChartParams> {
    Parameters(ChartParams {
        spec: "version: 0".into(),
        surface: None,
        accept_warnings: false,
    })
}

async fn finish_requests(mut task: tokio::task::JoinHandle<Vec<Vec<u8>>>) -> Vec<Vec<u8>> {
    match tokio::time::timeout(std::time::Duration::from_secs(2), &mut task).await {
        Ok(result) => result.expect("request server failed"),
        Err(_) => {
            task.abort();
            panic!("expected REST requests did not arrive within two seconds");
        }
    }
}

#[tokio::test]
async fn returns_schema_json_fragment_without_a_file_path() {
    let (uri, requests) = start_sequence_server(vec![http_response(
        "200 OK",
        r#"{"$defs":{"Chart":{}},"properties":{"version":{"type":"integer"}}}"#,
    )])
    .await;
    let server = setup(uri).await;
    let result = server
        .get_chart_schema(
            caller("a"),
            Parameters(SchemaParams {
                pointer: Some("/properties".into()),
            }),
        )
        .await
        .unwrap();
    let body = result.structured_content.unwrap();
    assert_eq!(body["schema"]["version"]["type"], "integer");
    assert!(body.get("schema_path").is_none());
    let requests = finish_requests(requests).await;
    let request = String::from_utf8_lossy(&requests[0]);
    assert!(request.starts_with("GET /download/schemas/declarative-chart/0/"));
    assert!(request.contains("authorization: Bearer a"));
}

#[tokio::test]
async fn identical_specs_do_not_share_auth_or_cached_links_between_calls() {
    let ok = || http_response("200 OK", r#"{"valid":true}"#);
    let (uri, requests) = start_sequence_server(vec![
        ok(),
        http_response("200 OK", r#"{"shortLink":"a"}"#),
        ok(),
        http_response("200 OK", r#"{"shortLink":"b"}"#),
    ])
    .await;
    let server = setup(uri).await;
    let a = server
        .create_declarative_chart(caller("key-a"), chart())
        .await
        .unwrap()
        .structured_content
        .unwrap();
    let b = server
        .create_declarative_chart(caller("key-b"), chart())
        .await
        .unwrap()
        .structured_content
        .unwrap();
    assert_eq!(a["delivered"], true);
    assert_eq!(b["delivered"], true);
    assert_eq!(a["exploreUrl"], "https://app.invalid/share/a");
    assert_eq!(b["exploreUrl"], "https://app.invalid/share/b");
    let requests = finish_requests(requests).await;
    assert_eq!(requests.len(), 4);
    for (index, request) in requests.iter().enumerate() {
        let text = String::from_utf8_lossy(request);
        assert!(text.contains(if index < 2 {
            "authorization: Bearer key-a"
        } else {
            "authorization: Bearer key-b"
        }));
    }
}

#[tokio::test]
async fn warnings_prevent_delivery_on_every_surface_until_explicitly_accepted() {
    for surface in ["explore", "agents", "canvas", "edge"] {
        let (uri, stop, requests) = counted_response_server(http_response(
            "200 OK",
            r#"{"valid":true,"warnings":[{"message":"surface gap","path":"/chart"}]}"#,
        ))
        .await;
        let server = setup(uri).await;
        let mut params = chart();
        params.0.surface = Some(surface.into());
        let body = server
            .create_declarative_chart(caller("a"), params)
            .await
            .unwrap()
            .structured_content
            .unwrap();
        assert_eq!(body["delivered"], false);
        assert_eq!(body["reason"], "warnings");
        assert!(
            body["next_step"]
                .as_str()
                .unwrap()
                .contains("accept_warnings:true")
        );
        assert!(
            !body["next_step"]
                .as_str()
                .unwrap()
                .contains("Disclose the accepted")
        );
        assert!(body.get("shortLink").is_none());
        assert!(body.get("exploreUrl").is_none());
        assert!(body.get("spec").is_none());
        let _ = stop.send(());
        assert_eq!(finish_requests(requests).await.len(), 1);
    }
}

#[tokio::test]
async fn accepted_warnings_are_preserved_and_disclosed_on_every_surface() {
    let warnings = json!([{"message":"surface gap","path":"/chart"}]);
    for (surface, shares_link) in [
        ("explore", true),
        ("agents", true),
        ("canvas", false),
        ("edge", false),
    ] {
        let mut responses = vec![http_response(
            "200 OK",
            &json!({"valid":true,"warnings":warnings}).to_string(),
        )];
        if shares_link {
            responses.push(http_response("200 OK", r#"{"shortLink":"accepted"}"#));
        }
        let (uri, requests) = start_sequence_server(responses).await;
        let server = setup(uri).await;
        let mut params = chart();
        params.0.surface = Some(surface.into());
        params.0.accept_warnings = true;
        let body = server
            .create_declarative_chart(caller("a"), params)
            .await
            .unwrap()
            .structured_content
            .unwrap();
        assert_eq!(body["delivered"], true);
        assert_eq!(body["warnings"], warnings);
        assert!(
            body["next_step"]
                .as_str()
                .unwrap()
                .contains("Disclose the accepted validation warnings to the user.")
        );
        if shares_link {
            assert_eq!(body["shortLink"], "accepted");
            assert!(body.get("spec").is_none());
        } else {
            assert_eq!(body["spec"], "version: 0");
            assert!(body.get("shortLink").is_none());
        }
        assert_eq!(
            finish_requests(requests).await.len(),
            if shares_link { 2 } else { 1 }
        );
    }
}

#[tokio::test]
async fn warning_opt_in_without_warnings_keeps_existing_delivery_guidance() {
    for (surface, shares_link) in [
        ("explore", true),
        ("agents", true),
        ("canvas", false),
        ("edge", false),
    ] {
        let mut responses = vec![http_response("200 OK", r#"{"valid":true}"#)];
        if shares_link {
            responses.push(http_response("200 OK", r#"{"shortLink":"clean"}"#));
        }
        let (uri, requests) = start_sequence_server(responses).await;
        let server = setup(uri).await;
        let mut params = chart();
        params.0.surface = Some(surface.into());
        params.0.accept_warnings = true;
        let body = server
            .create_declarative_chart(caller("a"), params)
            .await
            .unwrap()
            .structured_content
            .unwrap();
        assert_eq!(body["delivered"], true);
        assert!(body.get("warnings").is_none());
        assert_eq!(
            body["next_step"],
            if shares_link {
                "Present exploreUrl as a descriptive Markdown link. This is a saved chart view, not a named reusable exploration."
            } else {
                "The spec is validated. The client can load/paste it in the requested surface; no document or server file was created."
            }
        );
        assert_eq!(
            finish_requests(requests).await.len(),
            if shares_link { 2 } else { 1 }
        );
    }
}

#[tokio::test]
async fn unsupported_surface_check_does_not_claim_rendering_support() {
    let (uri, requests) = start_sequence_server(vec![http_response("200 OK", r#"{"valid":true,"warnings":[{"message":"other surface","path":"/chart","surfaces":["DECLARATIVE_SURFACE_EDGE"]}]}"#)]).await;
    let server = setup(uri).await;
    let mut params = chart();
    params.0.surface = Some("canvas".into());
    let body = server
        .create_declarative_chart(caller("a"), params)
        .await
        .unwrap()
        .structured_content
        .unwrap();
    assert_eq!(body["surfaceGapsChecked"], false);
    assert!(
        body["warning"]
            .as_str()
            .unwrap()
            .contains("only schema validity")
    );
    assert_eq!(finish_requests(requests).await.len(), 1);
}

#[tokio::test]
async fn invalid_spec_without_backend_details_still_has_an_actionable_issue() {
    let (uri, requests) =
        start_sequence_server(vec![http_response("200 OK", r#"{"valid":false}"#)]).await;
    let server = setup(uri).await;
    let body = server
        .create_declarative_chart(caller("a"), chart())
        .await
        .unwrap()
        .structured_content
        .unwrap();
    assert_eq!(body["valid"], false);
    assert!(!body["issues"].as_array().unwrap().is_empty());
    assert!(body.get("shortLink").is_none());
    assert_eq!(finish_requests(requests).await.len(), 1);
}

#[tokio::test]
async fn canvas_returns_the_spec_without_creating_a_document_or_link() {
    let (uri, requests) =
        start_sequence_server(vec![http_response("200 OK", r#"{"valid":true}"#)]).await;
    let server = setup(uri).await;
    let mut params = chart();
    params.0.surface = Some("canvas".into());
    let body = server
        .create_declarative_chart(caller("a"), params)
        .await
        .unwrap()
        .structured_content
        .unwrap();
    assert_eq!(body["delivered"], true);
    assert_eq!(body["spec"], "version: 0");
    assert!(body.get("shortLink").is_none());
    assert_eq!(finish_requests(requests).await.len(), 1);
}

#[tokio::test]
async fn missing_auth_fails_before_rest_and_permission_errors_are_not_retried() {
    let server = setup("http://127.0.0.1:9".into()).await;
    let error = server
        .create_declarative_chart(request_context(), chart())
        .await
        .unwrap_err();
    assert_eq!(error.data.unwrap()["reason"], "Unauthenticated");
    let (uri, stop, requests) = counted_response_server(http_response(
        "403 Forbidden",
        r#"{"code":7,"message":"denied"}"#,
    ))
    .await;
    let server = setup(uri).await;
    let error = server
        .create_declarative_chart(caller("a"), chart())
        .await
        .unwrap_err();
    assert_eq!(error.data.unwrap()["reason"], 403);
    let _ = stop.send(());
    assert_eq!(finish_requests(requests).await.len(), 1);
}

#[tokio::test]
async fn dns_errors_hide_internal_urls_and_diagnostics() {
    struct FailingDns;
    impl reqwest::dns::Resolve for FailingDns {
        fn resolve(&self, _: reqwest::dns::Name) -> reqwest::dns::Resolving {
            Box::pin(async {
                Err(
                    std::io::Error::new(std::io::ErrorKind::NotFound, "private DNS diagnostic")
                        .into(),
                )
            })
        }
    }
    let http = reqwest::Client::builder()
        .no_proxy()
        .dns_resolver(std::sync::Arc::new(FailingDns))
        .timeout(std::time::Duration::from_millis(250))
        .build()
        .unwrap();
    let raw = http
        .get("https://backend.private.svc.cluster.local:7627/schema")
        .send()
        .await
        .unwrap_err();
    let raw_debug = format!("{raw:?}");
    assert!(raw_debug.contains("backend.private.svc.cluster.local"));
    assert!(raw_debug.contains("private DNS diagnostic"));
    let error =
        request_failure(anyhow::Error::from(raw).context("schema request failed")).unwrap_err();
    let wire = serde_json::to_string(&error).unwrap();
    assert!(!wire.contains("backend.private"));
    assert!(!wire.contains("private DNS diagnostic"));
    assert!(!wire.contains("http://"));
    assert!(!wire.contains("https://"));
    let data = error.data.unwrap();
    assert_eq!(data["status"], "stopped");
    assert_eq!(data["reason"], "BackendError");
    assert!(data["guidance"].as_str().unwrap().contains("do not retry"));
}

#[tokio::test]
async fn connection_errors_from_the_schema_tool_are_sanitized() {
    let unused = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let uri = format!("http://{}", unused.local_addr().unwrap());
    drop(unused);
    let server = setup(uri.clone()).await;
    let error = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        server.get_chart_schema(caller("a"), Parameters(SchemaParams { pointer: None })),
    )
    .await
    .unwrap()
    .unwrap_err();
    let wire = serde_json::to_string(&error).unwrap();
    assert!(!wire.contains(&uri));
    assert!(!wire.contains("127.0.0.1"));
    assert_eq!(error.data.as_ref().unwrap()["status"], "stopped");
    assert_eq!(error.data.unwrap()["reason"], "BackendError");
}

#[tokio::test]
async fn chart_rate_limits_and_server_errors_stop_without_exposing_backend_details() {
    for (status, code) in [
        ("429 Too Many Requests", 429),
        ("500 Internal Server Error", 500),
    ] {
        for operation in ["schema", "validation", "share_link"] {
            let failure = http_response(
                status,
                r#"{"message":"private diagnostic at http://backend.private.svc.cluster.local:7627"}"#,
            );
            let mut responses = Vec::new();
            if operation == "share_link" {
                responses.push(http_response("200 OK", r#"{"valid":true}"#));
            }
            responses.push(failure);
            let (uri, requests) = start_sequence_server(responses).await;
            let server = setup(uri).await;
            let error = if operation == "schema" {
                server
                    .get_chart_schema(caller("a"), Parameters(SchemaParams { pointer: None }))
                    .await
            } else {
                server.create_declarative_chart(caller("a"), chart()).await
            }
            .unwrap_err();
            let wire = serde_json::to_string(&error).unwrap();
            assert!(!wire.contains("backend.private"), "{operation}: {wire}");
            assert!(!wire.contains("private diagnostic"), "{operation}: {wire}");
            let data = error.data.unwrap();
            assert_eq!(data["status"], "stopped");
            assert_eq!(data["reason"], code);
            assert!(data["guidance"].as_str().unwrap().contains("do not retry"));
            assert_eq!(
                finish_requests(requests).await.len(),
                if operation == "share_link" { 2 } else { 1 }
            );
        }
    }
}

#[test]
fn rejects_pod_output_paths() {
    assert!(
        serde_json::from_value::<ChartParams>(
            json!({"spec":"version: 0","output":"/tmp/chart.yaml"})
        )
        .is_err()
    );
}

#[tokio::test]
async fn chart_routes_require_explicit_rest_configuration() {
    let (client, _server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;
    let server = SiftMcpHttpServer::new(
        SimpleGrpcChannelProvider::new(channel),
        "https://app.invalid".into(),
        None,
        FeatureFlags::default(),
    );
    assert!(server.get_tool("get_chart_schema").is_none());
    assert!(server.get_tool("create_declarative_chart").is_none());
    let configured = setup("http://127.0.0.1:9".into()).await;
    assert!(configured.get_tool("get_chart_schema").is_some());
    assert!(configured.get_tool("create_declarative_chart").is_some());
}

#[tokio::test]
async fn chart_discovery_uses_the_cli_read_only_policy_exception() {
    let server = setup("http://127.0.0.1:9".into()).await;
    let listed = server.list_tools(None, request_context()).await.unwrap();
    let schema = listed
        .tools
        .iter()
        .find(|tool| tool.name == "get_chart_schema")
        .unwrap();
    assert_eq!(
        schema.annotations.as_ref().unwrap().read_only_hint,
        Some(true)
    );

    let create = listed
        .tools
        .iter()
        .find(|tool| tool.name == "create_declarative_chart")
        .unwrap();
    let annotations = create.annotations.as_ref().unwrap();
    assert_eq!(annotations.read_only_hint, Some(true));
    assert_eq!(annotations.destructive_hint, Some(false));
    assert_eq!(annotations.idempotent_hint, Some(true));
}

#[tokio::test]
async fn schema_returns_full_json_or_rejects_an_unknown_pointer() {
    for pointer in [None, Some("/missing".to_string())] {
        let (uri, requests) = start_sequence_server(vec![http_response(
            "200 OK",
            r#"{"$defs":{},"title":"schema"}"#,
        )])
        .await;
        let server = setup(uri).await;
        let result = server
            .get_chart_schema(
                caller("a"),
                Parameters(SchemaParams {
                    pointer: pointer.clone(),
                }),
            )
            .await;
        if pointer.is_some() {
            assert_eq!(
                result.unwrap_err().code,
                rmcp::model::ErrorCode::INVALID_PARAMS
            );
        } else {
            let body = result.unwrap().structured_content.unwrap();
            assert_eq!(body["schema"]["title"], "schema");
            assert_eq!(body["pointer"], "");
        }
        assert_eq!(finish_requests(requests).await.len(), 1);
    }
}

#[tokio::test]
async fn malformed_pointer_and_missing_schema_auth_fail_before_rest() {
    let server = setup("http://127.0.0.1:9".into()).await;
    for pointer in ["properties", "#/properties"] {
        let error = server
            .get_chart_schema(
                caller("a"),
                Parameters(SchemaParams {
                    pointer: Some(pointer.into()),
                }),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, rmcp::model::ErrorCode::INVALID_PARAMS);
        assert!(error.message.contains("drop the leading #"));
    }
    let error = server
        .get_chart_schema(
            request_context(),
            Parameters(SchemaParams { pointer: None }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.data.unwrap()["reason"], "Unauthenticated");
}

#[tokio::test]
async fn schema_errors_do_not_report_an_invalid_chart_spec() {
    for (status, body, stopped) in [
        (
            "404 Not Found",
            r#"{"code":5,"message":"schema not deployed"}"#,
            true,
        ),
        (
            "400 Bad Request",
            r#"{"code":3,"message":"schema not available"}"#,
            false,
        ),
    ] {
        let (uri, requests) = start_sequence_server(vec![http_response(status, body)]).await;
        let server = setup(uri).await;
        let error = server
            .get_chart_schema(caller("a"), Parameters(SchemaParams { pointer: None }))
            .await
            .unwrap_err();
        assert!(!error.message.contains("Fix the reported specification"));
        if stopped {
            let data = error.data.unwrap();
            assert_eq!(data["status"], "stopped");
            assert_eq!(data["reason"], 404);
            assert!(
                data["guidance"]
                    .as_str()
                    .unwrap()
                    .contains("deployment support")
            );
        }
        assert_eq!(finish_requests(requests).await.len(), 1);
    }
}

#[tokio::test]
async fn validation_invalid_argument_reports_invalid_spec_but_share_link_failure_is_an_error() {
    let invalid = || http_response("400 Bad Request", r#"{"code":3,"message":"invalid chart"}"#);
    let (uri, requests) = start_sequence_server(vec![invalid()]).await;
    let server = setup(uri).await;
    let body = server
        .create_declarative_chart(caller("a"), chart())
        .await
        .unwrap()
        .structured_content
        .unwrap();
    assert_eq!(body["valid"], false);
    assert_eq!(body["reason"], "invalid_spec");
    assert_eq!(finish_requests(requests).await.len(), 1);

    let (uri, requests) = start_sequence_server(vec![
        http_response("200 OK", r#"{"valid":true}"#),
        invalid(),
    ])
    .await;
    let server = setup(uri).await;
    let error = server
        .create_declarative_chart(caller("a"), chart())
        .await
        .unwrap_err();
    assert!(error.message.contains("invalid chart"));
    assert_eq!(finish_requests(requests).await.len(), 2);
}

#[tokio::test]
async fn caller_bearer_parser_rejects_invalid_headers_and_accepts_case_and_spacing() {
    let server = setup("http://127.0.0.1:9".into()).await;
    for header in ["", "Basic token", "Bearer", "Bearer token extra"] {
        let error = server
            .get_chart_schema(
                authorization(header),
                Parameters(SchemaParams { pointer: None }),
            )
            .await
            .unwrap_err();
        assert_eq!(error.data.unwrap()["reason"], "Unauthenticated");
    }
    let (uri, requests) =
        start_sequence_server(vec![http_response("200 OK", r#"{"$defs":{}}"#)]).await;
    let server = setup(uri).await;
    server
        .get_chart_schema(
            authorization("bEaReR   token"),
            Parameters(SchemaParams { pointer: None }),
        )
        .await
        .unwrap();
    let requests = finish_requests(requests).await;
    assert!(String::from_utf8_lossy(&requests[0]).contains("authorization: Bearer token"));
}

#[tokio::test]
async fn blank_surface_uses_explore_but_unknown_surface_is_rejected() {
    let (uri, requests) = start_sequence_server(vec![
        http_response("200 OK", r#"{"valid":true}"#),
        http_response("200 OK", r#"{"shortLink":"blank-default"}"#),
    ])
    .await;
    let server = setup(uri).await;
    let mut params = chart();
    params.0.surface = Some("  ".into());
    let body = server
        .create_declarative_chart(caller("a"), params)
        .await
        .unwrap()
        .structured_content
        .unwrap();
    assert_eq!(body["surface"], "explore");
    assert_eq!(body["shortLink"], "blank-default");
    assert_eq!(finish_requests(requests).await.len(), 2);
    let mut params = chart();
    params.0.surface = Some("unknown".into());
    assert_eq!(
        server
            .create_declarative_chart(caller("a"), params)
            .await
            .unwrap_err()
            .code,
        rmcp::model::ErrorCode::INVALID_PARAMS
    );
}

// Keep serving the same response until the operation finishes, so an extra call would be counted
// rather than failing only because the canned response/listener was exhausted.
async fn counted_response_server(
    response: Vec<u8>,
) -> (
    String,
    tokio::sync::oneshot::Sender<()>,
    tokio::task::JoinHandle<Vec<Vec<u8>>>,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, mut stopped) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        let mut requests = Vec::new();
        loop {
            let (mut stream, _) = tokio::select! {
                _ = &mut stopped => break,
                result = listener.accept() => result.unwrap(),
            };
            let request = tokio::time::timeout(std::time::Duration::from_secs(2), async {
                let mut request = Vec::new();
                loop {
                    let mut buffer = [0; 1024];
                    let count = stream.read(&mut buffer).await.unwrap();
                    assert!(count > 0, "client closed before complete request");
                    request.extend_from_slice(&buffer[..count]);
                    if let Some(end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..end]);
                        let length = headers
                            .lines()
                            .find_map(|line| {
                                let (name, value) = line.split_once(':')?;
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            break request;
                        }
                    }
                }
            })
            .await
            .expect("client did not complete request");
            requests.push(request);
            stream.write_all(&response).await.unwrap();
        }
        requests
    });
    (format!("http://{address}"), stop, task)
}

#[tokio::test]
async fn validation_failed_precondition_is_not_relabelled_as_invalid_spec() {
    let (uri, requests) = start_sequence_server(vec![http_response(
        "400 Bad Request",
        r#"{"code":9,"message":"backend not ready"}"#,
    )])
    .await;
    let server = setup(uri).await;
    let error = server
        .create_declarative_chart(caller("a"), chart())
        .await
        .unwrap_err();
    assert!(error.message.contains("backend not ready"));
    assert_eq!(finish_requests(requests).await.len(), 1);
}

#[tokio::test]
async fn missing_app_uri_rejects_link_surfaces_before_any_rest_connection() {
    for surface in ["explore", "agents"] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let server = setup_with_app_uri(
            format!("http://{}", listener.local_addr().unwrap()),
            String::new(),
        )
        .await;
        let mut params = chart();
        params.0.surface = Some(surface.into());
        let error = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            server.create_declarative_chart(caller("a"), params),
        )
        .await
        .expect("missing app_uri should fail before waiting for REST")
        .unwrap_err();
        assert_eq!(error.code, rmcp::model::ErrorCode::INVALID_PARAMS);
        assert!(error.message.contains("app_uri"));
        assert!(
            matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
        );
    }
}

#[tokio::test]
async fn backend_validation_issues_are_preserved_without_a_share_link_request() {
    let issues = json!([
        {"path":"/charts/a/type","message":"unknown chart type"},
        {"path":"","message":"root issue"},
    ]);
    let response = http_response(
        "200 OK",
        &json!({"valid":false,"errors":issues}).to_string(),
    );
    let (uri, stop, requests) = counted_response_server(response).await;
    let server = setup(uri).await;
    let body = server
        .create_declarative_chart(caller("a"), chart())
        .await
        .unwrap()
        .structured_content
        .unwrap();
    assert_eq!(body["valid"], false);
    assert_eq!(body["reason"], "invalid_spec");
    assert_eq!(body["issues"], issues);
    assert!(body.get("shortLink").is_none());
    assert!(body.get("exploreUrl").is_none());
    let _ = stop.send(());
    let requests = finish_requests(requests).await;
    assert_eq!(requests.len(), 1);
    assert!(
        String::from_utf8_lossy(&requests[0]).starts_with("POST /api/v1/declarative:validate ")
    );
}
