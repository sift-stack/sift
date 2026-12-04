#[path = "bulk_test.rs"]
mod bulk;

use crate::test_util::{
    grpc::memory_grpc_channel,
    mock::{artifacts::v1::MockArtifactServiceImpl, remote_files::v1::MockRemoteFileServiceImpl},
};
use rmcp::{handler::server::wrapper::Parameters, model::ErrorCode};
use sift_rs::{
    artifacts::v1::{
        ArchiveArtifactResponse, ArtifactCreatedVia, ArtifactEntityType, ArtifactLinkRelation,
        ArtifactStorageClass, CreateArtifactResponse, GetArtifactResponse,
        UnarchiveArtifactResponse, UpdateArtifactResponse,
        artifact_service_server::ArtifactServiceServer,
    },
    remote_files::v1::{
        GetRemoteFileDownloadUrlResponse, remote_file_service_server::RemoteFileServiceServer,
    },
};
use tokio::task::JoinHandle;
use tonic::{Response, Status, transport::Server};

use serde_json::{Value, json};

use super::{CreateArtifactItem, parse_created_via, parse_storage_class};
use crate::{
    error::McpResult,
    server::SiftMcpLocalServer,
    tool::common::{
        MetadataEntry, MetadataScalar,
        test_support::{bulk_params, first_result, structured, structured_field},
    },
};

use crate::tool::core::artifacts::test::{sample_artifact, sample_with};

#[test]
fn parse_container_fields_omit_empty_and_missing_values() {
    for value in [None, Some(String::new())] {
        assert_eq!(parse_storage_class(value.clone()).unwrap(), None);
        assert_eq!(parse_created_via(value).unwrap(), None);
    }
    assert!(parse_created_via(Some("sdk".into())).is_err());
}

#[test]
fn parse_entity_types_uses_the_proto_enum() {
    for (value, expected) in [
        ("conversation", ArtifactEntityType::Conversation),
        ("canvas", ArtifactEntityType::Canvas),
        ("run", ArtifactEntityType::Run),
        ("asset", ArtifactEntityType::Asset),
        ("artifact", ArtifactEntityType::Artifact),
        ("tool_use", ArtifactEntityType::ToolUse),
    ] {
        assert_eq!(super::parse_entity_type(value.into()).unwrap(), expected);
    }
}

async fn server_with_mock(
    mock: MockArtifactServiceImpl,
    allow_create: bool,
) -> (SiftMcpLocalServer, JoinHandle<()>) {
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
) -> (SiftMcpLocalServer, JoinHandle<()>) {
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
        SiftMcpLocalServer::new(
            channel,
            String::from("https://app.test.local"),
            allow_create,
            allow_destructive,
        ),
        handle,
    )
}

async fn update_one(server: &SiftMcpLocalServer, item: Value) -> McpResult {
    server
        .update_artifact(
            crate::test_util::request_context(),
            bulk_params(json!([item]), None),
        )
        .await
}

#[tokio::test]
async fn create_artifact_blocked_without_allow_create() {
    let (server, _h) = server_with_mock(MockArtifactServiceImpl::new(), false).await;
    let err = server
        .create_artifact_item(
            &crate::test_util::request_context(),
            Parameters(CreateArtifactItem::default()),
        )
        .await
        .expect_err("gated");
    assert_eq!(err.code, ErrorCode::INVALID_REQUEST);
    assert!(err.message.contains("--allow-create"));
}

#[tokio::test]
async fn update_artifact_blocked_without_allow_destructive() {
    let (server, _h) = server_with_mocks(
        MockArtifactServiceImpl::new(),
        MockRemoteFileServiceImpl::new(),
        true,
        false,
    )
    .await;
    let err = update_one(&server, json!({"artifact_id": "art-1", "title": "v2"}))
        .await
        .expect_err("update gated");
    assert_eq!(err.code, ErrorCode::INVALID_REQUEST);
    assert!(err.message.contains("--allow-destructive"));
}

