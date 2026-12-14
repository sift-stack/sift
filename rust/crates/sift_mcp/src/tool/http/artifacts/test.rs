use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use super::*;
use crate::{
    FeatureFlags, SimpleGrpcChannelProvider,
    test_util::{
        grpc::memory_grpc_channel, mock::artifacts::v1::MockArtifactServiceImpl, request_context,
    },
    tool::{
        common::test_support::{bulk_params as standard_bulk_params, first_result},
        core::artifacts::test::sample_artifact,
    },
};
use rmcp::ServerHandler;
use serde_json::json;
use sift_rs::artifacts::v1::{
    CreateArtifactResponse, UpdateArtifactResponse, artifact_service_server::ArtifactServiceServer,
};
use tonic::{Response, Status, transport::Server};

fn bulk_params<T>(items: Vec<serde_json::Value>) -> Parameters<BulkItems<T>> {
    standard_bulk_params(json!(items), None)
}

async fn setup(mock: MockArtifactServiceImpl) -> (SiftMcpHttpServer, tokio::task::JoinHandle<()>) {
    setup_with_flags(mock, FeatureFlags::default()).await
}

async fn setup_with_flags(
    mock: MockArtifactServiceImpl,
    flags: FeatureFlags,
) -> (SiftMcpHttpServer, tokio::task::JoinHandle<()>) {
    let (client, server) = tokio::io::duplex(8192);
    let channel = memory_grpc_channel(client).await;
    let task = tokio::spawn(async {
        Server::builder()
            .add_service(ArtifactServiceServer::new(mock))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(server)))
            .await
            .unwrap();
    });
    (
        SiftMcpHttpServer::new(
            SimpleGrpcChannelProvider::new(channel),
            "https://app.invalid".into(),
            None,
            flags,
        ),
        task,
    )
}

#[tokio::test]
async fn creates_metadata_and_links_without_payload_or_file_bytes() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_create_artifact()
        .times(1)
        .withf(|request| {
            let request = request.get_ref();
            request.title.as_deref() == Some("report")
                && request.metadata.len() == 1
                && request.links.len() == 1
                && request.links[0].entity_id == "asset-1"
        })
        .returning(|_| {
            Ok(Response::new(CreateArtifactResponse {
                artifact: Some(sample_artifact()),
            }))
        });
    let (server, task) = setup(mock).await;
    let result = server
        .create_artifact(
            request_context(),
            bulk_params(vec![json!({
                "title":"report", "metadata":[{"name":"format","value":"csv"}],
                "links":[{"relation":"source","entity_type":"asset","entity_id":"asset-1"}]
            })]),
        )
        .await
        .unwrap();
    assert_eq!(first_result(result)["artifact"]["artifactId"], "art-1");
    task.abort();
}

#[tokio::test]
async fn metadata_update_preserves_unmentioned_content_fields() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_update_artifact()
        .times(1)
        .withf(|request| {
            let request = request.get_ref();
            request.artifact_id == "art-1"
                && request.update_mask.as_ref().unwrap().paths
                    == ["artifact_version.title", "artifact_version.metadata"]
                && request
                    .artifact
                    .as_ref()
                    .unwrap()
                    .artifact_version
                    .as_ref()
                    .unwrap()
                    .remote_file_id
                    .is_none()
        })
        .returning(|_| {
            Ok(Response::new(UpdateArtifactResponse {
                artifact: Some(sample_artifact()),
            }))
        });
    let (server, task) = setup(mock).await;
    let result = server
        .update_artifact(
            request_context(),
            bulk_params(vec![json!({
                "artifact_id":"art-1", "title":"new title", "metadata":[]
            })]),
        )
        .await
        .unwrap();
    assert_eq!(first_result(result)["artifact"]["artifactId"], "art-1");
    task.abort();
}

