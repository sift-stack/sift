use crate::test_util::{
    grpc::memory_grpc_channel, mock::annotations::v1::MockAnnotationServiceImpl,
};
use rmcp::{handler::server::wrapper::Parameters, model::ErrorCode};
use serde_json::{Value, json};
use sift_rs::annotations::v1::{
    Annotation, CreateAnnotationResponse, annotation_service_server::AnnotationServiceServer,
};
use tonic::{Response, Status, transport::Server};

use crate::{
    server::{SiftMcpCore, SiftMcpLocalServer},
    tool::common::test_support::structured,
};

async fn server(
    mock: MockAnnotationServiceImpl,
    allow_create: bool,
) -> (SiftMcpCore, tokio::task::JoinHandle<()>) {
    let (client, incoming) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;
    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(AnnotationServiceServer::new(mock))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(incoming)))
            .await
            .unwrap();
    });
    (
        SiftMcpCore::new(
            crate::SimpleGrpcChannelProvider::shared(channel),
            "https://app.test.local".into(),
            allow_create,
            false,
        ),
        handle,
    )
}

/// A local server with no backend, for a tool that only the local server has. Use it for a
/// check that fails or returns before any RPC.
async fn local_server(allow_create: bool) -> SiftMcpLocalServer {
    let (client, _incoming) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;
    SiftMcpLocalServer::new(
        channel,
        "https://app.test.local".into(),
        allow_create,
        false,
    )
}

fn annotation(name: &str) -> Value {
    json!({"name": name, "start_time_unix_nanos": 1_000_000_000_i64,
        "end_time_unix_nanos": 2_000_000_000_i64, "annotation_type": "data_review"})
}

fn params(items: Value) -> crate::tool::core::annotations::CreateAnnotationParams {
    serde_json::from_value(
        json!({"items": items, "run_id": "run-1", "organization_id": "org-1",
            "selected_indices": (0..items.as_array().unwrap().len()).collect::<Vec<_>>() }),
    )
    .unwrap()
}

#[tokio::test]
async fn every_create_is_gated_before_parsing_or_rpc() {
    let (server, handle) = server(MockAnnotationServiceImpl::new(), false).await;
    let local = local_server(false).await;
    macro_rules! check {
        ($method:ident) => {
            check!(server, $method)
        };
        ($server:ident, $method:ident) => {{
            let params = serde_json::from_value(json!({"items": []})).unwrap();
            let error = $server.$method(crate::test_util::request_context(), Parameters(params)).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::INVALID_REQUEST, stringify!($method));
            assert!(error.message.contains("--allow-create"));
        }};
    }
    check!(create_annotation);
    check!(create_rule);
    check!(create_calculated_channel);
    check!(create_user_defined_function);
    check!(create_report);
    check!(create_report_template);
    check!(create_test_report);
    check!(local, create_artifact);
    handle.abort();
}

#[tokio::test]
async fn every_create_rejects_empty_items_before_rpc() {
    let (server, handle) = server(MockAnnotationServiceImpl::new(), true).await;
    let local = local_server(true).await;
    macro_rules! check {
        ($method:ident) => {
            check!(server, $method)
        };
        ($server:ident, $method:ident) => {{
            let params = serde_json::from_value(json!({"items": []})).unwrap();
            let error = $server.$method(crate::test_util::request_context(), Parameters(params)).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::INVALID_PARAMS, stringify!($method));
        }};
    }
    check!(create_annotation);
    check!(create_rule);
    check!(create_calculated_channel);
    check!(create_user_defined_function);
    check!(create_report);
    check!(create_report_template);
    check!(create_test_report);
    check!(local, create_artifact);
    handle.abort();
}

