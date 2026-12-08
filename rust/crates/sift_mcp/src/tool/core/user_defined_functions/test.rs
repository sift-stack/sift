use crate::test_util::{
    grpc::memory_grpc_channel, mock::user_defined_functions::v1::MockUserDefinedFunctionServiceImpl,
};
use rmcp::{handler::server::wrapper::Parameters, model::ErrorCode};
use sift_rs::{
    common::r#type::v1::{FunctionDataType, FunctionInput, UserDefinedFunction},
    user_defined_functions::v1::{
        CreateUserDefinedFunctionResponse, GetUserDefinedFunctionResponse,
        ListUserDefinedFunctionVersionsResponse, ListUserDefinedFunctionsResponse,
        UpdateUserDefinedFunctionResponse,
        user_defined_function_service_server::UserDefinedFunctionServiceServer,
    },
};
use tokio::task::JoinHandle;
use tonic::{Response, Status, transport::Server};

use crate::{
    server::SiftMcpCore,
    tool::{
        common::test_support::{list_params, list_params_with_fields, structured},
        core::user_defined_functions::{
            ArchiveUserDefinedFunctionItem, CreateUserDefinedFunctionItem,
            UpdateUserDefinedFunctionItem, UserDefinedFunctionVersionListParams,
        },
    },
};

async fn server_with_mock(
    mock: MockUserDefinedFunctionServiceImpl,
    allow_create: bool,
    allow_destructive: bool,
) -> (SiftMcpCore, JoinHandle<()>) {
    let (client, server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;

    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(UserDefinedFunctionServiceServer::new(mock))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(server)))
            .await
            .unwrap();
    });

    (
        SiftMcpCore::new(
            crate::SimpleGrpcChannelProvider::shared(channel),
            String::from("https://app.test.local"),
            allow_create,
            allow_destructive,
        ),
        handle,
    )
}

fn numeric_input(identifier: &str) -> FunctionInput {
    FunctionInput {
        identifier: identifier.into(),
        data_type: FunctionDataType::Numeric.into(),
        constant: false,
    }
}

fn version_list_params(
    user_defined_function_id: Option<&str>,
    name: Option<&str>,
) -> Parameters<UserDefinedFunctionVersionListParams> {
    Parameters(UserDefinedFunctionVersionListParams {
        user_defined_function_id: user_defined_function_id.map(str::to_string),
        name: name.map(str::to_string),
        filter: String::new(),
        order_by: None,
        limit: None,
        fields: None,
    })
}

fn create_params(function_inputs_json: &str) -> Parameters<CreateUserDefinedFunctionItem> {
    Parameters(CreateUserDefinedFunctionItem {
        name: "rms".into(),
        expression: "sqrt(mean($x * $x))".into(),
        function_inputs_json: function_inputs_json.into(),
        description: None,
        user_notes: None,
        metadata: None,
    })
}

mod bulk {
    use super::*;
    use serde_json::{Value, json};

    const TOOLS: [&str; 3] = ["update", "archive", "unarchive"];

    async fn call(server: &SiftMcpCore, tool: &str, value: Value) -> crate::error::McpResult {
        match tool {
            "update" => {
                server
                    .update_user_defined_function(
                        crate::test_util::request_context(),
                        Parameters(serde_json::from_value(value).unwrap()),
                    )
                    .await
            }
            "archive" => {
                server
                    .archive_user_defined_function(
                        crate::test_util::request_context(),
                        Parameters(serde_json::from_value(value).unwrap()),
                    )
                    .await
            }
            _ => {
                server
                    .unarchive_user_defined_function(
                        crate::test_util::request_context(),
                        Parameters(serde_json::from_value(value).unwrap()),
                    )
                    .await
            }
        }
    }

    fn item(id: &str, tool: &str) -> Value {
        if tool == "update" {
            json!({"user_defined_function_id": id, "description": "updated"})
        } else {
            json!({"user_defined_function_id": id})
        }
    }

