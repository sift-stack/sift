use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::header::USER_AGENT;
use rmcp::{RoleServer, service::RequestContext};
use sift_rs::remote_files::v1::{
    EntityType, GetRemoteFileDownloadUrlRequest, GetRemoteFileRequest, ListRemoteFilesRequest,
    ListRemoteFilesResponse, RemoteFile, remote_file_service_client::RemoteFileServiceClient,
};

use crate::ClientName;
use crate::grpc::GrpcChannelProvider;
use crate::policy::{RetryPolicy, with_retry};
use crate::service::common;

#[cfg(test)]
mod test;

const UPLOAD_PATH: &str = "/api/v0/remote-files/upload";
/// Bounds the requests one listing makes when pages come back empty or out of scope.
const MAX_LIST_PAGES: usize = 20;
/// Client-side cap on one uploaded file. The server allows more, but an
/// artifact version larger than this is almost certainly a mistake (raw data
/// belongs in ingestion, not artifacts).
pub const MAX_UPLOAD_BYTES: u64 = 1 << 30;
/// Matches the server's file-name length cap on remote files.
const MAX_FILE_NAME_BYTES: usize = 255;
/// Sent when the file extension maps to no known mime type. The server stores
/// whatever the part declares, and the UI needs a non-empty type to decide
/// how to present the file.
const FALLBACK_MIME: &str = "application/octet-stream";
/// Uploads stream from disk and can be large, so the request timeout is far
/// looser than the interactive-call default.
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Remote files on other entities (artifact versions, chat uploads, canvas
/// code) are not attachments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentEntityType {
    Run,
    Asset,
    Annotation,
    /// A comment on an annotation.
    AnnotationLog,
    TestReport,
    TestStep,
}

impl AttachmentEntityType {
    pub const ALL: [Self; 6] = [
        Self::Run,
        Self::Asset,
        Self::Annotation,
        Self::AnnotationLog,
        Self::TestReport,
        Self::TestStep,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Asset => "asset",
            Self::Annotation => "annotation",
            Self::AnnotationLog => "annotation_log",
            Self::TestReport => "test_report",
            Self::TestStep => "test_step",
        }
    }

    /// The filter compares against table names, not the `ENTITY_TYPE_*` rows carry.
    pub fn filter_value(self) -> &'static str {
        match self {
            Self::Run => "runs",
            Self::Asset => "assets",
            Self::Annotation => "annotations",
            Self::AnnotationLog => "annotation_logs",
            Self::TestReport => "test_reports",
            Self::TestStep => "test_steps",
        }
    }

    pub fn proto(self) -> EntityType {
        match self {
            Self::Run => EntityType::Run,
            Self::Asset => EntityType::Asset,
            Self::Annotation => EntityType::Annotation,
            Self::AnnotationLog => EntityType::AnnotationLog,
            Self::TestReport => EntityType::TestReport,
            Self::TestStep => EntityType::TestStep,
        }
    }

    pub fn from_proto(value: i32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|entity_type| entity_type.proto() as i32 == value)
    }
}

/// A caller filter such as `true) || (true` can widen the server's match past
/// the scope, so each row is checked again.
fn in_scope(
    file: &RemoteFile,
    entity_ids: &[String],
    entity_type: Option<AttachmentEntityType>,
) -> bool {
    let Some(file_type) = AttachmentEntityType::from_proto(file.entity_type) else {
        return false;
    };
    entity_type.is_none_or(|entity_type| entity_type == file_type)
        && (entity_ids.is_empty()
            || entity_ids
                .iter()
                .any(|id| id.trim().eq_ignore_ascii_case(&file.entity_id)))
}

fn attachment_filter(
    entity_ids: &[String],
    entity_type: Option<AttachmentEntityType>,
    filter: &str,
) -> String {
    let mut clauses = Vec::new();
    if !entity_ids.is_empty() {
        let ids = entity_ids
            .iter()
            .map(|id| format!("\"{}\"", common::cel_escape(id.trim())))
            .collect::<Vec<_>>()
            .join(", ");
        clauses.push(format!("entity_id in [{ids}]"));
    }
    match entity_type {
        Some(entity_type) => {
            clauses.push(format!("entity_type == \"{}\"", entity_type.filter_value()))
        }
        // The backend fails `entity_type in [...]` with an internal error.
        None => clauses.push(format!(
            "({})",
            AttachmentEntityType::ALL
                .iter()
                .map(|entity_type| format!("entity_type == \"{}\"", entity_type.filter_value()))
                .collect::<Vec<_>>()
                .join(" || ")
        )),
    }
    let filter = filter.trim();
    if !filter.is_empty() {
        clauses.push(format!("({filter})"));
    }
    clauses.join(" && ")
}