#[tokio::test]
async fn twenty_annotations_preserve_shared_run_and_org_on_every_rpc() {
    let mut mock = MockAnnotationServiceImpl::new();
    mock.expect_create_annotation()
        .times(20)
        .withf(|request| {
            let request = request.get_ref();
            request.run_id.as_deref() == Some("run-1") && request.organization_id == "org-1"
        })
        .returning(|request| {
            Ok(Response::new(CreateAnnotationResponse {
                annotation: Some(Annotation {
                    annotation_id: format!("id-{}", request.get_ref().name),
                    name: request.get_ref().name.clone(),
                    ..Default::default()
                }),
            }))
        });
    let (server, handle) = server(mock, true).await;
    let items = Value::Array((0..20).map(|i| annotation(&format!("range-{i}"))).collect());
    let result = server
        .create_annotation(
            crate::test_util::request_context(),
            Parameters(params(items)),
        )
        .await
        .unwrap();
    assert_eq!(result.is_error, Some(false));
    let body = structured(result);
    assert_eq!(body["created_count"], 20);
    assert_eq!(body["successes"][19]["index"], 19);
    assert_eq!(
        body["successes"][0]["result"]["annotation_url"],
        "https://app.test.local/annotation/id-range-0"
    );
    assert_eq!(body["failures"], json!([]));
    handle.abort();
}

#[tokio::test]
async fn annotation_item_failure_does_not_block_other_items() {
    let mut mock = MockAnnotationServiceImpl::new();
    mock.expect_create_annotation()
        .times(3)
        .returning(|request| {
            if request.get_ref().name == "bad" {
                return Err(Status::invalid_argument("bad item"));
            }
            Ok(Response::new(CreateAnnotationResponse {
                annotation: Some(Annotation {
                    annotation_id: request.get_ref().name.clone(),
                    ..Default::default()
                }),
            }))
        });
    let (server, handle) = server(mock, true).await;
    let result = server
        .create_annotation(
            crate::test_util::request_context(),
            Parameters(params(json!([
                annotation("good"),
                annotation("bad"),
                annotation("also-good")
            ]))),
        )
        .await
        .unwrap();
    assert_eq!(result.is_error, Some(true));
    let body = structured(result);
    assert_eq!(body["created_count"], 2);
    assert_eq!(body["failures"][0]["index"], 1);
    assert_eq!(body["successes"][1]["index"], 2);
    assert_eq!(body["not_attempted"], json!([]));
    handle.abort();
}

#[tokio::test]
async fn annotation_backend_failure_is_not_retried_and_stops_later_items() {
    let mut mock = MockAnnotationServiceImpl::new();
    mock.expect_create_annotation()
        .times(1)
        .returning(|_| Err(Status::unavailable("lost response")));
    let (server, handle) = server(mock, true).await;
    let body = structured(
        server
            .create_annotation(
                crate::test_util::request_context(),
                Parameters(params(json!([
                    annotation("first"),
                    annotation("second"),
                    annotation("third")
                ]))),
            )
            .await
            .unwrap(),
    );
    assert_eq!(body["created_count"], 0);
    assert_eq!(body["not_attempted"], json!([1, 2]));
    assert_eq!(body["failures"][0]["outcome_unknown"], true);
    handle.abort();
}

#[tokio::test]
async fn annotation_association_mistakes_reject_whole_batch_without_writes() {
    let (server, handle) = server(MockAnnotationServiceImpl::new(), true).await;
    let mut item = annotation("bad");
    item["run_id"] = json!("different-run");
    assert_eq!(
        server
            .create_annotation(
                crate::test_util::request_context(),
                Parameters(params(json!([annotation("valid"), item])))
            )
            .await
            .unwrap_err()
            .code,
        ErrorCode::INVALID_PARAMS
    );
    let mut item = annotation("typo");
    item["runId"] = json!("run-1");
    assert_eq!(
        server
            .create_annotation(
                crate::test_util::request_context(),
                Parameters(params(json!([item])))
            )
            .await
            .unwrap_err()
            .code,
        ErrorCode::INVALID_PARAMS
    );
    let params = serde_json::from_value(json!({"items": [annotation("no association")]})).unwrap();
    assert_eq!(
        server
            .create_annotation(crate::test_util::request_context(), Parameters(params))
            .await
            .unwrap_err()
            .code,
        ErrorCode::INVALID_PARAMS
    );
    handle.abort();
}