    fn mock_reads(mock: &mut MockUserDefinedFunctionServiceImpl) {
        mock.expect_get_user_defined_function().returning(|req| {
            let id = req.into_inner().user_defined_function_id;
            Ok(Response::new(GetUserDefinedFunctionResponse {
                user_defined_function: if id == "missing" {
                    None
                } else {
                    Some(UserDefinedFunction {
                        user_defined_function_id: id,
                        name: "function".into(),
                        ..Default::default()
                    })
                },
            }))
        });
    }

    #[tokio::test]
    async fn already_archived_or_unarchived_are_successes() {
        for tool in ["archive", "unarchive"] {
            let mut mock = MockUserDefinedFunctionServiceImpl::new();
            let is_archived = tool == "archive";
            mock.expect_get_user_defined_function()
                .times(1)
                .returning(move |_| {
                    Ok(Response::new(GetUserDefinedFunctionResponse {
                        user_defined_function: Some(UserDefinedFunction {
                            user_defined_function_id: "same".into(),
                            is_archived,
                            ..Default::default()
                        }),
                    }))
                });
            mock.expect_update_user_defined_function()
                .times(1)
                .returning(|req| {
                    Ok(Response::new(UpdateUserDefinedFunctionResponse {
                        user_defined_function: req.into_inner().user_defined_function,
                    }))
                });
            let (server, handle) = server_with_mock(mock, true, true).await;
            let result = call(&server, tool, json!({"items": [item("same", tool)]}))
                .await
                .unwrap();
            assert!(!result.is_error.unwrap_or(false));
            assert_eq!(structured(result)["successes"].as_array().unwrap().len(), 1);
            handle.abort();
        }
    }

    #[tokio::test]
    async fn selected_subset_writes_only_selected_items() {
        for tool in TOOLS {
            let mut mock = MockUserDefinedFunctionServiceImpl::new();
            mock_reads(&mut mock);
            mock.expect_update_user_defined_function()
                .times(1)
                .withf(|req| {
                    req.get_ref()
                        .user_defined_function
                        .as_ref()
                        .unwrap()
                        .user_defined_function_id
                        == "selected"
                })
                .returning(|req| {
                    Ok(Response::new(UpdateUserDefinedFunctionResponse {
                        user_defined_function: req.into_inner().user_defined_function,
                    }))
                });
            let (server, handle) = server_with_mock(mock, true, true).await;
            let body = structured(call(&server, tool, json!({"items": [item("skip", tool), item("selected", tool)], "selected_indices": [1]})).await.unwrap());
            assert_eq!(body["successes"][0]["index"], 1);
            assert_eq!(body["not_selected"], json!([0]));
            handle.abort();
        }
    }

    #[tokio::test]
    async fn not_found_continues_and_unavailable_stops_tail() {
        for tool in TOOLS {
            let mut mock = MockUserDefinedFunctionServiceImpl::new();
            mock_reads(&mut mock);
            mock.expect_update_user_defined_function().returning(|req| {
                let function = req.into_inner().user_defined_function.unwrap();
                match function.user_defined_function_id.as_str() {
                    "missing" => Err(Status::not_found("missing function")),
                    "down" => Err(Status::unavailable("backend down")),
                    "never" => panic!("tail must not run"),
                    _ => Ok(Response::new(UpdateUserDefinedFunctionResponse {
                        user_defined_function: Some(function),
                    })),
                }
            });
            let (server, handle) = server_with_mock(mock, true, true).await;
            let body = structured(call(&server, tool, json!({"items": [item("missing", tool), item("ok", tool), item("down", tool), item("never", tool)]})).await.unwrap());
            assert_eq!(body["successes"][0]["index"], 1);
            assert_eq!(
                body["failures"][0]["error"]["code"],
                ErrorCode::RESOURCE_NOT_FOUND.0
            );
            assert_eq!(body["failures"][1]["index"], 2);
            assert_eq!(body["not_attempted"], json!([3]));
            handle.abort();
        }
    }