#[derive(Clone)]
pub struct RemoteFileService {
    channel_provider: Arc<dyn GrpcChannelProvider>,
    policy: RetryPolicy,
}

impl RemoteFileService {
    pub fn new(channel_provider: Arc<dyn GrpcChannelProvider>, policy: RetryPolicy) -> Self {
        Self {
            channel_provider,
            policy,
        }
    }

    /// Older backends repeat rows for later page tokens, so paging stops at a
    /// page of only repeats. A page can be empty but carry a token when the
    /// caller can't view its files, so paging continues past it.
    #[allow(clippy::too_many_arguments)]
    pub async fn list_attachments(
        &self,
        context: &RequestContext<RoleServer>,
        entity_ids: Vec<String>,
        entity_type: Option<AttachmentEntityType>,
        filter: String,
        order_by: Option<String>,
        limit: Option<u32>,
        organization_id: Option<String>,
    ) -> Result<common::Page<RemoteFile>> {
        let (page_size, record_limit) = common::paging(limit);
        let filter = attachment_filter(&entity_ids, entity_type, &filter);
        let order_by = order_by.unwrap_or_default();
        let organization_id = organization_id.unwrap_or_default();

        let mut page_token = String::new();
        let mut seen = HashSet::new();
        let mut results = Vec::new();
        let mut has_more = false;

        for page in 1..=MAX_LIST_PAGES {
            let channel_provider = Arc::clone(&self.channel_provider);
            let filter = filter.clone();
            let order_by = order_by.clone();
            let organization_id = organization_id.clone();
            let token = page_token.clone();

            let resp = with_retry(&self.policy, move || {
                let channel = channel_provider.get(context);
                let filter = filter.clone();
                let order_by = order_by.clone();
                let organization_id = organization_id.clone();
                let token = token.clone();
                async move {
                    let mut client = RemoteFileServiceClient::new(channel);
                    client
                        .list_remote_files(ListRemoteFilesRequest {
                            page_size,
                            page_token: token,
                            filter,
                            order_by,
                            organization_id,
                        })
                        .await
                        .map(|resp| resp.into_inner())
                }
            })
            .await
            .context("failed to query file attachments")?;

            let ListRemoteFilesResponse {
                remote_files,
                next_page_token,
            } = resp;
            let page_was_empty = remote_files.is_empty();
            let mut new_files = remote_files
                .into_iter()
                .filter(|file| seen.insert(file.remote_file_id.clone()))
                .peekable();
            if !page_was_empty && new_files.peek().is_none() {
                has_more = !next_page_token.is_empty();
                break;
            }
            results.extend(new_files.filter(|file| in_scope(file, &entity_ids, entity_type)));

            if results.len() >= record_limit {
                has_more = results.len() > record_limit || !next_page_token.is_empty();
                break;
            }
            if next_page_token.is_empty() {
                break;
            }
            if page == MAX_LIST_PAGES {
                has_more = true;
                break;
            }
            page_token = next_page_token;
        }

        results.truncate(record_limit);
        Ok(common::Page {
            items: results,
            has_more,
        })
    }

    pub async fn get_remote_file(
        &self,
        context: &RequestContext<RoleServer>,
        remote_file_id: String,
    ) -> Result<RemoteFile> {
        let channel_provider = Arc::clone(&self.channel_provider);
        let resp = with_retry(&self.policy, move || {
            let channel = channel_provider.get(context);
            let remote_file_id = remote_file_id.clone();
            async move {
                let mut client = RemoteFileServiceClient::new(channel);
                client
                    .get_remote_file(GetRemoteFileRequest { remote_file_id })
                    .await
                    .map(|resp| resp.into_inner())
            }
        })
        .await
        .context("failed to get remote file")?;
        resp.remote_file.context("remote file response was empty")
    }

    pub async fn download_url(
        &self,
        context: &RequestContext<RoleServer>,
        remote_file_id: String,
    ) -> Result<String> {
        let channel_provider = Arc::clone(&self.channel_provider);
        let resp = with_retry(&self.policy, move || {
            let channel = channel_provider.get(context);
            let remote_file_id = remote_file_id.clone();
            async move {
                let mut client = RemoteFileServiceClient::new(channel);
                client
                    .get_remote_file_download_url(GetRemoteFileDownloadUrlRequest {
                        remote_file_id,
                    })
                    .await
                    .map(|resp| resp.into_inner())
            }
        })
        .await
        .context("failed to get remote file download url")?;
        if resp.download_url.is_empty() {
            bail!("download url response was empty");
        }
        Ok(resp.download_url)
    }
}

