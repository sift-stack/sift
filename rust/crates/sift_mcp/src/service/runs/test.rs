use crate::test_util::{grpc::memory_grpc_channel, mock::runs::v2::MockRunServiceImpl};
use sift_rs::runs::v2::{
    ListRunsResponse, Run, UpdateRunResponse, run_service_server::RunServiceServer,
};
use tokio::task::JoinHandle;
use tonic::{Response, Status, transport::Server};

use super::RunService;
use crate::service::common::DEFAULT_LIMIT;

async fn service_with_mock(mock: MockRunServiceImpl) -> (RunService, JoinHandle<()>) {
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
        RunService::new(
            crate::SimpleGrpcChannelProvider::shared(channel),
            crate::policy::RetryPolicy::default(),
        ),
        handle,
    )
}

#[tokio::test]
async fn list_runs_returns_single_page() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_list_runs()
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

    let (service, _h) = service_with_mock(mock).await;

    let runs = service
        .list_runs(
            &crate::test_util::request_context(),
            "name == \"launch\"".to_string(),
            None,
            None,
        )
        .await
        .expect("list_runs failed")
        .items;

    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].run_id, "r1");
}

#[tokio::test]
async fn list_runs_paginates_until_token_empty() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_list_runs().returning(|req| {
        let req = req.into_inner();
        assert_eq!(req.page_size, DEFAULT_LIMIT);
        let (runs, next) = match req.page_token.as_str() {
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

    let (service, _h) = service_with_mock(mock).await;

    let runs = service
        .list_runs(
            &crate::test_util::request_context(),
            String::new(),
            None,
            None,
        )
        .await
        .expect("list_runs failed")
        .items;

    let ids: Vec<&str> = runs.iter().map(|r| r.run_id.as_str()).collect();
    assert_eq!(ids, vec!["r1", "r2"]);
}

#[tokio::test]
async fn list_runs_respects_limit() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_list_runs().times(1).returning(|req| {
        let req = req.into_inner();
        assert_eq!(req.page_size, 2);
        Ok(Response::new(ListRunsResponse {
            runs: vec![
                Run {
                    run_id: "r1".into(),
                    ..Default::default()
                },
                Run {
                    run_id: "r2".into(),
                    ..Default::default()
                },
            ],
            next_page_token: "page-2".into(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;

    let runs = service
        .list_runs(
            &crate::test_util::request_context(),
            String::new(),
            None,
            Some(2),
        )
        .await
        .expect("list_runs failed")
        .items;

    assert_eq!(runs.len(), 2);
}

#[tokio::test]
async fn list_runs_truncates_to_limit_across_pages() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_list_runs().returning(|req| {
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

    let (service, _h) = service_with_mock(mock).await;

    let runs = service
        .list_runs(
            &crate::test_util::request_context(),
            String::new(),
            None,
            Some(3),
        )
        .await
        .expect("list_runs failed")
        .items;

    let ids: Vec<&str> = runs.iter().map(|r| r.run_id.as_str()).collect();
    assert_eq!(ids, vec!["r1", "r2", "r3"]);
}

#[tokio::test]
async fn list_runs_breaks_on_empty_page() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_list_runs().times(1).returning(|_| {
        Ok(Response::new(ListRunsResponse {
            runs: vec![],
            next_page_token: "ignored".into(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;

    let runs = service
        .list_runs(
            &crate::test_util::request_context(),
            String::new(),
            None,
            None,
        )
        .await
        .expect("list_runs failed")
        .items;

    assert!(runs.is_empty());
}

#[tokio::test]
async fn list_runs_propagates_grpc_error() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_list_runs()
        .returning(|_| Err(Status::not_found("no such run")));

    let (service, _h) = service_with_mock(mock).await;

    let err = service
        .list_runs(
            &crate::test_util::request_context(),
            String::new(),
            None,
            None,
        )
        .await
        .expect_err("expected error");

    assert!(err.to_string().contains("failed to query runs"));
}

#[tokio::test]
async fn update_run_builds_mask_from_provided_fields() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_update_run()
        .withf(|req| {
            let req = req.get_ref();
            let run = req.run.as_ref().unwrap();
            let paths = &req.update_mask.as_ref().unwrap().paths;
            run.run_id == "r1"
                && run.name == "renamed"
                && run.is_pinned
                && run.start_time.as_ref().map(|t| t.seconds) == Some(1)
                && paths
                    == &vec![
                        "name".to_string(),
                        "start_time".to_string(),
                        "is_pinned".to_string(),
                    ]
        })
        .returning(|_| {
            Ok(Response::new(UpdateRunResponse {
                run: Some(Run {
                    run_id: "r1".into(),
                    name: "renamed".into(),
                    ..Default::default()
                }),
            }))
        });

    let (service, _h) = service_with_mock(mock).await;

    let run = service
        .update_run(
            &crate::test_util::request_context(),
            "r1".to_string(),
            Some("renamed".to_string()),
            None,
            Some(1_000_000_000),
            None,
            Some(true),
            None,
            None,
            None,
        )
        .await
        .expect("update_run failed");

    assert_eq!(run.name, "renamed");
}

#[tokio::test]
async fn update_run_propagates_grpc_error() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_update_run()
        .returning(|_| Err(Status::not_found("no such run")));

    let (service, _h) = service_with_mock(mock).await;

    let err = service
        .update_run(
            &crate::test_util::request_context(),
            "r1".to_string(),
            Some("x".to_string()),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .await
        .expect_err("expected error");

    assert!(err.to_string().contains("failed to update run"));
}

#[tokio::test]
async fn set_run_archived_masks_is_archived_only() {
    for is_archived in [true, false] {
        let mut mock = MockRunServiceImpl::new();
        mock.expect_update_run()
            .withf(move |req| {
                let req = req.get_ref();
                let run = req.run.as_ref().unwrap();
                let paths = &req.update_mask.as_ref().unwrap().paths;
                run.run_id == "r1"
                    && run.is_archived == is_archived
                    && run.name.is_empty()
                    && paths == &vec!["is_archived".to_string()]
            })
            .returning(move |_| {
                Ok(Response::new(UpdateRunResponse {
                    run: Some(Run {
                        run_id: "r1".into(),
                        is_archived,
                        ..Default::default()
                    }),
                }))
            });

        let (service, handle) = service_with_mock(mock).await;
        let run = service
            .set_run_archived(
                &crate::test_util::request_context(),
                "r1".into(),
                is_archived,
            )
            .await
            .expect("set_run_archived failed");
        assert_eq!(run.is_archived, is_archived);
        handle.abort();
    }
}

#[tokio::test]
async fn set_run_archived_propagates_grpc_error() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_update_run()
        .returning(|_| Err(Status::not_found("no such run")));

    let (service, _h) = service_with_mock(mock).await;
    let err = service
        .set_run_archived(&crate::test_util::request_context(), "missing".into(), true)
        .await
        .expect_err("expected error");

    assert!(err.to_string().contains("failed to archive run"));
}

#[tokio::test]
async fn set_run_archived_errors_when_response_missing_run() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_update_run()
        .returning(|_| Ok(Response::new(UpdateRunResponse { run: None })));

    let (service, _h) = service_with_mock(mock).await;
    let err = service
        .set_run_archived(&crate::test_util::request_context(), "r1".into(), false)
        .await
        .expect_err("expected error");

    assert!(err.to_string().contains("missing run"));
}