    #[tokio::test]
    async fn invalid_duplicate_and_missing_chat_mask_fail_before_rpc() {
        for tool in TOOLS {
            let (server, handle) =
                server_with_mock(MockUserDefinedFunctionServiceImpl::new(), true, true).await;
            let server = server.with_require_selection(true);
            for items in [
                json!([item("a", tool), item("a", tool)]),
                json!([item("a", tool), item(" ", tool)]),
                json!([{"user_defined_function_id": "b", "unknown": true}]),
            ] {
                let error = call(
                    &server,
                    tool,
                    json!({"items": items, "selected_indices": [0]}),
                )
                .await
                .unwrap_err();
                assert_eq!(error.code, ErrorCode::INVALID_PARAMS);
            }
            let error = call(&server, tool, json!({"items": [item("a", tool)]}))
                .await
                .unwrap_err();
            assert!(error.message.contains("nothing was written"));
            handle.abort();
        }
    }
}

fn update_params(
    name: Option<&str>,
    description: Option<&str>,
    function_inputs_json: Option<&str>,
) -> Parameters<super::BulkItems<UpdateUserDefinedFunctionItem>> {
    Parameters(
        serde_json::from_value(serde_json::json!({"items": [{
            "user_defined_function_id": "f1", "name": name, "description": description,
            "function_inputs_json": function_inputs_json,
        }]}))
        .unwrap(),
    )
}

fn archive_params(id: &str) -> Parameters<super::BulkItems<ArchiveUserDefinedFunctionItem>> {
    Parameters(
        serde_json::from_value(serde_json::json!({"items": [{
            "user_defined_function_id": id,
        }]}))
        .unwrap(),
    )
}

fn expect_current_udf(mock: &mut MockUserDefinedFunctionServiceImpl, id: &str) {
    let id = id.to_string();
    mock.expect_get_user_defined_function()
        .times(1)
        .returning(move |_| {
            Ok(Response::new(GetUserDefinedFunctionResponse {
                user_defined_function: Some(UserDefinedFunction {
                    user_defined_function_id: id.clone(),
                    ..Default::default()
                }),
            }))
        });
}

#[tokio::test]
async fn list_user_defined_functions_returns_structured_rows() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    mock.expect_list_user_defined_functions()
        .withf(|req| req.get_ref().filter == "is_archived == false")
        .returning(|_| {
            Ok(Response::new(ListUserDefinedFunctionsResponse {
                user_defined_functions: vec![UserDefinedFunction {
                    user_defined_function_id: "f1".into(),
                    name: "rms".into(),
                    version: 3,
                    ..Default::default()
                }],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(mock, false, false).await;

    let resp = server
        .list_user_defined_functions(
            crate::test_util::request_context(),
            list_params("is_archived == false", None),
        )
        .await
        .expect("list_user_defined_functions failed");

    let body = structured(resp);
    let functions = body["user_defined_functions"].as_array().expect("array");
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0]["userDefinedFunctionId"], "f1");
    assert_eq!(functions[0]["name"], "rms");
    assert_eq!(body["count"], 1);
}

#[tokio::test]
async fn list_user_defined_functions_propagates_grpc_error() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    mock.expect_list_user_defined_functions()
        .returning(|_| Err(Status::invalid_argument("bad filter")));

    let (server, _h) = server_with_mock(mock, false, false).await;

    let err = server
        .list_user_defined_functions(
            crate::test_util::request_context(),
            list_params("nope", None),
        )
        .await
        .expect_err("expected error");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("bad filter"));
}

#[tokio::test]
async fn list_user_defined_functions_projects_requested_fields() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    mock.expect_list_user_defined_functions().returning(|_| {
        Ok(Response::new(ListUserDefinedFunctionsResponse {
            user_defined_functions: vec![UserDefinedFunction {
                user_defined_function_id: "f1".into(),
                name: "rms".into(),
                description: "root mean square".into(),
                ..Default::default()
            }],
            next_page_token: String::new(),
        }))
    });

    let (server, _h) = server_with_mock(mock, false, false).await;

    let resp = server
        .list_user_defined_functions(
            crate::test_util::request_context(),
            list_params_with_fields("", &["name"]),
        )
        .await
        .expect("list_user_defined_functions failed");

    let body = structured(resp);
    assert_eq!(
        body["user_defined_functions"],
        serde_json::json!([{ "name": "rms" }])
    );
    assert_eq!(body["count"], 1);
}