#[tokio::test]
async fn rejects_files_payloads_and_invalid_updates_before_writing() {
    let (server, task) = setup(MockArtifactServiceImpl::new()).await;
    for item in [
        json!({"file_path":"/tmp/secret"}),
        json!({"payload":{"content":"no"}}),
        json!({"remote_file_id":"file"}),
    ] {
        let error = server
            .create_artifact(request_context(), bulk_params(vec![item]))
            .await
            .unwrap_err();
        assert_eq!(error.code, rmcp::model::ErrorCode::INVALID_PARAMS);
    }
    for item in [
        json!({"artifact_id":"art-1"}),
        json!({"artifact_id":"art-1","links":[]}),
        json!({"artifact_id":"art-1","payload":{}}),
    ] {
        let error = server
            .update_artifact(request_context(), bulk_params(vec![item]))
            .await
            .unwrap_err();
        assert_eq!(error.code, rmcp::model::ErrorCode::INVALID_PARAMS);
    }
    task.abort();
}

fn assert_unknown_write(result: &CallToolResult) {
    let failure = &result.structured_content.as_ref().unwrap()["failures"][0];
    assert_eq!(failure["outcome_unknown"], true);
    assert_eq!(failure["error"]["data"]["retry_safe"], false);
    assert!(
        failure["error"]["message"]
            .as_str()
            .unwrap()
            .contains("lost reply")
    );
    assert!(
        failure["error"]["data"]["guidance"]
            .as_str()
            .unwrap()
            .contains("Do not automatically repeat")
    );
    assert_eq!(result.is_error, Some(true));
}

#[tokio::test]
async fn ambiguous_artifact_writes_are_not_retried_and_retain_guidance() {
    let creates = Arc::new(AtomicUsize::new(0));
    let updates = Arc::new(AtomicUsize::new(0));
    let mut mock = MockArtifactServiceImpl::new();
    let count = creates.clone();
    mock.expect_create_artifact().returning(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        Err(Status::unavailable("lost reply"))
    });
    let count = updates.clone();
    mock.expect_update_artifact().returning(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        Err(Status::deadline_exceeded("lost reply"))
    });
    let (server, task) = setup(mock).await;
    let created = server
        .create_artifact(
            request_context(),
            bulk_params(vec![json!({"title":"report"})]),
        )
        .await
        .unwrap();
    assert_unknown_write(&created);
    let updated = server
        .update_artifact(
            request_context(),
            bulk_params(vec![json!({"artifact_id":"art-1", "title":"updated"})]),
        )
        .await
        .unwrap();
    assert_unknown_write(&updated);
    assert_eq!(creates.load(Ordering::SeqCst), 1);
    assert_eq!(updates.load(Ordering::SeqCst), 1);
    task.abort();
}

#[tokio::test]
async fn definite_artifact_rejections_do_not_claim_unknown_writes() {
    for code in [
        tonic::Code::NotFound,
        tonic::Code::InvalidArgument,
        tonic::Code::PermissionDenied,
        tonic::Code::AlreadyExists,
        tonic::Code::FailedPrecondition,
        tonic::Code::Unauthenticated,
        tonic::Code::Unimplemented,
    ] {
        let calls = Arc::new(AtomicUsize::new(0));
        let mut mock = MockArtifactServiceImpl::new();
        let count = calls.clone();
        mock.expect_create_artifact().returning(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            Err(Status::new(code, "write rejected"))
        });
        let count = calls.clone();
        mock.expect_update_artifact().returning(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            Err(Status::new(code, "write rejected"))
        });
        let (server, task) = setup(mock).await;
        let created = server
            .create_artifact(
                request_context(),
                bulk_params(vec![json!({"title":"report"})]),
            )
            .await
            .unwrap();
        let updated = server
            .update_artifact(
                request_context(),
                bulk_params(vec![json!({"artifact_id":"bad-id","title":"updated"})]),
            )
            .await
            .unwrap();
        for result in [created, updated] {
            assert_eq!(result.is_error, Some(true));
            let failure = &result.structured_content.unwrap()["failures"][0];
            assert_eq!(failure["outcome_unknown"], false, "{code:?}");
            assert_eq!(failure["error"]["data"]["retry_safe"], json!(null));
            let message = failure["error"]["message"].as_str().unwrap();
            assert!(!message.contains("may already"), "{code:?}: {message}");
            assert!(
                !message.contains("change its arguments"),
                "{code:?}: {message}"
            );
        }
        assert_eq!(calls.load(Ordering::SeqCst), 2, "{code:?}");
        task.abort();
    }
}