#[tokio::test]
async fn update_artifact_masks_only_what_was_passed() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_update_artifact()
        .withf(|req| {
            let req = req.get_ref();
            let version = req
                .artifact
                .as_ref()
                .unwrap()
                .artifact_version
                .as_ref()
                .unwrap();
            req.artifact_id == "art-1"
                && req.update_mask.as_ref().unwrap().paths == ["artifact_version.title"]
                && version.title.as_deref() == Some("Renamed")
                && version.summary.is_none()
                && version.metadata.is_empty()
        })
        .returning(|_| {
            Ok(Response::new(UpdateArtifactResponse {
                artifact: Some(sample_with(
                    |_| {},
                    |version| {
                        version.artifact_version_id = "ver-2".into();
                        version.version = 2;
                        version.title = Some("Renamed".into());
                    },
                )),
            }))
        });

    let (server, _h) = server_with_mock(mock, true).await;
    let body = first_result(
        update_one(&server, json!({"artifact_id": "art-1", "title": "Renamed"}))
            .await
            .expect("update"),
    );
    assert_eq!(body["artifact"]["version"], 2);
    assert_eq!(body["artifact"]["title"], "Renamed");
    assert_eq!(body["name"], "Renamed");
    assert_eq!(
        body["artifact_url"],
        "https://app.test.local/artifacts/art-1"
    );
    // The chat host relays artifacts by matching this text.
    assert_eq!(body["next_step"], "Wrote version 2 of artifact art-1.");
    assert!(body.get("warning").is_none(), "{body}");
}

#[tokio::test]
async fn update_artifact_without_a_file_keeps_the_previous_file_and_link() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_update_artifact().returning(|_| {
        Ok(Response::new(UpdateArtifactResponse {
            artifact: Some(sample_with(
                |_| {},
                |version| {
                    version.artifact_version_id = "ver-2".into();
                    version.version = 2;
                    version.remote_file_id = Some("rf-1".into());
                },
            )),
        }))
    });
    let mut remote_files = MockRemoteFileServiceImpl::new();
    remote_files
        .expect_get_remote_file_download_url()
        .returning(|_| {
            Ok(Response::new(GetRemoteFileDownloadUrlResponse {
                download_url: "https://files.test.local/rf-1".into(),
            }))
        });

    let (server, _h) = server_with_mocks(mock, remote_files, true, true).await;
    let body = first_result(
        update_one(&server, json!({"artifact_id": "art-1", "title": "Renamed"}))
            .await
            .expect("update"),
    );
    assert_eq!(
        body["artifact"]["download_url"],
        "https://files.test.local/rf-1"
    );
    assert!(body.get("warning").is_none(), "{body}");
}

#[tokio::test]
async fn update_artifact_warns_when_a_kept_file_has_no_download_link() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_update_artifact().returning(|_| {
        Ok(Response::new(UpdateArtifactResponse {
            artifact: Some(sample_with(
                |_| {},
                |version| version.remote_file_id = Some("rf-1".into()),
            )),
        }))
    });
    let mut remote_files = MockRemoteFileServiceImpl::new();
    remote_files
        .expect_get_remote_file_download_url()
        .returning(|_| Err(Status::unavailable("no link")));

    let (server, _h) = server_with_mocks(mock, remote_files, true, true).await;
    let body = first_result(
        update_one(&server, json!({"artifact_id": "art-1", "title": "Renamed"}))
            .await
            .expect("update"),
    );
    let warning = body["warning"].as_str().expect("warning");
    assert!(warning.contains("call `download_artifact`"), "{warning}");
}