#[tokio::test]
async fn list_versions_returns_structured_rows() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    mock.expect_list_user_defined_function_versions()
        // An empty `filter` lists every version; it is a required String, not an Option.
        .withf(|req| {
            let req = req.get_ref();
            req.user_defined_function_id == "f1" && req.filter.is_empty()
        })
        .returning(|_| {
            Ok(Response::new(ListUserDefinedFunctionVersionsResponse {
                user_defined_functions: vec![UserDefinedFunction {
                    user_defined_function_id: "f1".into(),
                    user_defined_function_version_id: "v2".into(),
                    version: 2,
                    ..Default::default()
                }],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(mock, false, false).await;

    let resp = server
        .list_user_defined_function_versions(
            crate::test_util::request_context(),
            version_list_params(Some("f1"), None),
        )
        .await
        .expect("list_user_defined_function_versions failed");

    let body = structured(resp);
    let versions = body["user_defined_function_versions"]
        .as_array()
        .expect("array");
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0]["userDefinedFunctionVersionId"], "v2");
    assert_eq!(body["count"], 1);
}

#[tokio::test]
async fn list_versions_forwards_the_required_filter() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    mock.expect_list_user_defined_function_versions()
        .times(1)
        .withf(|req| req.get_ref().filter == "version == 2")
        .returning(|_| {
            Ok(Response::new(ListUserDefinedFunctionVersionsResponse {
                user_defined_functions: vec![UserDefinedFunction {
                    version: 2,
                    ..Default::default()
                }],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(mock, false, false).await;

    server
        .list_user_defined_function_versions(
            crate::test_util::request_context(),
            Parameters(UserDefinedFunctionVersionListParams {
                user_defined_function_id: Some("f1".into()),
                name: None,
                filter: "version == 2".into(),
                order_by: None,
                limit: None,
                fields: None,
            }),
        )
        .await
        .expect("list_user_defined_function_versions failed");
}

#[tokio::test]
async fn list_versions_projects_requested_fields() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    mock.expect_list_user_defined_function_versions()
        .returning(|_| {
            Ok(Response::new(ListUserDefinedFunctionVersionsResponse {
                user_defined_functions: vec![UserDefinedFunction {
                    user_defined_function_id: "f1".into(),
                    user_defined_function_version_id: "v2".into(),
                    version: 2,
                    name: "rms".into(),
                    ..Default::default()
                }],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(mock, false, false).await;

    let resp = server
        .list_user_defined_function_versions(
            crate::test_util::request_context(),
            Parameters(UserDefinedFunctionVersionListParams {
                user_defined_function_id: Some("f1".into()),
                name: None,
                filter: String::new(),
                order_by: None,
                limit: None,
                fields: Some(vec!["version".into()]),
            }),
        )
        .await
        .expect("list_user_defined_function_versions failed");

    let body = structured(resp);
    assert_eq!(
        body["user_defined_function_versions"],
        serde_json::json!([{ "version": 2 }])
    );
    assert_eq!(body["count"], 1);
}

#[tokio::test]
async fn list_versions_rejects_both_identifiers() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, false, false).await;

    let err = server
        .list_user_defined_function_versions(
            crate::test_util::request_context(),
            version_list_params(Some("f1"), Some("rms")),
        )
        .await
        .expect_err("expected mutually exclusive params to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("exactly one"));
}

#[tokio::test]
async fn list_versions_rejects_missing_identifier() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, false, false).await;

    let err = server
        .list_user_defined_function_versions(
            crate::test_util::request_context(),
            version_list_params(None, None),
        )
        .await
        .expect_err("expected missing identifier to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[tokio::test]
async fn create_blocked_without_allow_create() {
    // No expectations on the mock: the gate must fire before any RPC.
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, false, false).await;

    let err = server
        .create_user_defined_function_item(
            &crate::test_util::request_context(),
            create_params("[{\"identifier\":\"x\",\"data_type\":\"numeric\"}]"),
        )
        .await
        .expect_err("expected create gate to reject the call");

    assert_eq!(err.code, ErrorCode::INVALID_REQUEST);
    assert!(err.message.contains("--allow-create"));
    let data = err
        .data
        .expect("create gate should return remediation data");
    assert_eq!(
        data["remediation_command"],
        "sift-cli agent update --allow-create"
    );
}

#[tokio::test]
async fn create_rejects_malformed_function_inputs_json() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, false).await;

    let err = server
        .create_user_defined_function_item(
            &crate::test_util::request_context(),
            create_params("{not json"),
        )
        .await
        .expect_err("expected malformed JSON to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("`function_inputs_json`"));
}

#[tokio::test]
async fn create_rejects_unknown_data_type() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, false).await;

    let err = server
        .create_user_defined_function_item(
            &crate::test_util::request_context(),
            create_params("[{\"identifier\":\"x\",\"data_type\":\"complex\"}]"),
        )
        .await
        .expect_err("expected unknown data_type to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("complex"));
}

#[tokio::test]
async fn create_rejects_a_name_that_starts_with_a_digit() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, false).await;
    let mut params = create_params("[]");
    params.0.name = "1udf".into();

    let err = server
        .create_user_defined_function_item(&crate::test_util::request_context(), params)
        .await
        .expect_err("expected invalid name to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("start with a letter"));
}

#[tokio::test]
async fn update_rejects_a_name_with_a_hyphen() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, true).await;

    let err = server
        .update_user_defined_function(
            crate::test_util::request_context(),
            update_params(Some("udf-name"), None, None),
        )
        .await
        .expect_err("expected invalid name to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("alphanumeric characters"));
}

#[tokio::test]
async fn create_rejects_a_name_longer_than_253_characters() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, false).await;
    let mut params = create_params("[]");
    params.0.name = format!("a{}", "b".repeat(253));

    let err = server
        .create_user_defined_function_item(&crate::test_util::request_context(), params)
        .await
        .expect_err("expected invalid name to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("253 characters"));
}

#[tokio::test]
async fn create_returns_the_new_function() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    mock.expect_create_user_defined_function()
        .times(1)
        .withf(|req| {
            let req = req.get_ref();
            req.name == "rms"
                && req.function_inputs.len() == 1
                && req.function_inputs[0].identifier == "x"
                && req.function_inputs[0].data_type == i32::from(FunctionDataType::Numeric)
                && !req.function_inputs[0].constant
        })
        .returning(|req| {
            let req = req.into_inner();
            Ok(Response::new(CreateUserDefinedFunctionResponse {
                user_defined_function: Some(UserDefinedFunction {
                    user_defined_function_id: "f1".into(),
                    user_defined_function_version_id: "v1".into(),
                    version: 1,
                    name: req.name,
                    function_inputs: req.function_inputs,
                    ..Default::default()
                }),
            }))
        });

    let (server, _h) = server_with_mock(mock, true, false).await;

    let resp = server
        .create_user_defined_function_item(
            &crate::test_util::request_context(),
            create_params("[{\"identifier\":\"x\",\"data_type\":\"numeric\",\"constant\":false}]"),
        )
        .await
        .expect("create_user_defined_function failed");

    let body = structured(resp);
    assert_eq!(body["user_defined_function_id"], "f1");
    assert_eq!(body["user_defined_function"]["name"], "rms");
    assert!(body.get("next_step").is_none(), "{body}");
}

#[tokio::test]
async fn update_blocked_without_allow_destructive() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, false, false).await;

    let err = server
        .update_user_defined_function(
            crate::test_util::request_context(),
            update_params(None, Some("updated"), None),
        )
        .await
        .expect_err("expected destructive gate to reject the call");

    assert_eq!(err.code, ErrorCode::INVALID_REQUEST);
    assert!(err.message.contains("--allow-destructive"));
    let data = err
        .data
        .expect("destructive gate should return remediation data");
    assert_eq!(
        data["remediation_command"],
        "sift-cli agent update --allow-destructive"
    );
}