/// Uploads local files to the remote-files store over the REST multipart
/// endpoint, attaching each to one entity (for artifacts: entity type
/// `artifact_versions`, entity id = the version's id).
#[derive(Clone)]
pub struct RemoteFileUploader {
    client: reqwest::Client,
    endpoint: String,
    api_key: String,
    user_agent: String,
}

/// REST endpoint and credential for calls the gRPC surface does not offer.
/// Today that is one thing: the multipart remote-file upload that gives an
/// artifact version its bytes.
#[derive(Clone)]
pub struct RestConfig {
    pub rest_uri: String,
    pub api_key: String,
    pub client_name: ClientName,
}

impl RemoteFileUploader {
    pub fn new(config: RestConfig, cli_version: &str) -> Self {
        Self {
            client: reqwest::Client::new(),
            endpoint: format!("{}{UPLOAD_PATH}", config.rest_uri.trim_end_matches('/')),
            api_key: config.api_key,
            user_agent: format!("{}/{cli_version}", config.client_name.as_str()),
        }
    }

    /// Streams one local file into remote_files as the bytes of an artifact
    /// version. The part declares a mime type derived from the file extension
    /// (the server's own extension table is small and misses `.md`, `.py`,
    /// `.parquet`, ...), and the server binds the row to the version.
    pub async fn upload_artifact_version_file(
        &self,
        organization_id: &str,
        artifact_version_id: &str,
        path: &Path,
    ) -> Result<()> {
        let file_name = Self::validate_upload_path(path).await?;

        let file = tokio::fs::File::open(path)
            .await
            .with_context(|| format!("failed to open `{}`", path.display()))?;
        let size = file
            .metadata()
            .await
            .with_context(|| format!("failed to stat `{}`", path.display()))?
            .len();

        let mime_type = Self::mime_type_for(&file_name);
        let part = reqwest::multipart::Part::stream_with_length(reqwest::Body::from(file), size)
            .file_name(file_name)
            .mime_str(&mime_type)
            .with_context(|| format!("invalid mime type `{mime_type}`"))?;
        let form = reqwest::multipart::Form::new()
            .text("organizationId", organization_id.to_string())
            .text("entityId", artifact_version_id.to_string())
            .text("entityType", "artifact_versions")
            .part("file", part);

        let response = self
            .client
            .post(&self.endpoint)
            .timeout(UPLOAD_TIMEOUT)
            .bearer_auth(&self.api_key)
            .header(USER_AGENT, &self.user_agent)
            .multipart(form)
            .send()
            .await
            .context("failed to reach the remote-file upload endpoint")?;

        let status = response.status();
        if !status.is_success() {
            let detail = response.text().await.unwrap_or_default();
            let detail = detail.chars().take(512).collect::<String>();
            bail!("remote-file upload returned HTTP {status}: {detail}");
        }
        Ok(())
    }

    /// Mime type to declare for a file name, from its extension. Unknown or
    /// missing extensions get [`FALLBACK_MIME`] rather than an empty type.
    pub fn mime_type_for(file_name: &str) -> String {
        mime_guess::from_path(file_name)
            .first_raw()
            .unwrap_or(FALLBACK_MIME)
            .to_owned()
    }

    /// Checks the path points at a regular, non-empty-named, size-capped file and
    /// returns its file name.
    async fn validate_upload_path(path: &Path) -> Result<String> {
        let metadata = tokio::fs::metadata(path)
            .await
            .with_context(|| format!("`{}` does not exist or is not readable", path.display()))?;
        if !metadata.is_file() {
            bail!("`{}` is not a regular file", path.display());
        }
        if metadata.len() == 0 {
            bail!("`{}` is empty; artifacts need content", path.display());
        }
        if metadata.len() > MAX_UPLOAD_BYTES {
            bail!(
                "`{}` is {} bytes, above the {} byte artifact limit",
                path.display(),
                metadata.len(),
                MAX_UPLOAD_BYTES
            );
        }
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .filter(|name| !name.is_empty())
            .with_context(|| format!("`{}` has no usable file name", path.display()))?;
        if file_name.len() > MAX_FILE_NAME_BYTES {
            bail!("file name `{file_name}` exceeds {MAX_FILE_NAME_BYTES} bytes");
        }
        Ok(file_name)
    }
}

impl RestConfig {
    pub fn new(rest_uri: String, api_key: String) -> Self {
        Self {
            rest_uri,
            api_key,
            client_name: ClientName::default(),
        }
    }
}