#[tokio::test]
async fn selected_updates_keep_successes_and_continue_after_a_missing_artifact() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_update_artifact().returning(move |request| {
        let id = request.into_inner().artifact_id;
        seen.lock().unwrap().push(id.clone());
        if id == "art-2" {
            return Err(Status::not_found("artifact not found"));
        }
        Ok(Response::new(UpdateArtifactResponse {
            artifact: Some(sample_artifact()),
        }))
    });
    let (server, task) = setup(mock).await;
    let params = standard_bulk_params(
        json!([
            {"artifact_id":"art-0","title":"first"},
            {"artifact_id":"art-1","title":"unselected"},
            {"artifact_id":"art-2","title":"missing"},
            {"artifact_id":"art-3","title":"last"}
        ]),
        Some(vec![3, 2, 0]),
    );
    let result = server
        .update_artifact(request_context(), params)
        .await
        .unwrap();
    assert_eq!(result.is_error, Some(true));
    let body = result.structured_content.unwrap();
    assert_eq!(body["not_selected"], json!([1]));
    assert_eq!(body["updated_count"], 2);
    assert_eq!(body["successes"][0]["index"], 0);
    assert_eq!(body["successes"][1]["index"], 3);
    assert_eq!(body["failures"][0]["index"], 2);
    assert_eq!(body["failures"][0]["outcome_unknown"], false);
    assert_eq!(body["not_attempted"], json!([]));
    assert_eq!(*calls.lock().unwrap(), ["art-0", "art-2", "art-3"]);
    task.abort();
}

#[tokio::test]
async fn missing_or_unserializable_write_responses_remain_unknown() {
    for missing_artifact in [true, false] {
        let artifact = (!missing_artifact).then(|| {
            crate::tool::core::artifacts::test::sample_with(
                |_| {},
                |version| {
                    version.created_date = Some(pbjson_types::Timestamp {
                        seconds: i64::MAX,
                        nanos: 0,
                    });
                },
            )
        });
        let calls = Arc::new(AtomicUsize::new(0));
        let mut mock = MockArtifactServiceImpl::new();
        let count = calls.clone();
        let created_artifact = artifact.clone();
        mock.expect_create_artifact().returning(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(Response::new(CreateArtifactResponse {
                artifact: created_artifact.clone(),
            }))
        });
        let count = calls.clone();
        mock.expect_update_artifact().returning(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(Response::new(UpdateArtifactResponse {
                artifact: artifact.clone(),
            }))
        });
        let (server, task) = setup(mock).await;
        let created = server
            .create_artifact(
                request_context(),
                bulk_params(vec![json!({"title":"report"})]),
            )
            .await
            .unwrap();
        let updated = server
            .update_artifact(
                request_context(),
                bulk_params(vec![json!({"artifact_id":"art-1","title":"updated"})]),
            )
            .await
            .unwrap();
        for result in [created, updated] {
            assert_eq!(result.is_error, Some(true));
            let failure = &result.structured_content.unwrap()["failures"][0];
            assert_eq!(failure["outcome_unknown"], true);
            assert_eq!(
                failure["error"]["code"],
                rmcp::model::ErrorCode::INTERNAL_ERROR.0
            );
            let data = &failure["error"]["data"];
            assert_eq!(data["retry_safe"], false);
            assert!(
                data["guidance"]
                    .as_str()
                    .unwrap()
                    .contains("Do not automatically repeat")
            );
            if missing_artifact {
                assert_eq!(data["artifact_id"], json!(null));
                assert_eq!(data["artifact_version_id"], json!(null));
            } else {
                assert_eq!(data["artifact_id"], "art-1");
                assert_eq!(data["artifact_version_id"], "ver-1");
            }
        }
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        task.abort();
    }
}