#[tokio::test]
async fn update_artifact_maps_each_parameter_to_its_own_path() {
    for (item, want) in [
        (
            json!({"artifact_id": "art-1", "title": "t"}),
            "artifact_version.title",
        ),
        (
            json!({"artifact_id": "art-1", "summary": "s"}),
            "artifact_version.summary",
        ),
        (
            json!({"artifact_id": "art-1", "metadata": [{"name": "k", "value": "v"}]}),
            "artifact_version.metadata",
        ),
        (
            json!({
                "artifact_id": "art-1",
                "links": [{"relation": "source", "entity_type": "run", "entity_id": "run-1"}],
            }),
            "links",
        ),
    ] {
        let mut mock = MockArtifactServiceImpl::new();
        mock.expect_update_artifact()
            .withf(move |req| req.get_ref().update_mask.as_ref().unwrap().paths == [want])
            .returning(|_| {
                Ok(Response::new(UpdateArtifactResponse {
                    artifact: Some(sample_artifact()),
                }))
            });
        let (server, _h) = server_with_mock(mock, true).await;
        first_result(
            update_one(&server, item)
                .await
                .unwrap_or_else(|err| panic!("{want}: {err:?}")),
        );
    }
}

#[tokio::test]
async fn update_artifact_requires_an_id_and_something_to_change() {
    let (server, _h) = server_with_mock(MockArtifactServiceImpl::new(), true).await;
    for item in [
        json!({"artifact_id": "  ", "title": "Renamed"}),
        json!({"artifact_id": "art-1"}),
    ] {
        let err = update_one(&server, item).await.expect_err("rejected");
        assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    }
}

#[tokio::test]
async fn create_artifact_validates_storage_and_links() {
    for params in [
        CreateArtifactItem {
            storage_class: Some("structured".into()),
            ..Default::default()
        },
        CreateArtifactItem {
            storage_class: Some("unknown".into()),
            ..Default::default()
        },
        CreateArtifactItem {
            links: Some(vec![super::ArtifactLinkParam {
                relation: "attached_to".into(),
                entity_type: String::new(),
                entity_id: "conv-1".into(),
            }]),
            ..Default::default()
        },
        CreateArtifactItem {
            links: Some(vec![super::ArtifactLinkParam {
                relation: "attached_to".into(),
                entity_type: "conversation".into(),
                entity_id: String::new(),
            }]),
            ..Default::default()
        },
        CreateArtifactItem {
            links: Some(vec![super::ArtifactLinkParam {
                relation: "invalid".into(),
                entity_type: "conversation".into(),
                entity_id: "conv-1".into(),
            }]),
            ..Default::default()
        },
        CreateArtifactItem {
            links: Some(vec![super::ArtifactLinkParam {
                relation: "attached_to".into(),
                entity_type: "conversations".into(),
                entity_id: "conv-1".into(),
            }]),
            ..Default::default()
        },
    ] {
        let (server, _h) = server_with_mock(MockArtifactServiceImpl::new(), true).await;
        let err = server
            .create_artifact_item(&crate::test_util::request_context(), Parameters(params))
            .await
            .expect_err("invalid storage input");
        assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    }
}

#[tokio::test]
async fn create_artifact_sends_generic_fields() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_create_artifact()
        .withf(|request| {
            let request = request.get_ref();
            request.storage_class == Some(ArtifactStorageClass::Blob as i32)
                && request.created_via == Some(ArtifactCreatedVia::Agent as i32)
                && request.metadata.len() == 1
                && request.links.len() == 1
                && request.links[0].relation == ArtifactLinkRelation::AttachedTo as i32
                && request.links[0].entity_type == ArtifactEntityType::Conversation as i32
                && request.links[0].entity_id == "conv-1"
        })
        .returning(|_| {
            Ok(Response::new(CreateArtifactResponse {
                artifact: Some(sample_with(
                    |artifact| artifact.storage_class = ArtifactStorageClass::Blob as i32,
                    |_| {},
                )),
            }))
        });

    let (server, _h) = server_with_mock(mock, true).await;
    server
        .create_artifact_item(
            &crate::test_util::request_context(),
            Parameters(CreateArtifactItem {
                storage_class: Some("blob".into()),
                created_via: Some("agent".into()),
                metadata: Some(vec![MetadataEntry {
                    name: "source".into(),
                    value: MetadataScalar::String("computed".into()),
                }]),
                links: Some(vec![super::ArtifactLinkParam {
                    relation: "attached_to".into(),
                    entity_type: "conversation".into(),
                    entity_id: "conv-1".into(),
                }]),
                ..Default::default()
            }),
        )
        .await
        .expect("create");
}