#[tokio::test]
async fn update_rejects_an_empty_mask() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, true).await;

    let err = server
        .update_user_defined_function(
            crate::test_util::request_context(),
            update_params(None, None, None),
        )
        .await
        .expect_err("expected an empty update to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("at least one"));
}

#[tokio::test]
async fn update_rejects_name_combined_with_other_fields() {
    // The API applies a name change on its own and ignores the rest, so a mixed
    // request would silently drop half the caller's intent.
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, true).await;

    let err = server
        .update_user_defined_function(
            crate::test_util::request_context(),
            update_params(Some("rms_v2"), Some("updated"), None),
        )
        .await
        .expect_err("expected a mixed name update to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("`name`"));
}

#[tokio::test]
async fn update_accepts_a_name_with_a_trailing_digit() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    expect_current_udf(&mut mock, "f1");
    mock.expect_update_user_defined_function()
        .times(1)
        .withf(|req| {
            let function = req
                .get_ref()
                .user_defined_function
                .as_ref()
                .expect("function present");
            function.name == "udf_1"
        })
        .returning(|req| {
            Ok(Response::new(UpdateUserDefinedFunctionResponse {
                user_defined_function: req.into_inner().user_defined_function,
            }))
        });

    let (server, _h) = server_with_mock(mock, true, true).await;

    server
        .update_user_defined_function(
            crate::test_util::request_context(),
            update_params(Some("udf_1"), None, None),
        )
        .await
        .expect("name with trailing digit should be accepted");
}