#[tokio::test]
async fn enabled_artifact_flag_lists_and_dispatches_http_update() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_update_artifact()
        .times(1)
        .withf(|request| request.get_ref().artifact_id == "art-1")
        .returning(|_| {
            Ok(Response::new(UpdateArtifactResponse {
                artifact: Some(sample_artifact()),
            }))
        });
    let flags =
        serde_json::from_value(json!({"variants":{"chat-agents-service":{"value":"on"}}})).unwrap();
    let (server, task) = setup_with_flags(mock, flags).await;
    let catalog = server.list_tools(None, request_context()).await.unwrap();
    assert!(
        catalog
            .tools
            .iter()
            .any(|tool| tool.name == "update_artifact")
    );
    assert!(
        catalog
            .tools
            .iter()
            .any(|tool| tool.name == "download_artifact")
    );
    let mut request = rmcp::model::CallToolRequestParams::new("update_artifact");
    request.arguments = Some(
        json!({"items":[{"artifact_id":"art-1","title":"updated"}]})
            .as_object()
            .unwrap()
            .clone(),
    );
    let response = server.call_tool(request, request_context()).await.unwrap();
    let rmcp::model::CallToolResponse::Complete(result) = response else {
        panic!("expected an immediate tool result");
    };
    assert_eq!(first_result(result)["artifact"]["artifactId"], "art-1");
    task.abort();
}

#[tokio::test]
async fn preserved_file_without_download_url_explains_how_to_download_later() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_update_artifact().times(1).returning(|_| {
        let artifact = crate::tool::core::artifacts::test::sample_with(
            |_| {},
            |version| {
                version.remote_file_id = Some("retained-file".into());
            },
        );
        Ok(Response::new(UpdateArtifactResponse {
            artifact: Some(artifact),
        }))
    });
    let (server, task) = setup(mock).await;
    let result = server
        .update_artifact(
            request_context(),
            bulk_params(vec![json!({"artifact_id":"art-1","title":"updated"})]),
        )
        .await
        .unwrap();
    let body = first_result(result);
    assert!(
        body["warning"]
            .as_str()
            .unwrap()
            .contains("Existing file content is retained")
    );
    assert!(
        body["warning"]
            .as_str()
            .unwrap()
            .contains("download_artifact")
    );
    task.abort();
}

#[tokio::test]
async fn disabled_artifact_flag_hides_both_http_write_variants() {
    let (server, task) = setup(MockArtifactServiceImpl::new()).await;
    let catalog = server.list_tools(None, request_context()).await.unwrap();
    assert!(
        !catalog
            .tools
            .iter()
            .any(|tool| ["create_artifact", "update_artifact"].contains(&tool.name.as_ref()))
    );
    for name in ["create_artifact", "update_artifact"] {
        let error = server
            .call_tool(
                rmcp::model::CallToolRequestParams::new(name),
                request_context(),
            )
            .await
            .unwrap_err();
        assert_eq!(error.message, "tool not found");
    }
    task.abort();
}

#[test]
fn write_error_guidance_never_suggests_replaying_a_deadline_failure() {
    let error = write_error(Status::deadline_exceeded("lost reply").into());
    let data = error.data.unwrap();
    assert_eq!(data["retry_safe"], false);
    assert!(
        data["guidance"]
            .as_str()
            .unwrap()
            .contains("Do not automatically repeat")
    );
    assert!(!error.message.contains("before trying again"));
}