#[tokio::test]
async fn rule_batch_rejects_update_identifiers_before_writing() {
    let (server, handle) = server(MockAnnotationServiceImpl::new(), true).await;
    let params = serde_json::from_value(json!({"items": [
        {"rule_json": json!({"name":"new", "description":"", "conditions":[{"expression":{},"actions":[]}]}).to_string()},
        {"rule_json": json!({"rule_id":"existing", "name":"do not edit", "description":"", "conditions":[{"expression":{},"actions":[]}]}).to_string()}
    ]})).unwrap();
    let error = server
        .create_rule(crate::test_util::request_context(), Parameters(params))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::INVALID_PARAMS);
    assert!(error.message.contains("item 1"), "{}", error.message);
    assert!(error.message.contains("only creates"), "{}", error.message);
    handle.abort();
}

#[tokio::test]
async fn selected_annotations_preserve_shared_associations_without_creating_the_rejected_item() {
    let mut mock = MockAnnotationServiceImpl::new();
    mock.expect_create_annotation()
        .times(2)
        .withf(|request| {
            let request = request.get_ref();
            request.name != "second"
                && request.run_id.as_deref() == Some("run-1")
                && request.organization_id == "org-1"
        })
        .returning(|request| {
            Ok(Response::new(CreateAnnotationResponse {
                annotation: Some(Annotation {
                    annotation_id: request.get_ref().name.clone(),
                    ..Default::default()
                }),
            }))
        });
    let (server, handle) = server(mock, true).await;
    let items = json!([
        annotation("first"),
        annotation("second"),
        annotation("third")
    ]);
    let params = serde_json::from_value(json!({"items": items,
        "run_id":"run-1", "organization_id":"org-1", "selected_indices":[0,2]}))
    .unwrap();
    let body = structured(
        server
            .create_annotation(crate::test_util::request_context(), Parameters(params))
            .await
            .unwrap(),
    );
    assert_eq!(body["created_count"], 2);
    assert_eq!(body["not_selected"], json!([1]));
    assert_eq!(body["successes"][1]["index"], 2);
    handle.abort();
}

#[tokio::test]
async fn selecting_two_rules_issues_exactly_two_create_rpcs_and_never_the_rejected_rule() {
    use crate::test_util::mock::rules::v1::MockRuleServiceImpl;
    use sift_rs::rules::v1::{CreateRuleResponse, rule_service_server::RuleServiceServer};
    let mut mock = MockRuleServiceImpl::new();
    mock.expect_create_rule()
        .times(2)
        .withf(|request| {
            request
                .get_ref()
                .update
                .as_ref()
                .is_some_and(|rule| rule.name != "second")
        })
        .returning(|request| {
            Ok(Response::new(CreateRuleResponse {
                rule_id: request.get_ref().update.as_ref().unwrap().name.clone(),
            }))
        });
    let (client, incoming) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;
    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(RuleServiceServer::new(mock))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(incoming)))
            .await
            .unwrap();
    });
    let server = SiftMcpCore::new(
        crate::SimpleGrpcChannelProvider::shared(channel),
        "https://app.test.local".into(),
        true,
        false,
    );
    let items = ["first", "second", "third"]
        .map(|name| json!({"rule_json":json!({"name":name,"description":"","conditions":[{"expression":{},"actions":[]}]}).to_string()}));
    let params = serde_json::from_value(json!({"items": items, "selected_indices":[0,2]})).unwrap();
    let response = server
        .create_rule(crate::test_util::request_context(), Parameters(params))
        .await
        .unwrap();
    let body = structured(response.clone());
    assert_eq!(body["created_count"], 2);
    assert_eq!(body["successes"][0]["result"]["rule_id"], "first");
    assert_eq!(body["successes"][1]["index"], 2);
    assert_eq!(body["successes"][1]["result"]["rule_id"], "third");
    assert_eq!(body["not_selected"], json!([1]));
    assert!(
        serde_json::to_string(&response.content)
            .unwrap()
            .contains("not_selected")
    );
    handle.abort();
}

