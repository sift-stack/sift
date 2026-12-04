use rmcp::{
    ErrorData,
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    tool, tool_router,
};
use rmcp::{RoleServer, service::RequestContext};
use serde::Deserialize;
use sift_rs::artifacts::v1::{
    ArtifactCreatedVia, ArtifactEntityType, ArtifactLinkInput, ArtifactLinkRelation,
    ArtifactStorageClass, ArtifactVersion,
};

use crate::{
    error::{self, from_anyhow},
    server::{SiftMcpCore, SiftMcpLocalServer},
    service::artifacts::{ArtifactView, CreateArtifactInput, UpdateArtifactInput, UpdatePath},
    tool::{
        common::{
            MetadataEntry,
            bulk::{BulkItems, Op},
            require_non_empty,
        },
        core::artifacts::{artifact_url_for, artifact_view_value, display_name},
    },
};

#[cfg(test)]
mod test;

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct CreateArtifactItem {
    title: Option<String>,
    summary: Option<String>,
    conversation_id: Option<String>,
    storage_class: Option<String>,
    created_via: Option<String>,
    metadata: Option<Vec<MetadataEntry>>,
    links: Option<Vec<ArtifactLinkParam>>,
    file_path: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct UpdateArtifactItem {
    artifact_id: String,
    title: Option<String>,
    summary: Option<String>,
    metadata: Option<Vec<MetadataEntry>>,
    links: Option<Vec<ArtifactLinkParam>>,
    file_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ArtifactLinkParam {
    relation: String,
    entity_type: String,
    entity_id: String,
}

fn parse_storage_class(value: Option<String>) -> Result<Option<ArtifactStorageClass>, ErrorData> {
    let Some(value) = value else {
        return Ok(None);
    };
    let lowered = value.trim().to_ascii_lowercase();
    match lowered.as_str() {
        "" => Ok(None),
        "file" | "artifact_storage_class_file" => Ok(Some(ArtifactStorageClass::File)),
        "blob" | "artifact_storage_class_blob" => Ok(Some(ArtifactStorageClass::Blob)),
        other => Err(ErrorData::invalid_params(
            format!("unknown `storage_class` `{other}`; expected `file` or `blob`"),
            None,
        )),
    }
}

fn parse_created_via(value: Option<String>) -> Result<Option<ArtifactCreatedVia>, ErrorData> {
    let Some(value) = value else {
        return Ok(None);
    };
    let lowered = value.trim().to_ascii_lowercase();
    match lowered.as_str() {
        "" => Ok(None),
        "agent" | "artifact_created_via_agent" => Ok(Some(ArtifactCreatedVia::Agent)),
        "canvas" | "artifact_created_via_canvas" => Ok(Some(ArtifactCreatedVia::Canvas)),
        "upload" | "artifact_created_via_upload" => Ok(Some(ArtifactCreatedVia::Upload)),
        other => Err(ErrorData::invalid_params(
            format!("unknown `created_via` `{other}`; expected `agent`, `canvas`, or `upload`"),
            None,
        )),
    }
}

fn parse_entity_type(value: String) -> Result<ArtifactEntityType, ErrorData> {
    let lowered = value.trim().to_ascii_lowercase();
    match lowered.as_str() {
        "conversation" | "artifact_entity_type_conversation" => {
            Ok(ArtifactEntityType::Conversation)
        }
        "canvas" | "artifact_entity_type_canvas" => Ok(ArtifactEntityType::Canvas),
        "run" | "artifact_entity_type_run" => Ok(ArtifactEntityType::Run),
        "asset" | "artifact_entity_type_asset" => Ok(ArtifactEntityType::Asset),
        "artifact" | "artifact_entity_type_artifact" => Ok(ArtifactEntityType::Artifact),
        "tool_use" | "artifact_entity_type_tool_use" => Ok(ArtifactEntityType::ToolUse),
        other => Err(ErrorData::invalid_params(
            format!(
                "unknown link `entity_type` `{other}`; expected `conversation`, `canvas`, `run`, `asset`, `artifact`, or `tool_use`"
            ),
            None,
        )),
    }
}

fn parse_link_relation(value: String) -> Result<ArtifactLinkRelation, ErrorData> {
    let lowered = value.trim().to_ascii_lowercase();
    match lowered.as_str() {
        "attached_to" | "artifact_link_relation_attached_to" => {
            Ok(ArtifactLinkRelation::AttachedTo)
        }
        "source" | "artifact_link_relation_source" => Ok(ArtifactLinkRelation::Source),
        "derived_from" | "artifact_link_relation_derived_from" => {
            Ok(ArtifactLinkRelation::DerivedFrom)
        }
        other => Err(ErrorData::invalid_params(
            format!(
                "unknown link `relation` `{other}`; expected `attached_to`, `source`, or `derived_from`"
            ),
            None,
        )),
    }
}

fn normalized_file_path(file_path: Option<String>) -> Result<Option<String>, ErrorData> {
    match file_path.as_deref() {
        Some(path) if path.trim().is_empty() => Err(ErrorData::invalid_params(
            "`file_path` must not be empty when set",
            None,
        )),
        _ => Ok(file_path),
    }
}

fn parse_links(links: Option<Vec<ArtifactLinkParam>>) -> Result<Vec<ArtifactLinkInput>, ErrorData> {
    links
        .unwrap_or_default()
        .into_iter()
        .map(|link| {
            if link.entity_id.trim().is_empty() {
                return Err(ErrorData::invalid_params(
                    "link `entity_id` must not be empty",
                    None,
                ));
            }
            Ok(ArtifactLinkInput {
                relation: parse_link_relation(link.relation)? as i32,
                entity_type: parse_entity_type(link.entity_type)? as i32,
                entity_id: link.entity_id,
            })
        })
        .collect()
}

fn validate_update_artifact(item: &UpdateArtifactItem) -> Result<(), ErrorData> {
    require_non_empty("artifact_id", &item.artifact_id)?;
    let file_path = normalized_file_path(item.file_path.clone())?;
    let links = parse_links(item.links.clone())?;
    if item.title.is_none()
        && item.summary.is_none()
        && item.metadata.is_none()
        && links.is_empty()
        && file_path.is_none()
    {
        return Err(ErrorData::invalid_params(
            "pass at least one of `title`, `summary`, `metadata`, `links`, or `file_path`",
            None,
        ));
    }
    if let Some(path) = file_path {
        let metadata = std::fs::metadata(&path).map_err(|error| {
            ErrorData::invalid_params(format!("invalid `file_path` `{path}`: {error}"), None)
        })?;
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 1024 * 1024 * 1024 {
            return Err(ErrorData::invalid_params(
                "`file_path` must name a regular, non-empty file up to 1 GiB",
                None,
            ));
        }
    }
    Ok(())
}

/// A warning when the artifact has file content but no download link came back, so
/// the caller does not tell the user the file is missing.
fn download_warning(artifact: &ArtifactView, uploaded: bool) -> Option<&'static str> {
    let has_file = uploaded || artifact.version().remote_file_id.is_some();
    (has_file && artifact.download_url.is_none()).then_some(
        "The file content is stored, but its download link could not be fetched; call \
         `download_artifact` for the link.",
    )
}

/// One bulk write result: the artifact, the name the UI shows for it, its Sift link, a
/// one-line `next_step`, and a `warning` when one applies.
fn artifact_result(
    server: &SiftMcpCore,
    artifact: &ArtifactView,
    next_step: String,
    warning: Option<&str>,
) -> error::McpResult {
    let mut body = serde_json::json!({
        "artifact": artifact_view_value(artifact)?,
        "name": display_name(artifact),
        "artifact_url": artifact_url_for(server, &artifact.artifact_id(), None),
        "next_step": next_step,
    });
    if let Some(warning) = warning {
        body["warning"] = warning.into();
    }
    Ok(CallToolResult::structured(body))
}

#[tool_router(router = artifacts_router, vis = "pub(crate)")]
impl SiftMcpLocalServer {
    #[tool(
        name = "create_artifact",
        description = "
            Create one or more NEW artifacts. Each can carry a local file.

            This tool only creates. To change an artifact that already exists, call `update_artifact`
            with its `artifact_id`; calling this one again mints a duplicate the user has to reconcile.

            Output:
              - `{ requested_count, selected_count, not_selected, created_count, successes, failures,
                not_attempted, next_step }`. `successes` holds `{ index, result }` per created item, where
                `index` is the item's zero-based position in `items`. `failures` holds `{ index, error,
                outcome_unknown }`. `not_attempted` lists items skipped after a backend-wide error. Any
                failure sets `isError`. Each `result` is:
                - `{ \"artifact\": Artifact, \"name\": string|null, \"artifact_url\": string|null, \"next_step\": string,
                  \"warning\"?: string }`. `name` is the title, or the file name when the title is blank. The
                  returned artifact is version 1, including `artifact_id`, `artifact_version_id`, and `version`.
                  When a file was uploaded it also carries `file_name`, `file_mime_type`, `remote_file_id`, and
                  a short-lived signed `download_url`. `artifact_url` is the artifact's Sift web link
                  (`<host>/artifacts/<artifact_id>`), or null when the host can't be derived. `warning`
                  appears when the file is stored but its download link could not be fetched.

            Parameters:
              - `items`: one object per artifact. Each item takes:
                - `title`: optional display title stored on the version.
                - `summary`: optional short description stored on the version.
                - `conversation_id`: optional. Links the new artifact to that conversation. The caller must be
                  the conversation\'s author.
                - `storage_class`: optional; `\"file\"` (default) or `\"blob\"`, matched case-insensitively. Proto names
                  are also accepted.
                - `created_via`: optional; `\"agent\"` (default), `\"canvas\"`, or `\"upload\"`, matched
                  case-insensitively. Proto names are also accepted.
                - `metadata`: optional list of `{ \"name\": \"<key>\", \"value\": <scalar> }` entries.
                - `links`: optional list of `{ \"relation\", \"entity_type\", \"entity_id\" }` entries. `relation`
                  accepts `\"attached_to\"`, `\"source\"`, or `\"derived_from\"`, plus proto names. `entity_type` accepts
                  `\"conversation\"`, `\"canvas\"`, `\"run\"`, `\"asset\"`, `\"artifact\"`, or `\"tool_use\"`, plus proto names.
                  Use `\"source\"` for what the artifact was built from, such as the `\"run\"` or `\"asset\"` whose data
                  it summarizes. `\"derived_from\"` is only for another artifact (`entity_type: \"artifact\"`);
                  the server rejects it for any other entity type. `\"attached_to\"` places the artifact where it
                  surfaces, such as a `\"conversation\"` or `\"canvas\"`; prefer `conversation_id` over an explicit
                  conversation link.
                - `file_path`: optional absolute or relative path of a local file to upload as this
                  version\'s content. The file streams to Sift\'s file store; its name and extension drive
                  the mime type and how the UI previews it. Regular, non-empty files up to 1 GiB.
                  Omit it to record metadata only (content can not be attached later to the same version).

            Access:
              - Needs `--allow-create`.

            Errors:
              - `INVALID_PARAMS` for unknown enum values, an empty link entity field, or an empty
                `conversation_id` / `file_path` when set.
              - `INVALID_REQUEST` if the server was launched without `--allow-create`.
              - `RESOURCE_NOT_FOUND` if the conversation is not visible to the caller.
              - `INTERNAL_ERROR` for upstream failures. When the message says the artifact was created but
                the upload failed, the version exists without content — report that to the user instead of
                calling `create_artifact` again, which would mint a duplicate.
              - `INVALID_PARAMS` before any write if `items` is empty or has more than 100 entries, or an
                item has an unknown field or fails local validation. The message names the item index.
              - Once writing starts, an item-specific error fails only that item. A backend-wide error
                stops the remaining items; earlier creates stay committed.

            Guidance:
              - This is a write. CONFIRM the title and destination conversation with the user before invoking.
              - Edits go through `update_artifact`; there is no edit-in-place path and no second create.
              - Use `storage_class: \"blob\"` for opaque intermediates.
              - To store JSON, such as a computed table, write it to a local `.json` file and pass it as
                `file_path`.
              - Leave `created_via` unset inside a Sift agent session; it defaults to `\"agent\"`.
              - One artifact per real deliverable. Do not create artifacts for intermediate scratch files.
              - Items run sequentially, one create per item; this is not an atomic batch. Never replay
                the whole call after a partial failure. Retry only failed items, and check any
                `outcome_unknown` item first, since its create may have committed.
              - Use one call with several items, not repeated calls, when creating several artifacts.
              - A failed item may still have created its artifact. List artifacts before retrying it.
        ",
        annotations(
            title = "artifacts/create_artifact",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
        )
    )]
    pub async fn create_artifact(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<CreateArtifactItem>>,
    ) -> error::McpResult {
        self.core.require_create()?;
        // An upload can fail after the artifact exists.
        self.core
            .bulk_write_partial(
                Op::Create,
                params.0,
                "artifact",
                Ok,
                |_| None,
                |item| self.create_artifact_item(&context, Parameters(item)),
            )
            .await
    }

    /// Create one item. Callers check access and validate the whole call first.
    pub(crate) async fn create_artifact_item(
        &self,
        context: &RequestContext<RoleServer>,
        params: Parameters<CreateArtifactItem>,
    ) -> error::McpResult {
        self.core.require_create()?;

        let Parameters(CreateArtifactItem {
            title,
            summary,
            conversation_id,
            storage_class,
            created_via,
            metadata,
            links,
            file_path,
        }) = params;

        if let Some(id) = conversation_id.as_deref()
            && id.trim().is_empty()
        {
            return Err(ErrorData::invalid_params(
                "`conversation_id` must not be empty when set",
                None,
            ));
        }
        let file_path = normalized_file_path(file_path)?;

        let storage_class = parse_storage_class(storage_class)?;
        let created_via = parse_created_via(created_via)?;
        let links = parse_links(links)?;
        let uploaded = file_path.is_some();

        let artifact = self
            .core
            .artifact_service
            .create_artifact(
                context,
                CreateArtifactInput {
                    title,
                    summary,
                    conversation_id,
                    storage_class,
                    created_via,
                    metadata: metadata
                        .unwrap_or_default()
                        .into_iter()
                        .map(Into::into)
                        .collect(),
                    links,
                },
                file_path.as_deref().map(std::path::Path::new),
            )
            .await
            .map_err(from_anyhow)?;

        let next_step = format!(
            "Created artifact {} version {}.",
            artifact.artifact_id(),
            artifact.version().version,
        );
        artifact_result(
            &self.core,
            &artifact,
            next_step,
            download_warning(&artifact, uploaded),
        )
    }

    #[tool(
        name = "update_artifact",
        description = "
            Write new versions of one or more existing artifacts, changing only what you pass. This is a WRITE.

            Every field you leave out keeps its current value, so a title-only edit does not have to
            resend the metadata or the file. That is the whole point of this tool: passing
            nothing for a field means `leave it alone`, never `blank it`.

            Output:
              - `{ requested_count, selected_count, not_selected, updated_count, successes, failures,
                not_attempted, next_step }`. Each success holds `{ index, result }`, each failure holds
                `{ index, error, outcome_unknown }`, and any failure sets `isError`. Each result is:
              - `{ \"artifact\": Artifact, \"name\": string|null, \"artifact_url\": string|null, \"next_step\": string,
                \"warning\"?: string }`. Same
                shape as `download_artifact`, resolved to the version this call wrote. `artifact_url` links
                the artifact rather than this version, so it keeps showing the latest. `warning` appears
                when the version has a file but its download link could not be fetched.

            Parameters:
              - `items`: one object per artifact. Each item takes the fields below.
              - `artifact_id`: required stable container id. Resolve it with `list_artifacts` if you only
                have a title.
              - `title`: new display title. Pass an empty string to leave the artifact showing its file name.
              - `summary`: new short description.
              - `metadata`: replaces the version's metadata with these `{ \"name\", \"value\" }` entries.
                Omit it to carry the current metadata forward; pass an empty list to clear it.
              - `links`: links to add at the new version, same shape as `create_artifact`. Existing
                `attached_to` links carry forward either way.
              - `file_path`: a local file whose bytes replace this artifact's content. The previous
                version's file is left on its own version; the new version gets this one.

            At least one of these must be set, since an update with nothing to change would write a
            version identical to the current one.

            Access:
              - Needs `--allow-destructive`: a new version changes what every linked conversation resolves to.

            Errors:
              - `INVALID_PARAMS` if `artifact_id` is empty, if nothing to change was passed, for an
                empty link entity field, or an empty `file_path`.
              - `INVALID_REQUEST` if the server was launched without `--allow-destructive`.
              - `RESOURCE_NOT_FOUND` if the artifact does not exist or is not visible to the caller.
              - `INTERNAL_ERROR` for upstream failures. When the message says the version was written but
                the upload failed, the version exists without content — report that instead of calling again.
              - `INVALID_PARAMS` before any write for empty or oversized `items`, duplicate targets, unknown
                item fields, or invalid items. The message names the item index.
              - Item-local errors fail only that item. Backend-wide errors stop remaining items.

            Guidance:
              - Items run sequentially; this is not an atomic batch. Never replay the whole call after a
                partial failure. Check `outcome_unknown` items before retrying, and never retry `not_selected` items.
              - This is how you refine an artifact. Do NOT call `create_artifact` again for an edit; that
                mints a duplicate the user has to reconcile.
              - Confirm the change with the user before calling.
        ",
        annotations(
            title = "artifacts/update_artifact",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
        )
    )]
    pub async fn update_artifact(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<UpdateArtifactItem>>,
    ) -> error::McpResult {
        self.core.require_destructive()?;
        // An upload can fail after the version is written.
        self.core
            .bulk_write_partial(
                Op::Update,
                params.0,
                "artifact",
                |mut item: UpdateArtifactItem| {
                    item.artifact_id = item.artifact_id.trim().to_owned();
                    validate_update_artifact(&item)?;
                    Ok(item)
                },
                |item| Some(item.artifact_id.clone()),
                |item| self.update_artifact_item(&context, item),
            )
            .await
    }

    async fn update_artifact_item(
        &self,
        context: &RequestContext<RoleServer>,
        item: UpdateArtifactItem,
    ) -> error::McpResult {
        let UpdateArtifactItem {
            artifact_id,
            title,
            summary,
            metadata,
            links,
            file_path,
        } = item;

        let mut version = ArtifactVersion::default();
        let mut update_mask = Vec::new();
        if let Some(title) = title {
            version.title = Some(title);
            update_mask.push(UpdatePath::Title);
        }
        if let Some(summary) = summary {
            version.summary = Some(summary);
            update_mask.push(UpdatePath::Summary);
        }
        if let Some(metadata) = metadata {
            version.metadata = metadata.into_iter().map(Into::into).collect();
            update_mask.push(UpdatePath::Metadata);
        }
        let links = parse_links(links)?;
        if !links.is_empty() {
            update_mask.push(UpdatePath::Links);
        }

        let uploaded = file_path.is_some();
        let artifact = self
            .core
            .artifact_service
            .update_artifact(
                context,
                UpdateArtifactInput {
                    artifact_id,
                    version,
                    links,
                    update_mask,
                },
                file_path.as_deref().map(std::path::Path::new),
            )
            .await
            .map_err(from_anyhow)?;

        let next_step = format!(
            "Wrote version {} of artifact {}.",
            artifact.version().version,
            artifact.artifact_id(),
        );
        artifact_result(
            &self.core,
            &artifact,
            next_step,
            download_warning(&artifact, uploaded),
        )
    }
}