#[tokio::test]
async fn update_rejects_malformed_function_inputs_json() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, true).await;

    let err = server
        .update_user_defined_function(
            crate::test_util::request_context(),
            update_params(None, None, Some("[{\"identifier\":}]")),
        )
        .await
        .expect_err("expected malformed JSON to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("`function_inputs_json`"));
}

#[tokio::test]
async fn update_returns_the_new_version() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    expect_current_udf(&mut mock, "f1");
    mock.expect_update_user_defined_function()
        .times(1)
        .withf(|req| {
            let mask = req.get_ref().update_mask.as_ref().expect("mask present");
            mask.paths == vec!["description".to_string()]
        })
        .returning(|req| {
            let req = req.into_inner();
            let mut function = req.user_defined_function.expect("function present");
            function.version = 4;
            function.user_defined_function_version_id = "v4".into();
            Ok(Response::new(UpdateUserDefinedFunctionResponse {
                user_defined_function: Some(function),
            }))
        });

    let (server, _h) = server_with_mock(mock, true, true).await;

    let resp = server
        .update_user_defined_function(
            crate::test_util::request_context(),
            update_params(None, Some("updated"), None),
        )
        .await
        .expect("update_user_defined_function failed");

    let body = structured(resp)["successes"][0]["result"].clone();
    assert_eq!(body["user_defined_function"]["version"], 4);
    assert_eq!(
        body["user_defined_function"]["userDefinedFunctionVersionId"],
        "v4"
    );
    assert!(body.get("next_step").is_none(), "{body}");
}

#[tokio::test]
async fn archive_blocked_without_allow_destructive() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, false).await;

    let err = server
        .archive_user_defined_function(crate::test_util::request_context(), archive_params("f1"))
        .await
        .expect_err("expected destructive gate to reject the call");

    assert_eq!(err.code, ErrorCode::INVALID_REQUEST);
    assert!(err.message.contains("--allow-destructive"));
}

#[tokio::test]
async fn unarchive_blocked_without_allow_destructive() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, false).await;

    let err = server
        .unarchive_user_defined_function(crate::test_util::request_context(), archive_params("f1"))
        .await
        .expect_err("expected destructive gate to reject the call");

    assert_eq!(err.code, ErrorCode::INVALID_REQUEST);
    assert!(err.message.contains("--allow-destructive"));
}

#[tokio::test]
async fn archive_rejects_an_empty_id() {
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, true).await;

    let err = server
        .archive_user_defined_function(crate::test_util::request_context(), archive_params(""))
        .await
        .expect_err("expected an empty id to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[tokio::test]
async fn archive_sets_the_archive_flag_and_reports_it() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    expect_current_udf(&mut mock, "f1");
    mock.expect_update_user_defined_function()
        .times(1)
        .withf(|req| {
            let req = req.get_ref();
            let function = req
                .user_defined_function
                .as_ref()
                .expect("function present");
            let mask = req.update_mask.as_ref().expect("mask present");
            function.is_archived && mask.paths == vec!["is_archived".to_string()]
        })
        .returning(|req| {
            let req = req.into_inner();
            Ok(Response::new(UpdateUserDefinedFunctionResponse {
                user_defined_function: req.user_defined_function,
            }))
        });

    let (server, _h) = server_with_mock(mock, true, true).await;

    let resp = server
        .archive_user_defined_function(crate::test_util::request_context(), archive_params("f1"))
        .await
        .expect("archive_user_defined_function failed");

    let body = structured(resp)["successes"][0]["result"].clone();
    assert_eq!(body["archived"], true);
    assert_eq!(body["user_defined_function"]["isArchived"], true);
}