#[tokio::test]
async fn a_chat_host_must_supply_a_selection_and_an_empty_selection_writes_nothing() {
    let (server, handle) = server(MockAnnotationServiceImpl::new(), true).await;
    let server = server.with_require_selection(true);
    let local = local_server(true).await.with_require_selection(true);
    macro_rules! check {
        ($method:ident, $item:expr) => {
            check!(server, $method, $item)
        };
        ($server:ident, $method:ident, $item:expr) => {{
            let mut input = json!({"items": [$item]});
            if stringify!($method) == "create_annotation" { input["run_id"] = json!("run-1"); }
            let params = serde_json::from_value(input.clone()).unwrap();
            let error = $server.$method(crate::test_util::request_context(), Parameters(params)).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::INVALID_PARAMS);
            assert!(error.message.contains("selected_indices"), "{}", error.message);
            input["selected_indices"] = json!([]);
            let params = serde_json::from_value(input).unwrap();
            let body = structured($server.$method(crate::test_util::request_context(), Parameters(params)).await.unwrap());
            assert_eq!(body["created_count"], 0, stringify!($method));
            assert_eq!(body["not_selected"], json!([0]), stringify!($method));
        }};
    }
    check!(create_annotation, annotation("first"));
    check!(
        create_rule,
        json!({"rule_json":json!({"conditions":[{"expression":{},"actions":[]}]}).to_string()})
    );
    check!(
        create_calculated_channel,
        json!({"name":"channel", "expression":"1", "expression_channel_references_json":"[]"})
    );
    check!(
        create_user_defined_function,
        json!({"name":"function", "expression":"1", "function_inputs_json":"[]"})
    );
    check!(create_report, json!({"name":"report", "run_id":"run-1"}));
    check!(create_report_template, json!({"name":"template"}));
    check!(create_test_report, json!({"report_json":"{}"}));
    check!(local, create_artifact, json!({"title":"artifact"}));
    handle.abort();
}

#[tokio::test]
async fn without_a_chat_host_a_missing_selection_creates_every_item() {
    let mut mock = MockAnnotationServiceImpl::new();
    mock.expect_create_annotation()
        .times(1)
        .returning(|request| {
            Ok(Response::new(CreateAnnotationResponse {
                annotation: Some(Annotation {
                    annotation_id: request.get_ref().name.clone(),
                    ..Default::default()
                }),
            }))
        });
    let (server, handle) = server(mock, true).await;
    let params =
        serde_json::from_value(json!({"items": [annotation("only")], "run_id": "run-1"})).unwrap();
    let body = structured(
        server
            .create_annotation(crate::test_util::request_context(), Parameters(params))
            .await
            .unwrap(),
    );
    assert_eq!(body["created_count"], 1);
    assert_eq!(
        body["successes"][0]["result"]["annotation_url"],
        "https://app.test.local/annotation/only"
    );
    handle.abort();
}

#[test]
fn every_create_tool_takes_items_and_has_no_plural_twin() {
    let routers = [
        (
            SiftMcpCore::annotations_router().list_all(),
            "create_annotation",
        ),
        (SiftMcpCore::rules_router().list_all(), "create_rule"),
        (
            SiftMcpCore::calculated_channels_router().list_all(),
            "create_calculated_channel",
        ),
        (
            SiftMcpCore::user_defined_functions_router().list_all(),
            "create_user_defined_function",
        ),
        (SiftMcpCore::reports_router().list_all(), "create_report"),
        (
            SiftMcpCore::report_templates_router().list_all(),
            "create_report_template",
        ),
        (
            SiftMcpCore::test_reports_router().list_all(),
            "create_test_report",
        ),
        (
            SiftMcpLocalServer::artifacts_router().list_all(),
            "create_artifact",
        ),
    ];
    for (tools, name) in routers {
        assert!(
            !tools.iter().any(|tool| tool.name == format!("{name}s")),
            "{name}s"
        );
        let tool = tools.into_iter().find(|tool| tool.name == name).unwrap();
        let properties = &tool.input_schema["properties"];
        assert!(properties.get("selected_indices").is_some(), "{name}");
        assert_eq!(properties["items"]["type"], "array", "{name}");
        assert_eq!(properties["items"]["maxItems"], 100, "{name}");
        let annotations = tool.annotations.unwrap();
        assert_eq!(annotations.read_only_hint, Some(false), "{name}");
        assert_eq!(annotations.destructive_hint, Some(false), "{name}");
        assert_eq!(annotations.idempotent_hint, Some(false), "{name}");
        assert!(
            crate::client_event::event_for_tool(name).is_some(),
            "{name}"
        );
    }
}
