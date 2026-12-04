#[path = "bulk_test.rs"]
mod bulk;

use crate::test_util::{grpc::memory_grpc_channel, mock::runs::v2::MockRunServiceImpl};
use rmcp::{handler::server::wrapper::Parameters, model::ErrorCode};
use sift_rs::runs::v2::{
    ListRunsResponse, Run, UpdateRunResponse, run_service_server::RunServiceServer,
};
use tokio::task::JoinHandle;
use tonic::{Response, Status, transport::Server};

use serde_json::json;

use crate::{
    server::SiftMcpCore,
    tool::common::test_support::{
        bulk_params, first_result, list_params, list_params_with_fields, structured,
        structured_field,
    },
};

async fn server_with_mock(mock: MockRunServiceImpl) -> (SiftMcpCore, JoinHandle<()>) {
    let (client, server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;

    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(RunServiceServer::new(mock))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(server)))
            .await
            .unwrap();
    });

    (
        SiftMcpCore::new(
            crate::SimpleGrpcChannelProvider::shared(channel),
            String::from("https://app.test.local"),
            true,
            true,
        ),
        handle,
    )
}

#[tokio::test]
async fn list_runs_returns_single_page() {
    let mut run_mock = MockRunServiceImpl::new();
    run_mock
        .expect_list_runs()
        .withf(|req| req.get_ref().filter == "name == \"launch\"")
        .returning(|_| {
            Ok(Response::new(ListRunsResponse {
                runs: vec![Run {
                    run_id: "r1".into(),
                    name: "launch".into(),
                    ..Default::default()
                }],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(run_mock).await;

    let resp = server
        .list_runs(
            crate::test_util::request_context(),
            list_params("name == \"launch\"", None),
        )
        .await
        .expect("list_runs failed");

    let runs = structured_field(resp, "runs");
    assert_eq!(runs.as_array().unwrap().len(), 1);
    assert_eq!(runs[0]["runId"], "r1");
    assert_eq!(runs[0]["url"], "https://app.test.local/run/r1");
}

#[tokio::test]
async fn list_runs_paginates_until_token_empty() {
    let mut run_mock = MockRunServiceImpl::new();
    run_mock.expect_list_runs().returning(|req| {
        let token = req.into_inner().page_token;
        let (runs, next) = match token.as_str() {
            "" => (
                vec![Run {
                    run_id: "r1".into(),
                    ..Default::default()
                }],
                "page-2".to_string(),
            ),
            "page-2" => (
                vec![Run {
                    run_id: "r2".into(),
                    ..Default::default()
                }],
                String::new(),
            ),
            other => return Err(Status::invalid_argument(format!("bad token: {other}"))),
        };
        Ok(Response::new(ListRunsResponse {
            runs,
            next_page_token: next,
        }))
    });

    let (server, _h) = server_with_mock(run_mock).await;

    let resp = server
        .list_runs(crate::test_util::request_context(), list_params("", None))
        .await
        .expect("list_runs failed");

    let runs = structured_field(resp, "runs");
    let ids: Vec<&str> = runs
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["runId"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["r1", "r2"]);
}

#[tokio::test]
async fn list_runs_truncates_to_limit_across_pages() {
    let mut run_mock = MockRunServiceImpl::new();
    run_mock.expect_list_runs().returning(|req| {
        let req = req.into_inner();
        assert_eq!(req.page_size, 3);
        let (runs, next) = match req.page_token.as_str() {
            "" => (
                vec![
                    Run {
                        run_id: "r1".into(),
                        ..Default::default()
                    },
                    Run {
                        run_id: "r2".into(),
                        ..Default::default()
                    },
                ],
                "page-2".to_string(),
            ),
            "page-2" => (
                vec![
                    Run {
                        run_id: "r3".into(),
                        ..Default::default()
                    },
                    Run {
                        run_id: "r4".into(),
                        ..Default::default()
                    },
                ],
                String::new(),
            ),
            other => return Err(Status::invalid_argument(format!("bad token: {other}"))),
        };
        Ok(Response::new(ListRunsResponse {
            runs,
            next_page_token: next,
        }))
    });

    let (server, _h) = server_with_mock(run_mock).await;

    let resp = server
        .list_runs(
            crate::test_util::request_context(),
            list_params("", Some(3)),
        )
        .await
        .expect("list_runs failed");

    let runs = structured_field(resp, "runs");
    let ids = runs
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["runId"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["r1", "r2", "r3"]);
}

#[tokio::test]
async fn list_runs_propagates_grpc_error() {
    let mut run_mock = MockRunServiceImpl::new();
    run_mock
        .expect_list_runs()
        .returning(|_| Err(Status::not_found("no such run")));

    let (server, _h) = server_with_mock(run_mock).await;

    let err = server
        .list_runs(crate::test_util::request_context(), list_params("", None))
        .await
        .expect_err("expected error");

    assert_eq!(err.code, ErrorCode::RESOURCE_NOT_FOUND);
    assert!(err.message.contains("no such run"));
}

#[tokio::test]
async fn update_run_happy_path_surfaces_url() {
    let mut run_mock = MockRunServiceImpl::new();
    run_mock.expect_update_run().returning(|_| {
        Ok(Response::new(UpdateRunResponse {
            run: Some(Run {
                run_id: "r1".into(),
                name: "renamed".into(),
                ..Default::default()
            }),
        }))
    });

    let (server, _h) = server_with_mock(run_mock).await;

    let result = first_result(
        server
            .update_run(
                crate::test_util::request_context(),
                bulk_params(json!([{"run_id": "r1", "name": "renamed"}]), None),
            )
            .await
            .expect("update_run failed"),
    );

    assert_eq!(result["run_url"], "https://app.test.local/run/r1");
    assert_eq!(result["run"]["name"], "renamed");
    assert!(result.get("next_step").is_none(), "{result}");
}

#[tokio::test]
async fn update_run_rejects_an_empty_id_or_no_fields_before_writing() {
    let (server, _h) = server_with_mock(MockRunServiceImpl::new()).await;

    for item in [json!({"run_id": "", "name": "x"}), json!({"run_id": "r1"})] {
        let err = server
            .update_run(
                crate::test_util::request_context(),
                bulk_params(json!([item]), None),
            )
            .await
            .expect_err("expected error");
        assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    }
}

#[tokio::test]
async fn list_runs_can_project_the_injected_url() {
    let mut run_mock = MockRunServiceImpl::new();
    run_mock.expect_list_runs().returning(|_| {
        Ok(Response::new(ListRunsResponse {
            runs: vec![Run {
                run_id: "r1".into(),
                name: "liftoff".into(),
                ..Default::default()
            }],
            next_page_token: String::new(),
        }))
    });

    let (server, _h) = server_with_mock(run_mock).await;

    let resp = server
        .list_runs(
            crate::test_util::request_context(),
            list_params_with_fields("", &["name", "url"]),
        )
        .await
        .expect("list_runs failed");

    let runs = structured_field(resp, "runs");
    assert_eq!(runs.as_array().unwrap().len(), 1);
    assert_eq!(runs[0]["name"], "liftoff");
    assert!(
        runs[0]["url"].as_str().unwrap().ends_with("/run/r1"),
        "url should survive projection: {}",
        runs[0]["url"]
    );
    assert!(
        runs[0].get("runId").is_none(),
        "runId should be projected out"
    );
}

#[tokio::test]
async fn list_runs_projects_asset_ids_but_not_filter_only_asset_fields() {
    let mut run_mock = MockRunServiceImpl::new();
    run_mock.expect_list_runs().returning(|_| {
        Ok(Response::new(ListRunsResponse {
            runs: vec![Run {
                run_id: "r1".into(),
                asset_ids: vec!["a1".into(), "a2".into()],
                ..Default::default()
            }],
            next_page_token: String::new(),
        }))
    });

    let (server, _h) = server_with_mock(run_mock).await;

    let resp = server
        .list_runs(
            crate::test_util::request_context(),
            list_params_with_fields("", &["asset_ids", "asset_id", "asset_name"]),
        )
        .await
        .expect("list_runs failed");

    let body = structured(resp);
    assert_eq!(body["runs"][0]["assetIds"], serde_json::json!(["a1", "a2"]));
    assert_eq!(
        body["unmatched_fields"],
        serde_json::json!(["asset_id", "asset_name"])
    );
}