#[tokio::test]
async fn unarchive_clears_the_archive_flag_and_reports_it() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    expect_current_udf(&mut mock, "f2");
    mock.expect_update_user_defined_function()
        .times(1)
        .withf(|req| {
            let req = req.get_ref();
            let function = req
                .user_defined_function
                .as_ref()
                .expect("function present");
            let mask = req.update_mask.as_ref().expect("mask present");
            !function.is_archived && mask.paths == vec!["is_archived".to_string()]
        })
        .returning(|req| {
            let req = req.into_inner();
            Ok(Response::new(UpdateUserDefinedFunctionResponse {
                user_defined_function: req.user_defined_function,
            }))
        });

    let (server, _h) = server_with_mock(mock, true, true).await;

    let resp = server
        .unarchive_user_defined_function(crate::test_util::request_context(), archive_params("f2"))
        .await
        .expect("unarchive_user_defined_function failed");

    let body = structured(resp)["successes"][0]["result"].clone();
    assert_eq!(body["unarchived"], true);
}

#[tokio::test]
async fn create_rejects_the_proto_enum_spelling_of_data_type() {
    // The description documents `numeric`, `string`, and `bool` only. Accepting
    // the raw proto enum names as well would be undocumented behavior.
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, false).await;

    let err = server
        .create_user_defined_function_item(
            &crate::test_util::request_context(),
            create_params("[{\"identifier\":\"x\",\"data_type\":\"FUNCTION_DATA_TYPE_NUMERIC\"}]"),
        )
        .await
        .expect_err("expected the proto enum spelling to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(
        err.message
            .contains("expected `numeric`, `string`, or `bool`")
    );
}

#[tokio::test]
async fn create_rejects_a_camel_case_data_type_key() {
    // Only the documented `data_type` key is accepted.
    let mock = MockUserDefinedFunctionServiceImpl::new();
    let (server, _h) = server_with_mock(mock, true, false).await;

    let err = server
        .create_user_defined_function_item(
            &crate::test_util::request_context(),
            create_params("[{\"identifier\":\"x\",\"dataType\":\"numeric\"}]"),
        )
        .await
        .expect_err("expected a camelCase key to be rejected");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("`function_inputs_json`"));
}

#[tokio::test]
async fn create_maps_every_documented_data_type() {
    let mut mock = MockUserDefinedFunctionServiceImpl::new();
    mock.expect_create_user_defined_function()
        .times(1)
        .withf(|req| {
            let inputs = &req.get_ref().function_inputs;
            inputs
                == &vec![
                    numeric_input("x"),
                    FunctionInput {
                        identifier: "label".into(),
                        data_type: FunctionDataType::String.into(),
                        constant: true,
                    },
                    FunctionInput {
                        identifier: "flag".into(),
                        data_type: FunctionDataType::Bool.into(),
                        constant: false,
                    },
                ]
        })
        .returning(|_| {
            Ok(Response::new(CreateUserDefinedFunctionResponse {
                user_defined_function: Some(UserDefinedFunction {
                    user_defined_function_id: "f1".into(),
                    ..Default::default()
                }),
            }))
        });

    let (server, _h) = server_with_mock(mock, true, false).await;

    server
        .create_user_defined_function_item(
            &crate::test_util::request_context(),
            create_params(
                "[{\"identifier\":\"x\",\"data_type\":\"numeric\"},\
              {\"identifier\":\"label\",\"data_type\":\"STRING\",\"constant\":true},\
              {\"identifier\":\"flag\",\"data_type\":\"bool\",\"constant\":false}]",
            ),
        )
        .await
        .expect("create_user_defined_function failed");
}