#[tokio::test]
async fn create_artifact_happy_path() {
    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_create_artifact()
        .withf(|request| request.get_ref().created_via.is_none())
        .returning(|_| {
            Ok(Response::new(CreateArtifactResponse {
                artifact: Some(sample_artifact()),
            }))
        });

    let (server, _h) = server_with_mock(mock, true).await;
    let resp = server
        .create_artifact_item(
            &crate::test_util::request_context(),
            Parameters(CreateArtifactItem {
                title: Some("report".into()),
                conversation_id: Some("conv-1".into()),
                ..Default::default()
            }),
        )
        .await
        .expect("create");
    let body = structured(resp);
    assert_eq!(body["artifact"]["artifactId"], "art-1");
    assert!(body["artifact"].get("download_url").is_none());
    assert_eq!(
        body["artifact_url"],
        "https://app.test.local/artifacts/art-1"
    );
    assert_eq!(body["name"], "report");
    // The chat host relays artifacts by matching this text.
    assert_eq!(body["next_step"], "Created artifact art-1 version 1.");
}

#[tokio::test]
async fn create_artifact_with_file_path_uploads_and_returns_the_refreshed_artifact() {
    use std::io::Write as _;

    use crate::client_event::start_http_server;
    use crate::service::remote_files::{RemoteFileUploader, RestConfig};

    let dir = tempdir::TempDir::new("artifact-tool-upload").unwrap();
    let path = dir.path().join("report.md");
    std::fs::File::create(&path)
        .unwrap()
        .write_all(b"# Battery Report\n")
        .unwrap();

    let (rest_uri, rest_server) = start_http_server(
        b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}"
            .to_vec(),
    )
    .await;

    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_create_artifact().returning(|_| {
        Ok(Response::new(CreateArtifactResponse {
            artifact: Some(sample_artifact()),
        }))
    });
    // The refresh after the upload returns the version with its file fields.
    mock.expect_get_artifact().returning(|_| {
        Ok(Response::new(GetArtifactResponse {
            artifact: Some(sample_with(
                |_| {},
                |version| {
                    version.remote_file_id = Some("rf-1".into());
                    version.file_name = Some("report.md".into());
                },
            )),
        }))
    });
    let mut remote_files = MockRemoteFileServiceImpl::new();
    remote_files
        .expect_get_remote_file_download_url()
        .returning(|_| {
            Ok(Response::new(GetRemoteFileDownloadUrlResponse {
                download_url: "https://files.test.local/rf-1".into(),
            }))
        });

    let (server, _h) = server_with_mocks(mock, remote_files, true, true).await;
    let server = server.with_artifact_uploader(RemoteFileUploader::new(
        RestConfig::new(rest_uri, "test-key".into()),
        "1.2.3",
    ));

    let resp = server
        .create_artifact_item(
            &crate::test_util::request_context(),
            Parameters(CreateArtifactItem {
                title: Some("report".into()),
                summary: None,
                conversation_id: None,
                file_path: Some(path.to_string_lossy().into_owned()),
                ..Default::default()
            }),
        )
        .await
        .expect("create with file");

    let request = String::from_utf8(rest_server.await.unwrap()).unwrap();
    assert!(request.contains("name=\"entityId\""));
    assert!(request.contains("ver-1"));
    assert!(request.contains("# Battery Report"));

    let artifact = structured_field(resp.clone(), "artifact");
    assert_eq!(artifact["remoteFileId"], "rf-1");
    assert_eq!(artifact["fileName"], "report.md");
    assert_eq!(artifact["download_url"], "https://files.test.local/rf-1");
    assert!(structured(resp).get("warning").is_none());
}

