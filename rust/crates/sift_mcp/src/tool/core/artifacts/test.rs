use crate::test_util::{
    grpc::memory_grpc_channel,
    mock::{artifacts::v1::MockArtifactServiceImpl, remote_files::v1::MockRemoteFileServiceImpl},
};
use rmcp::{handler::server::wrapper::Parameters, model::ErrorCode};
use sift_rs::{
    artifacts::v1::{
        ArchiveArtifactResponse, Artifact, ArtifactDetails, ArtifactVersion, GetArtifactResponse,
        ListArtifactVersionsResponse, ListArtifactsResponse, UnarchiveArtifactResponse,
        artifact_service_server::ArtifactServiceServer,
    },
    remote_files::v1::{
        GetRemoteFileDownloadUrlResponse, remote_file_service_server::RemoteFileServiceServer,
    },
};
use tokio::task::JoinHandle;
use tonic::{Response, Status, transport::Server};

use serde_json::json;

use super::{ArtifactListParams, ArtifactVersionListParams, DownloadArtifactParams, display_name};
use crate::{
    error::McpResult,
    server::SiftMcpCore,
    service::artifacts::ArtifactView,
    tool::common::test_support::{
        assert_keys_before, bulk_params, content_texts, first_result, structured, structured_field,
    },
};

pub(crate) fn sample_artifact() -> ArtifactDetails {
    sample_with(|_| {}, |_| {})
}

pub(crate) fn sample_with(
    container: impl FnOnce(&mut Artifact),
    version: impl FnOnce(&mut ArtifactVersion),
) -> ArtifactDetails {
    let mut artifact = Artifact {
        artifact_id: "art-1".into(),
        organization_id: "org-1".into(),
        current_version_id: "ver-1".into(),
        ..Default::default()
    };
    let mut artifact_version = ArtifactVersion {
        artifact_version_id: "ver-1".into(),
        artifact_id: "art-1".into(),
        version: 1,
        title: Some("report".into()),
        ..Default::default()
    };
    container(&mut artifact);
    version(&mut artifact_version);
    ArtifactDetails {
        artifact: Some(artifact),
        artifact_version: Some(artifact_version),
    }
}

#[test]
fn include_archived_uses_the_filter_directive() {
    assert_eq!(
        super::with_include_archived(String::new(), true),
        "include_archived == true"
    );
    assert_eq!(
        super::with_include_archived("storage_class == \"FILE\"".into(), true),
        "(storage_class == \"FILE\") && include_archived == true"
    );
    assert_eq!(
        super::with_include_archived("include_archived == false".into(), true),
        "include_archived == false"
    );
}

#[test]
fn display_name_falls_back_to_the_file_name_for_a_blank_title() {
    let view = |title: Option<&str>, file_name: Option<&str>| ArtifactView {
        details: sample_with(
            |_| {},
            |version| {
                version.title = title.map(Into::into);
                version.file_name = file_name.map(Into::into);
            },
        ),
        download_url: None,
    };
    assert_eq!(
        display_name(&view(Some("report"), Some("data.csv"))).as_deref(),
        Some("report")
    );
    assert_eq!(
        display_name(&view(Some("  "), Some("data.csv"))).as_deref(),
        Some("data.csv")
    );
    assert_eq!(display_name(&view(None, None)), None);
}

async fn server_with_mock(
    mock: MockArtifactServiceImpl,
    allow_create: bool,
) -> (SiftMcpCore, JoinHandle<()>) {
    server_with_mocks(
        mock,
        MockRemoteFileServiceImpl::new(),
        allow_create,
        allow_create,
    )
    .await
}

