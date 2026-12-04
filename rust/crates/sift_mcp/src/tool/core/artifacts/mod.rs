use rmcp::{
    ErrorData,
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    tool, tool_router,
};
use rmcp::{RoleServer, service::RequestContext};
use serde::Deserialize;
use serde_json::Value;
use sift_rs::artifacts::v1::ArtifactDetails;

use crate::{
    error::{self, from_anyhow},
    server::SiftMcpCore,
    service::artifacts::ArtifactView,
    tool::common::{
        bulk::{BulkItems, Op},
        list_body, require_non_empty, to_values,
    },
};

#[cfg(test)]
pub(crate) mod test;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ArtifactListParams {
    conversation_id: Option<String>,
    include_archived: Option<bool>,
    filter: String,
    order_by: Option<String>,
    limit: Option<u32>,
    fields: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DownloadArtifactParams {
    artifact_id: String,
    artifact_version_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ArtifactVersionListParams {
    artifact_id: String,
    limit: Option<u32>,
    fields: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ArtifactArchiveItem {
    artifact_id: String,
}

/// The wire form splits an artifact across two messages, but `fields` projection
/// matches top-level keys only, so a caller reading `["title"]` needs them in one
/// object. Both halves publish `createdDate` and `artifactId`, so each key is
/// placed deliberately rather than merged.
fn artifact_value(details: &ArtifactDetails) -> Result<Value, ErrorData> {
    let mut flat = object_of(details.artifact_version.as_ref(), "artifact version")?;
    if let Some(created) = flat.remove("createdDate") {
        flat.insert("versionCreatedDate".to_string(), created);
    }
    for (key, value) in object_of(details.artifact.as_ref(), "artifact")? {
        if flat.insert(key.clone(), value).is_some() && key != "artifactId" {
            return Err(ErrorData::internal_error(
                format!("artifact and artifact version both published `{key}`"),
                None,
            ));
        }
    }
    Ok(Value::Object(flat))
}

fn object_of<T: serde::Serialize>(
    message: Option<&T>,
    what: &str,
) -> Result<serde_json::Map<String, Value>, ErrorData> {
    let Some(message) = message else {
        return Ok(serde_json::Map::new());
    };
    match serde_json::to_value(message)
        .map_err(|e| ErrorData::internal_error(format!("failed to serialize {what}: {e}"), None))?
    {
        Value::Object(map) => Ok(map),
        _ => Ok(serde_json::Map::new()),
    }
}

pub(crate) fn artifact_view_value(view: &ArtifactView) -> Result<Value, ErrorData> {
    let mut value = artifact_value(&view.details)?;
    if let (Value::Object(map), Some(url)) = (&mut value, view.download_url.as_ref()) {
        map.insert("download_url".to_string(), Value::String(url.clone()));
    }
    Ok(value)
}

/// Build the web URL for an artifact, pinned to `artifact_version_id` when set.
/// Returns `None` when `artifact_id` is empty or the host can't be derived, so
/// URL derivation never fails an operation.
pub(crate) fn artifact_url_for(
    server: &SiftMcpCore,
    artifact_id: &str,
    artifact_version_id: Option<&str>,
) -> Option<String> {
    if artifact_id.is_empty() {
        return None;
    }
    server
        .url_service
        .build_artifact_url(artifact_id, artifact_version_id)
        .ok()
}

/// The name the Sift UI shows for an artifact: its title, or its file name when
/// the title is blank.
pub(crate) fn display_name(artifact: &ArtifactView) -> Option<String> {
    let version = artifact.version();
    [version.title, version.file_name]
        .into_iter()
        .flatten()
        .find(|name| !name.trim().is_empty())
}

fn with_include_archived(filter: String, include_archived: bool) -> String {
    if !include_archived || filter.contains("include_archived") {
        return filter;
    }
    let filter = filter.trim();
    if filter.is_empty() {
        "include_archived == true".into()
    } else {
        format!("({filter}) && include_archived == true")
    }
}

#[tool_router(router = artifacts_router, vis = "pub(crate)")]
impl SiftMcpCore {
    #[tool(
        name = "list_artifacts",
        description = "
            List artifacts in the caller's organization, optionally restricted to those linked to one conversation.

            Artifacts are first-class versioned documents. Each list entry is the latest version of one
            artifact. Bytes are not returned; use `download_artifact` for a download URL when a version has
            uploaded files.

            Use CEL `filter` to narrow results and `order_by` to choose their order. The default order is
            `created_date` ascending. Pass `order_by: \"created_date desc\"` to reach the newest artifacts.

            Output:
              - `{ \"artifacts\": [Artifact, ...] }`. Each item includes `artifact_id`, `artifact_version_id`,
                `current_version_id`, `version`, `title`, `summary`, `storage_class`, `created_via`,
                `metadata`, `file_name`, `file_mime_type`, `remote_file_id`, `created_date`
                (the artifact's), `version_created_date` (this version's), and `archived_date` when set,
                plus an added `url` field with the artifact's Sift web link (`<host>/artifacts/<artifact_id>`).
                `url` is omitted when the host can't be derived. Present each artifact to the user as a
                Markdown link with its title as the text and `url` as the target.
              - `count`: how many items THIS response carries — read it instead of
                counting the array yourself. It is the size of the page you got back, not
                how many artifacts the caller has.
              - `has_more`: `true` when the service hit `limit` with matches left over, so
                this page is not the whole set. Never report `count` as a total while
                `has_more` is `true` — raise `limit` or scope with `conversation_id` and ask again.

            Parameters:
              - `conversation_id`: optional. When set, only artifacts linked to that conversation. When omitted,
                every artifact in the caller's organization.
              - `include_archived`: optional. Default `false` omits archived artifacts. Set `true` only when the
                user asks for archived ones.
              - `filter`: CEL expression. Pass an empty string to list everything.
                Filterable fields are `artifact_id`, `organization_id`, `created_by_user_id`,
                `storage_class`, `created_via`, `title`, `version`, `created_date`, `archived_date`,
                the `include_archived` directive, and `metadata[\"<key>\"]`. Enum comparisons use proto value
                names without the prefix, such as `storage_class == \"BLOB\"`. Do NOT echo the value
                you read back from a listing: the output carries the prefixed form
                (`ARTIFACT_STORAGE_CLASS_BLOB`), and filtering on that matches nothing and returns no
                error. Strip the enum prefix first. Use
                `created_by_user_id == \"<user id>\"` to narrow to one author.
                Links are also filterable with
                `links.exists(l, l.relation == \"ATTACHED_TO\" && l.entity_type == \"CONVERSATION\" &&
                l.entity_id == \"<id>\")`, but no tool returns an artifact's links, so bring the
                `entity_id` from the conversation, run, or asset you already have.
                When filtering or searching, use `title.matches(\"(?i)flight\")`, not `==`. Use `==` only for an
                exact value from a prior result. `contains`/`startsWith`/`endsWith` are case-SENSITIVE:
                `contains(\"Flight\")` silently misses `flight-report`.
              - `order_by`: optional comma-separated ordering over `created_date`, `archived_date`, `title`,
                and `version`. Fields sort ascending by default and accept a `desc` suffix. The default
                is `created_date` ascending.
              - `limit`: max items to return. Start at 50 and only raise it if the result is capped
                and you still need more. Values are clamped to `1..=200`; omitting it defaults to 50.
              - `fields`: optional array of field names to keep on each item, e.g.
                `[\"title\"]`. Omit it for the full object. Names match case-insensitively
                and ignore underscores and hyphens, so `artifact_id`, `artifactId` and
                `artifact-id` all work. Any name that matched nothing on any returned item
                is listed in `unmatched_fields`; an empty page reports none, since it
                says nothing about whether a name was spelled right.
                Reach for this whenever you need only a few fields: full objects are wide,
                and a large listing can exceed the response size limit without it.

            Errors:
              - `INVALID_PARAMS` if `conversation_id` is empty when set, if `filter` is not a valid CEL
                expression, or if `order_by` references an unknown field.
              - `RESOURCE_NOT_FOUND` if `conversation_id` does not exist or is not visible to the caller.
              - `INTERNAL_ERROR` for upstream failures.

            Guidance:
              - Prefer scoping by `conversation_id` when the user is talking about one chat.
              - Use `order_by: \"created_date desc\"` when the newest artifacts matter.
        ",
        annotations(title = "artifacts/list_artifacts", read_only_hint = true)
    )]
    pub async fn list_artifacts(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<ArtifactListParams>,
    ) -> error::McpResult {
        let Parameters(ArtifactListParams {
            conversation_id,
            include_archived,
            filter,
            order_by,
            limit,
            fields,
        }) = params;

        if let Some(id) = conversation_id.as_deref()
            && id.trim().is_empty()
        {
            return Err(ErrorData::invalid_params(
                "`conversation_id` must not be empty when set",
                None,
            ));
        }

        let filter = with_include_archived(filter, include_archived.unwrap_or(false));
        let page = self
            .artifact_service
            .list_artifacts(&context, conversation_id, filter, order_by, limit)
            .await
            .map_err(from_anyhow)?;

        let artifacts = page
            .items
            .iter()
            .map(|details| {
                let mut value = artifact_value(details)?;
                let artifact_id = details
                    .artifact
                    .as_ref()
                    .map_or("", |artifact| artifact.artifact_id.as_str());
                if let (Value::Object(map), Some(url)) =
                    (&mut value, artifact_url_for(self, artifact_id, None))
                {
                    map.insert("url".to_string(), Value::String(url));
                }
                Ok(value)
            })
            .collect::<Result<Vec<_>, ErrorData>>()?;

        Ok(list_body("artifacts", artifacts, fields, page.has_more).into_result(None))
    }

    #[tool(
        name = "list_artifact_versions",
        description = "
            List the version history of one artifact, newest first. Every `update_artifact` call writes a new
            version, so this is how you see what changed and when.

            Output:
              - `{ \"artifact_versions\": [ArtifactVersion, ...], \"artifact_url\": string|null }`. Each item
                carries `artifact_version_id`, `artifact_id`, `version`, `title`, `summary`, `metadata`,
                `file_name`, `file_mime_type`, `remote_file_id`, `authoring_message_id`,
                `source_tool_use_ids`, and `created_date`.
              - `artifact_url`: the artifact's Sift web link (`<host>/artifacts/<artifact_id>`), or null when
                the host can't be derived.
              - `count`: how many items THIS response carries — read it instead of
                counting the array yourself. It is the size of the page you got back, not
                how many versions the artifact has.
              - `has_more`: `true` when the service hit `limit` with versions left over, so
                this page is not the whole history. Never report `count` as a total while
                `has_more` is `true` — raise `limit` and ask again.

            Parameters:
              - `artifact_id`: required stable container id. Resolve it with `list_artifacts` first if you only
                have a title.
              - `limit`: max items to return. Start at 50 and only raise it if the result is capped
                and you still need more. Values are clamped to `1..=200`; omitting it defaults to 50.
              - `fields`: optional array of field names to keep on each item, e.g.
                `[\"version\"]`. Omit it for the full object. Names match case-insensitively
                and ignore underscores and hyphens, so `artifact_version_id`, `artifactVersionId` and
                `artifact-version-id` all work. Any name that matched nothing on any returned item
                is listed in `unmatched_fields`; an empty page reports none, since it
                says nothing about whether a name was spelled right.
                Reach for this whenever you need only a few fields: full objects are wide,
                and a large listing can exceed the response size limit without it.

            Errors:
              - `INVALID_PARAMS` if `artifact_id` is empty.
              - `RESOURCE_NOT_FOUND` if the artifact does not exist or is not visible to the caller.
              - `INTERNAL_ERROR` for upstream failures.

            Guidance:
              - The order is fixed newest first; there is no `filter` or `order_by` on this tool. Pass
                `limit: 1` to read just the current version.
              - Use `download_artifact` with an `artifact_version_id` from here to read that version's bytes.
                Its `artifact_url` links that version when the user needs one.
        ",
        annotations(title = "artifacts/list_artifact_versions", read_only_hint = true)
    )]
    pub async fn list_artifact_versions(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<ArtifactVersionListParams>,
    ) -> error::McpResult {
        let Parameters(ArtifactVersionListParams {
            artifact_id,
            limit,
            fields,
        }) = params;

        // The service trims the id, so the link has to use the trimmed value too.
        let artifact_id = artifact_id.trim().to_owned();
        if artifact_id.is_empty() {
            return Err(ErrorData::invalid_params(
                "`artifact_id` must not be empty",
                None,
            ));
        }

        let artifact_url = artifact_url_for(self, &artifact_id, None);
        let page = self
            .artifact_service
            .list_artifact_versions(&context, artifact_id, limit)
            .await
            .map_err(from_anyhow)?;

        let versions = to_values(&page.items)?;
        let mut body = list_body("artifact_versions", versions, fields, page.has_more);
        body.insert("artifact_url", serde_json::json!(artifact_url));

        Ok(body.into_result(None))
    }

    #[tool(
        name = "download_artifact",
        description = "
            Get one artifact by `artifact_id`, resolved to the latest version unless `artifact_version_id` pins one.

            Output:
              - `{ \"artifact\": Artifact, \"artifact_url\": string|null }`. `artifact` has the same fields as
                a `list_artifacts` row except `url` (the link is `artifact_url` here), plus `download_url` when
                the version has uploaded bytes (`remote_file_id` is set). `download_url` is a short-lived
                signed URL; fetch it only when the user needs the body.
                When `remote_file_id` is absent, `download_url` is omitted.
              - `artifact_url` is the artifact's Sift web link (`<host>/artifacts/<artifact_id>`), pinned to
                the version when you passed `artifact_version_id`, or null when the host can't be derived.
                Present the artifact to the user as a Markdown link with its title as the text and
                `artifact_url` as the target. Never link `download_url` that way: it expires.

            Parameters:
              - `artifact_id`: required stable container id.
              - `artifact_version_id`: optional pin. Omit to get the latest version.

            Errors:
              - `INVALID_PARAMS` if `artifact_id` is empty, or `artifact_version_id` is empty when set.
              - `RESOURCE_NOT_FOUND` if the artifact (or pinned version) does not exist or is not visible to the caller.
              - `INTERNAL_ERROR` for upstream failures, including a failure to mint the download URL for a
                version that has uploaded bytes. The tool does not return a partial artifact in that case.

            Guidance:
              - Use this when you need a specific version or a download URL. Use `list_artifacts` to discover ids.
        ",
        annotations(title = "artifacts/download_artifact", read_only_hint = true)
    )]
    pub async fn download_artifact(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<DownloadArtifactParams>,
    ) -> error::McpResult {
        let Parameters(DownloadArtifactParams {
            artifact_id,
            artifact_version_id,
        }) = params;

        if artifact_id.trim().is_empty() {
            return Err(ErrorData::invalid_params(
                "`artifact_id` must not be empty",
                None,
            ));
        }
        if let Some(id) = artifact_version_id.as_deref()
            && id.trim().is_empty()
        {
            return Err(ErrorData::invalid_params(
                "`artifact_version_id` must not be empty when set",
                None,
            ));
        }

        let pinned = artifact_version_id.is_some();
        let artifact = self
            .artifact_service
            .download_artifact(&context, artifact_id, artifact_version_id)
            .await
            .map_err(from_anyhow)?;

        let version_id = pinned.then(|| artifact.version().artifact_version_id);
        let artifact_url = artifact_url_for(self, &artifact.artifact_id(), version_id.as_deref());

        Ok(CallToolResult::structured(serde_json::json!({
            "artifact": artifact_view_value(&artifact)?,
            "artifact_url": artifact_url,
        })))
    }

    #[tool(
        name = "archive_artifact",
        description = "
            Archive one or more artifacts. Archived artifacts stay stored but disappear from default listings.
            This is a WRITE. Reversible with `unarchive_artifact`. Already archived artifacts succeed unchanged.

            Output:
              - `{ requested_count, selected_count, not_selected, archived_count, successes, failures,
                not_attempted, next_step }`. Each success holds `{ index, result }`, where result has
                `artifact_id`, `archived: true`, and `artifact_url`. The URL links the artifact
                in Sift, or is null if the host cannot be derived. Failures hold `{ index, error, outcome_unknown }`.
                Any failure sets `isError`.

            Parameters:
              - `items`: each item takes `artifact_id`, the stable artifact id.

            Errors:
              - `INVALID_PARAMS` before any write for empty or oversized `items`, duplicate targets, unknown
                item fields, or an empty id. The message names the item index.
              - `INVALID_REQUEST` without `--allow-destructive`.
              - `RESOURCE_NOT_FOUND` if an artifact is missing. Permission errors fail only that item.
              - Backend-wide errors stop remaining items; earlier writes stay committed.

            Guidance:
              - Items run sequentially; this is not an atomic batch. Never replay the whole call after a
                partial failure. Check `outcome_unknown` items before retrying, and never retry `not_selected` items.
              - Archiving preserves every version, link, and uploaded file. Confirm targets with the user.
              - Use `list_artifacts` with `include_archived: true` to find archived artifacts.
        ",
        annotations(
            title = "artifacts/archive_artifact",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
        )
    )]
    pub async fn archive_artifact(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<ArtifactArchiveItem>>,
    ) -> error::McpResult {
        self.require_destructive()?;
        self.set_artifacts_archived(&context, params, Op::Archive)
            .await
    }

    #[tool(
        name = "unarchive_artifact",
        description = "
            Restore one or more archived artifacts to default listings. This is a WRITE.
            Already unarchived artifacts succeed unchanged.

            Output:
              - `{ requested_count, selected_count, not_selected, unarchived_count, successes, failures,
                not_attempted, next_step }`. Each success holds `{ index, result }`, where result has
                `artifact_id`, `unarchived: true`, and `artifact_url`. The URL links the artifact
                in Sift, or is null if the host cannot be derived. Failures hold `{ index, error, outcome_unknown }`.
                Any failure sets `isError`.

            Parameters:
              - `items`: each item takes `artifact_id`, the stable artifact id.

            Errors:
              - `INVALID_PARAMS` before any write for empty or oversized `items`, duplicate targets, unknown
                item fields, or an empty id. The message names the item index.
              - `INVALID_REQUEST` without `--allow-destructive`.
              - `RESOURCE_NOT_FOUND` if an artifact is missing. Permission errors fail only that item.
              - Backend-wide errors stop remaining items; earlier writes stay committed.

            Guidance:
              - Items run sequentially; this is not an atomic batch. Never replay the whole call after a
                partial failure. Check `outcome_unknown` items before retrying, and never retry `not_selected` items.
              - Confirm targets with the user. Find archived artifacts with `list_artifacts` and `include_archived: true`.
        ",
        annotations(
            title = "artifacts/unarchive_artifact",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
        )
    )]
    pub async fn unarchive_artifact(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<ArtifactArchiveItem>>,
    ) -> error::McpResult {
        self.require_destructive()?;
        self.set_artifacts_archived(&context, params, Op::Unarchive)
            .await
    }

    async fn set_artifacts_archived(
        &self,
        context: &RequestContext<RoleServer>,
        params: Parameters<BulkItems<ArtifactArchiveItem>>,
        op: Op,
    ) -> error::McpResult {
        self.bulk_write(
            op,
            params.0,
            "artifact",
            |item: ArtifactArchiveItem| {
                // The service trims the id, so the link has to use the trimmed value too.
                let artifact_id = item.artifact_id.trim().to_owned();
                require_non_empty("artifact_id", &artifact_id)?;
                Ok(artifact_id)
            },
            |artifact_id| Some(artifact_id.clone()),
            |artifact_id| self.set_artifact_archived(context, artifact_id, op),
        )
        .await
    }

    async fn set_artifact_archived(
        &self,
        context: &RequestContext<RoleServer>,
        artifact_id: String,
        op: Op,
    ) -> error::McpResult {
        let write = if op == Op::Archive {
            self.artifact_service
                .archive_artifact(context, artifact_id.clone())
                .await
        } else {
            self.artifact_service
                .unarchive_artifact(context, artifact_id.clone())
                .await
        };
        write.map_err(from_anyhow)?;

        Ok(CallToolResult::structured(serde_json::json!({
            "artifact_id": artifact_id,
            op.state_key(): true,
            "artifact_url": artifact_url_for(self, &artifact_id, None),
        })))
    }
}