#[tokio::test]
async fn create_artifact_rejects_an_empty_file_path() {
    let (server, _h) = server_with_mock(MockArtifactServiceImpl::new(), true).await;
    let err = server
        .create_artifact_item(
            &crate::test_util::request_context(),
            Parameters(CreateArtifactItem {
                title: None,
                summary: None,
                conversation_id: None,
                file_path: Some("   ".into()),
                ..Default::default()
            }),
        )
        .await
        .expect_err("empty file_path");
    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[tokio::test]
async fn create_artifact_names_the_created_artifact_when_the_upload_fails() {
    use std::io::Write as _;

    use crate::client_event::start_http_server;
    use crate::service::remote_files::{RemoteFileUploader, RestConfig};

    let dir = tempdir::TempDir::new("artifact-tool-upload-fail").unwrap();
    let path = dir.path().join("report.md");
    std::fs::File::create(&path)
        .unwrap()
        .write_all(b"# Battery Report\n")
        .unwrap();

    let (rest_uri, rest_server) = start_http_server(
        b"HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            .to_vec(),
    )
    .await;

    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_create_artifact().returning(|_| {
        Ok(Response::new(CreateArtifactResponse {
            artifact: Some(sample_artifact()),
        }))
    });

    let (server, _h) = server_with_mocks(mock, MockRemoteFileServiceImpl::new(), true, true).await;
    let server = server.with_artifact_uploader(RemoteFileUploader::new(
        RestConfig::new(rest_uri, "test-key".into()),
        "1.2.3",
    ));

    let err = server
        .create_artifact_item(
            &crate::test_util::request_context(),
            Parameters(CreateArtifactItem {
                title: None,
                summary: None,
                conversation_id: None,
                file_path: Some(path.to_string_lossy().into_owned()),
                ..Default::default()
            }),
        )
        .await
        .expect_err("upload failed");
    rest_server.await.unwrap();

    let message = format!("{err:?}");
    assert!(message.contains("art-1"), "{message}");
    assert!(
        message.contains("do NOT create the artifact again"),
        "{message}"
    );
}

#[tokio::test]
async fn create_artifact_with_file_path_says_so_when_the_download_link_is_missing() {
    use std::io::Write as _;

    use crate::client_event::start_http_server;
    use crate::service::remote_files::{RemoteFileUploader, RestConfig};

    let dir = tempdir::TempDir::new("artifact-tool-upload-nolink").unwrap();
    let path = dir.path().join("report.md");
    std::fs::File::create(&path)
        .unwrap()
        .write_all(b"# Battery Report\n")
        .unwrap();

    let (rest_uri, rest_server) = start_http_server(
        b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}"
            .to_vec(),
    )
    .await;

    let mut mock = MockArtifactServiceImpl::new();
    mock.expect_create_artifact().returning(|_| {
        Ok(Response::new(CreateArtifactResponse {
            artifact: Some(sample_artifact()),
        }))
    });
    // The post-upload refresh fails, so the response has no file fields or link.
    mock.expect_get_artifact()
        .returning(|_| Err(tonic::Status::not_found("gone")));

    let (server, _h) = server_with_mocks(mock, MockRemoteFileServiceImpl::new(), true, true).await;
    let server = server.with_artifact_uploader(RemoteFileUploader::new(
        RestConfig::new(rest_uri, "test-key".into()),
        "1.2.3",
    ));

    let resp = server
        .create_artifact_item(
            &crate::test_util::request_context(),
            Parameters(CreateArtifactItem {
                title: Some("report".into()),
                summary: None,
                conversation_id: None,
                file_path: Some(path.to_string_lossy().into_owned()),
                ..Default::default()
            }),
        )
        .await
        .expect("upload succeeded even though the refresh failed");
    rest_server.await.unwrap();

    let artifact = structured_field(resp.clone(), "artifact");
    assert!(artifact.get("download_url").is_none());
    let warning = structured_field(resp, "warning");
    assert!(
        warning
            .as_str()
            .unwrap()
            .contains("call `download_artifact`"),
        "{warning}"
    );
}