async fn server_with_mocks(
    artifacts: MockArtifactServiceImpl,
    remote_files: MockRemoteFileServiceImpl,
    allow_create: bool,
    allow_destructive: bool,
) -> (SiftMcpCore, JoinHandle<()>) {
    let (client, server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;

    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(ArtifactServiceServer::new(artifacts))
            .add_service(RemoteFileServiceServer::new(remote_files))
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

pub(crate) fn get_returns(artifact: ArtifactDetails) -> MockArtifactServiceImpl {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_get_artifact().returning(move |_| {
        Ok(Response::new(GetArtifactResponse {
            artifact: Some(artifact.clone()),
        }))
    });
    mock
}

#[tokio::test]
async fn list_artifacts_returns_rows() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_list_artifacts()
        .withf(|request| {
            let request = request.get_ref();
            request.conversation_id.as_deref() == Some("conv-1")
                && request.filter == "storage_class == \"BLOB\""
                && request.order_by == "created_date desc"
        })
        .returning(|_| {
            Ok(Response::new(ListArtifactsResponse {
                artifacts: vec![sample_artifact()],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(mock, true).await;
    let resp = server
        .list_artifacts(
            crate::test_util::request_context(),
            Parameters(ArtifactListParams {
                conversation_id: Some("conv-1".into()),
                include_archived: None,
                filter: "storage_class == \"BLOB\"".into(),
                order_by: Some("created_date desc".into()),
                limit: None,
                fields: None,
            }),
        )
        .await
        .expect("list");
    let artifacts = structured_field(resp, "artifacts");
    assert_eq!(artifacts.as_array().unwrap().len(), 1);
    assert_eq!(artifacts[0]["artifactId"], "art-1");
    assert_eq!(
        artifacts[0]["url"],
        "https://app.test.local/artifacts/art-1"
    );
}

#[tokio::test]
async fn list_artifacts_rejects_empty_conversation_id() {
    let (server, _h) = server_with_mock(MockArtifactServiceImpl::new(), true).await;
    let err = server
        .list_artifacts(
            crate::test_util::request_context(),
            Parameters(ArtifactListParams {
                conversation_id: Some("  ".into()),
                include_archived: None,
                filter: String::new(),
                order_by: None,
                limit: None,
                fields: None,
            }),
        )
        .await
        .expect_err("empty conversation");
    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[tokio::test]
async fn get_artifact_rejects_empty_id() {
    let (server, _h) = server_with_mock(MockArtifactServiceImpl::new(), true).await;
    let err = server
        .download_artifact(
            crate::test_util::request_context(),
            Parameters(DownloadArtifactParams {
                artifact_id: String::new(),
                artifact_version_id: None,
            }),
        )
        .await
        .expect_err("empty id");
    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[tokio::test]
async fn get_artifact_returns_snake_case_download_url() {
    let uploaded = sample_with(
        |_| {},
        |version| version.remote_file_id = Some("rf-1".into()),
    );
    let mut remote_files = MockRemoteFileServiceImpl::new();
    remote_files
        .expect_get_remote_file_download_url()
        .returning(|_| {
            Ok(Response::new(GetRemoteFileDownloadUrlResponse {
                download_url: "https://files.test.local/rf-1".into(),
            }))
        });

    let (server, _h) = server_with_mocks(get_returns(uploaded), remote_files, false, false).await;
    let resp = server
        .download_artifact(
            crate::test_util::request_context(),
            Parameters(DownloadArtifactParams {
                artifact_id: "art-1".into(),
                artifact_version_id: None,
            }),
        )
        .await
        .expect("get");
    let body = structured(resp);
    let artifact = &body["artifact"];
    assert_eq!(artifact["artifactId"], "art-1");
    assert_eq!(artifact["download_url"], "https://files.test.local/rf-1");
    assert!(artifact.get("downloadUrl").is_none());
    assert_eq!(
        body["artifact_url"],
        "https://app.test.local/artifacts/art-1"
    );
}

#[tokio::test]
async fn get_artifact_pins_the_artifact_url_to_a_requested_version() {
    let (server, _h) = server_with_mock(get_returns(sample_artifact()), false).await;
    let resp = server
        .download_artifact(
            crate::test_util::request_context(),
            Parameters(DownloadArtifactParams {
                artifact_id: "art-1".into(),
                artifact_version_id: Some("ver-1".into()),
            }),
        )
        .await
        .expect("get");
    assert_eq!(
        structured_field(resp, "artifact_url"),
        "https://app.test.local/artifacts/art-1?artifactVersionId=ver-1"
    );
}

#[tokio::test]
async fn get_artifact_omits_download_url_without_bytes() {
    let (server, _h) = server_with_mock(get_returns(sample_artifact()), false).await;
    let resp = server
        .download_artifact(
            crate::test_util::request_context(),
            Parameters(DownloadArtifactParams {
                artifact_id: "art-1".into(),
                artifact_version_id: None,
            }),
        )
        .await
        .expect("get");
    let artifact = structured_field(resp, "artifact");
    assert!(artifact.get("download_url").is_none());
}

#[tokio::test]
async fn get_artifact_surfaces_download_url_failure() {
    let uploaded = sample_with(
        |_| {},
        |version| version.remote_file_id = Some("rf-1".into()),
    );
    let mut remote_files = MockRemoteFileServiceImpl::new();
    remote_files
        .expect_get_remote_file_download_url()
        .returning(|_| Err(Status::not_found("remote file gone")));

    let (server, _h) = server_with_mocks(get_returns(uploaded), remote_files, false, false).await;
    let err = server
        .download_artifact(
            crate::test_util::request_context(),
            Parameters(DownloadArtifactParams {
                artifact_id: "art-1".into(),
                artifact_version_id: None,
            }),
        )
        .await
        .expect_err("download failure is an error, not a partial artifact");
    assert_eq!(err.code, ErrorCode::RESOURCE_NOT_FOUND);
}

#[tokio::test]
async fn list_artifact_versions_returns_rows_newest_first() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_list_artifact_versions()
        .withf(|request| request.get_ref().artifact_id == "art-1")
        .returning(|_| {
            Ok(Response::new(ListArtifactVersionsResponse {
                versions: vec![
                    ArtifactVersion {
                        artifact_id: "art-1".into(),
                        artifact_version_id: "ver-2".into(),
                        version: 2,
                        ..Default::default()
                    },
                    ArtifactVersion {
                        artifact_id: "art-1".into(),
                        artifact_version_id: "ver-1".into(),
                        version: 1,
                        ..Default::default()
                    },
                ],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(mock, true).await;
    let resp = server
        .list_artifact_versions(
            crate::test_util::request_context(),
            Parameters(ArtifactVersionListParams {
                artifact_id: "art-1".into(),
                limit: None,
                fields: None,
            }),
        )
        .await
        .expect("list versions");
    assert_keys_before(
        &content_texts(&resp)[0],
        &["artifact_url", "count", "has_more"],
        "artifact_versions",
    );
    let body = structured(resp);
    let rows = body["artifact_versions"].as_array().expect("rows");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["artifactVersionId"], "ver-2");
    assert_eq!(rows[1]["artifactVersionId"], "ver-1");
    assert!(rows.iter().all(|row| row.get("url").is_none()));
    assert_eq!(body["count"], 2);
    assert_eq!(
        body["artifact_url"],
        "https://app.test.local/artifacts/art-1"
    );
}

#[tokio::test]
async fn list_artifact_versions_rejects_empty_artifact_id() {
    let (server, _h) = server_with_mock(MockArtifactServiceImpl::new(), true).await;
    let err = server
        .list_artifact_versions(
            crate::test_util::request_context(),
            Parameters(ArtifactVersionListParams {
                artifact_id: "  ".into(),
                limit: None,
                fields: None,
            }),
        )
        .await
        .expect_err("empty id");
    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[tokio::test]
async fn list_artifact_versions_trims_the_artifact_id() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_list_artifact_versions()
        .withf(|request| request.get_ref().artifact_id == "art-1")
        .returning(|_| {
            Ok(Response::new(ListArtifactVersionsResponse {
                versions: Vec::new(),
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(mock, true).await;
    let resp = server
        .list_artifact_versions(
            crate::test_util::request_context(),
            Parameters(ArtifactVersionListParams {
                artifact_id: " art-1\n".into(),
                limit: None,
                fields: None,
            }),
        )
        .await
        .expect("list versions");
    assert_eq!(
        structured_field(resp, "artifact_url"),
        "https://app.test.local/artifacts/art-1"
    );
}

async fn set_archived(server: &SiftMcpCore, archive: bool, artifact_id: &str) -> McpResult {
    let params = bulk_params(json!([{ "artifact_id": artifact_id }]), None);
    if archive {
        server
            .archive_artifact(crate::test_util::request_context(), params)
            .await
    } else {
        server
            .unarchive_artifact(crate::test_util::request_context(), params)
            .await
    }
}

#[tokio::test]
async fn archive_and_unarchive_are_blocked_without_allow_destructive() {
    let (server, _h) = server_with_mocks(
        MockArtifactServiceImpl::new(),
        MockRemoteFileServiceImpl::new(),
        true,
        false,
    )
    .await;
    for archive in [true, false] {
        let err = set_archived(&server, archive, "art-1")
            .await
            .expect_err("gated");
        assert_eq!(err.code, ErrorCode::INVALID_REQUEST);
        assert!(err.message.contains("--allow-destructive"));
    }
}

#[tokio::test]
async fn archive_and_unarchive_reject_an_empty_artifact_id() {
    let (server, _h) = server_with_mock(MockArtifactServiceImpl::new(), true).await;
    for archive in [true, false] {
        let err = set_archived(&server, archive, "  ")
            .await
            .expect_err("empty id");
        assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    }
}

#[tokio::test]
async fn archive_and_unarchive_trim_the_id_and_return_structured_results() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_archive_artifact()
        .withf(|req| req.get_ref().artifact_id == "art-1")
        .returning(|_| Ok(Response::new(ArchiveArtifactResponse {})));
    mock.expect_unarchive_artifact()
        .withf(|req| req.get_ref().artifact_id == "art-1")
        .returning(|_| Ok(Response::new(UnarchiveArtifactResponse {})));

    let (server, _h) = server_with_mock(mock, true).await;
    for (archive, state) in [(true, "archived"), (false, "unarchived")] {
        let body = first_result(set_archived(&server, archive, " art-1\n").await.unwrap());
        assert_eq!(body["artifact_id"], "art-1");
        assert_eq!(body[state], true);
        assert_eq!(
            body["artifact_url"],
            "https://app.test.local/artifacts/art-1"
        );
        assert!(body.get("next_step").is_none(), "{body}");
    }
}
