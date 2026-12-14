use rmcp::{
    ErrorData, RoleServer,
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool, tool_router,
};
use serde::Deserialize;
use sift_rs::artifacts::v1::{
    ArtifactCreatedVia, ArtifactEntityType, ArtifactLinkInput, ArtifactLinkRelation,
    ArtifactStorageClass, ArtifactVersion,
};

use crate::{
    error::{self, from_anyhow},
    server::SiftMcpHttpServer,
    service::artifacts::{ArtifactView, CreateArtifactInput, UpdateArtifactInput, UpdatePath},
    tool::{
        common::{
            MetadataEntry,
            bulk::{BulkItems, Op, write_outcome_unknown},
            require_non_empty,
        },
        core::artifacts::{artifact_url_for, artifact_view_value, display_name},
    },
};

#[cfg(test)]
mod test;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StorageClass {
    File,
    Blob,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CreatedVia {
    Agent,
    Canvas,
    Upload,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    AttachedTo,
    Source,
    DerivedFrom,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    Conversation,
    Canvas,
    Run,
    Asset,
    Artifact,
    ToolUse,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Link {
    relation: Relation,
    entity_type: EntityType,
    entity_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateArtifactItem {
    title: Option<String>,
    summary: Option<String>,
    conversation_id: Option<String>,
    storage_class: Option<StorageClass>,
    created_via: Option<CreatedVia>,
    metadata: Option<Vec<MetadataEntry>>,
    links: Option<Vec<Link>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateArtifactItem {
    artifact_id: String,
    title: Option<String>,
    summary: Option<String>,
    metadata: Option<Vec<MetadataEntry>>,
    links: Option<Vec<Link>>,
}

fn links(values: Option<Vec<Link>>) -> Result<Vec<ArtifactLinkInput>, ErrorData> {
    values
        .unwrap_or_default()
        .into_iter()
        .map(|link| {
            require_non_empty("link entity_id", &link.entity_id)?;
            Ok(ArtifactLinkInput {
                relation: match link.relation {
                    Relation::AttachedTo => ArtifactLinkRelation::AttachedTo,
                    Relation::Source => ArtifactLinkRelation::Source,
                    Relation::DerivedFrom => ArtifactLinkRelation::DerivedFrom,
                } as i32,
                entity_type: match link.entity_type {
                    EntityType::Conversation => ArtifactEntityType::Conversation,
                    EntityType::Canvas => ArtifactEntityType::Canvas,
                    EntityType::Run => ArtifactEntityType::Run,
                    EntityType::Asset => ArtifactEntityType::Asset,
                    EntityType::Artifact => ArtifactEntityType::Artifact,
                    EntityType::ToolUse => ArtifactEntityType::ToolUse,
                } as i32,
                entity_id: link.entity_id,
            })
        })
        .collect()
}

impl CreateArtifactItem {
    fn into_input(self) -> Result<CreateArtifactInput, ErrorData> {
        if let Some(id) = &self.conversation_id {
            require_non_empty("conversation_id", id)?;
        }
        Ok(CreateArtifactInput {
            title: self.title,
            summary: self.summary,
            conversation_id: self.conversation_id,
            storage_class: self.storage_class.map(|class| match class {
                StorageClass::File => ArtifactStorageClass::File,
                StorageClass::Blob => ArtifactStorageClass::Blob,
            }),
            created_via: self.created_via.map(|via| match via {
                CreatedVia::Agent => ArtifactCreatedVia::Agent,
                CreatedVia::Canvas => ArtifactCreatedVia::Canvas,
                CreatedVia::Upload => ArtifactCreatedVia::Upload,
            }),
            metadata: self
                .metadata
                .unwrap_or_default()
                .into_iter()
                .map(Into::into)
                .collect(),
            links: links(self.links)?,
        })
    }
}

impl UpdateArtifactItem {
    fn into_input(self) -> Result<UpdateArtifactInput, ErrorData> {
        let artifact_id = self.artifact_id.trim().to_owned();
        require_non_empty("artifact_id", &artifact_id)?;
        let mut version = ArtifactVersion::default();
        let mut update_mask = Vec::new();
        if let Some(title) = self.title {
            version.title = Some(title);
            update_mask.push(UpdatePath::Title);
        }
        if let Some(summary) = self.summary {
            version.summary = Some(summary);
            update_mask.push(UpdatePath::Summary);
        }
        if let Some(metadata) = self.metadata {
            version.metadata = metadata.into_iter().map(Into::into).collect();
            update_mask.push(UpdatePath::Metadata);
        }
        let links = links(self.links)?;
        if !links.is_empty() {
            update_mask.push(UpdatePath::Links);
        }
        if update_mask.is_empty() {
            return Err(ErrorData::invalid_params(
                "pass title, summary, metadata or a nonempty links list",
                None,
            ));
        }
        Ok(UpdateArtifactInput {
            artifact_id,
            version,
            links,
            update_mask,
        })
    }
}

fn result(server: &SiftMcpHttpServer, artifact: ArtifactView) -> error::McpResult {
    let value = artifact_view_value(&artifact).map_err(|mut error| {
        let guidance = "The backend returned a successful artifact write, but its result could not be serialized. Preserve these IDs and inspect the stored artifact/version. Do not automatically repeat this write.";
        let data = error.data.get_or_insert_with(|| serde_json::json!({}));
        let artifact_id = artifact.artifact_id();
        if !artifact_id.is_empty() {
            data["artifact_id"] = serde_json::json!(artifact_id);
        }
        let artifact_version_id = artifact.version().artifact_version_id;
        if !artifact_version_id.is_empty() {
            data["artifact_version_id"] = serde_json::json!(artifact_version_id);
        }
        data["retry_safe"] = serde_json::json!(false);
        data["guidance"] = serde_json::json!(guidance);
        error
    })?;
    let mut body = serde_json::json!({
        "artifact": value,
        "name": display_name(&artifact),
        "artifact_url": artifact_url_for(&server.core, &artifact.artifact_id(), None),
        "next_step": "Artifact metadata/version written. Preserve these IDs; do not replay this write automatically.",
    });
    if artifact.version().remote_file_id.is_some() && artifact.download_url.is_none() {
        body["warning"] = serde_json::json!(
            "Existing file content is retained, but its download URL was unavailable; use download_artifact later."
        );
    }
    Ok(CallToolResult::structured(body))
}

fn write_error(error: anyhow::Error) -> ErrorData {
    let detail = error
        .downcast_ref::<tonic::Status>()
        .map(|status| status.message().to_owned())
        .unwrap_or_else(|| error.to_string());
    let mut error = from_anyhow(error);
    if !write_outcome_unknown(&error) {
        return error;
    }
    let guidance = "Do not automatically repeat this artifact write or change its arguments to retry. It may already have created an artifact/version; inspect backend state and preserve successful IDs first.";
    error.message = format!("Artifact write failed: {detail}. {guidance}").into();
    let data = error.data.get_or_insert_with(|| serde_json::json!({}));
    data["guidance"] = serde_json::json!(guidance);
    data["retry_safe"] = serde_json::json!(false);
    error
}

#[tool_router(router = http_artifacts_router, vis = "pub(crate)")]
impl SiftMcpHttpServer {
    #[tool(
        name = "create_artifact",
        description = "Create artifact metadata and links using items (1–100), with optional selected_indices. This writes backend state. title, summary, conversation_id, storage_class (file/blob), created_via (agent/canvas/upload), metadata and links are supported. Backend authorization decides access and attribution. No file_path, file bytes, remote_file_id, structured payload or uploads are accepted. The backend no longer supports STRUCTURED/payload. Confirm the intended metadata/destination before writing. Items are sequential and non-atomic; writes run once. Preserve successes and check outcome_unknown items before any retry; never replay the whole batch. Use update_artifact for later edits.",
        annotations(
            title = "artifacts/create_artifact",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false
        )
    )]
    pub async fn create_artifact(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<CreateArtifactItem>>,
    ) -> error::McpResult {
        self.core.require_create()?;
        self.core
            .bulk_write(
                Op::Create,
                params.0,
                "artifact",
                CreateArtifactItem::into_input,
                |_| None,
                |input| async {
                    let artifact = self
                        .core
                        .artifact_service
                        .create_artifact(&context, input, None)
                        .await
                        .map_err(write_error)?;
                    result(self, artifact)
                },
            )
            .await
    }

    #[tool(
        name = "update_artifact",
        description = "Write new artifact versions changing only the supplied metadata/links. Pass items (1–100), each with artifact_id and at least one of title, summary, metadata or a nonempty links list; optional selected_indices selects approved items. Omitted fields and existing file content are retained; metadata:[] explicitly clears metadata. Links are added using existing backend link semantics, not a replacement/clear operation. No file paths, file bytes, remote_file_id, structured payload or uploads. Confirm the update before writing. Writes run once, sequentially and non-atomically; preserve successful version IDs and check outcome_unknown failures instead of replaying the whole batch.",
        annotations(
            title = "artifacts/update_artifact",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false
        )
    )]
    pub async fn update_artifact(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<UpdateArtifactItem>>,
    ) -> error::McpResult {
        self.core.require_destructive()?;
        self.core
            .bulk_write(
                Op::Update,
                params.0,
                "artifact",
                UpdateArtifactItem::into_input,
                |input| Some(input.artifact_id.clone()),
                |input| async {
                    let artifact = self
                        .core
                        .artifact_service
                        .update_artifact(&context, input, None)
                        .await
                        .map_err(write_error)?;
                    result(self, artifact)
                },
            )
            .await
    }
}
