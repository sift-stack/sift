use rmcp::{
    ErrorData,
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    tool, tool_router,
};
use rmcp::{RoleServer, service::RequestContext};
use serde::Deserialize;
use sift_rs::metadata::v1::MetadataValue;

use crate::{
    error::{self, from_anyhow},
    server::SiftMcpCore,
    tool::common::{
        ListParams, MetadataEntry,
        bulk::{BulkItems, Op},
        list_body, require_non_empty, with_urls,
    },
};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateAssetItem {
    asset_id: String,
    tags: Option<Vec<String>>,
    metadata: Option<Vec<MetadataEntry>>,
}

#[cfg(test)]
mod test;

fn validate_update_asset(item: &UpdateAssetItem) -> Result<(), ErrorData> {
    require_non_empty("asset_id", &item.asset_id)?;
    if item.tags.is_none() && item.metadata.is_none() {
        return Err(ErrorData::invalid_params(
            "at least one of `tags` or `metadata` must be provided",
            None,
        ));
    }
    Ok(())
}

#[tool_router(router = assets_router, vis = "pub(crate)")]
impl SiftMcpCore {
    #[tool(
        name = "list_assets",
        description = "
            List assets in Sift, optionally filtered by a CEL expression and ordered by one or more fields.

            Output:
              - `{ \"assets\": [Asset, ...] }`. Each item is the full Sift `Asset` shape including `asset_id`, `name`,
                tags, metadata, timestamps, and archive state, plus an added `url` field with the asset's Sift web
                link (`<host>/asset/<asset_id>`). `url` is omitted when the host can't be derived. Present each
                asset to the user as a Markdown link with its name as the text and `url` as the target.
              - `count`: how many items THIS response carries — read it instead of
                counting the array yourself. It is the size of the page you got back, not
                how many items match `filter`.
              - `has_more`: `true` when the service hit `limit` with matches left over, so
                this page is not the whole set. Never report `count` as a total while
                `has_more` is `true` — narrow `filter` or raise `limit` and ask again.

            Parameters:
              - `filter`: CEL expression. Pass an empty string to list everything. Filterable fields:
                `asset_id`, `name`, `name_lower`, `tag_id`, `tag_name`, `created_date`, `modified_date`,
                `archived_date`, `is_archived`, `created_by_user_id`, `modified_by_user_id`, `metadata`.
                Reference metadata entries as `metadata[\"<key>\"]` (e.g. `metadata[\"vehicle_type\"] == \"rover\"`).
                When searching by name, use `name_lower.contains(\"rover\")`: `name_lower` is an indexed lowercase
                copy of `name` and exists only on assets. On any other text field use `name.matches(\"(?i)rover\")`.
                Use `==` only for an exact value from a prior result. `contains`/`startsWith`/`endsWith` are
                case-SENSITIVE: `contains(\"Rover\")` silently misses `rover-01`.
              - `order_by`: optional comma-separated `FIELD_NAME[ desc]` list. Orderable fields: `name`,
                `created_date`, `modified_date`, `archived_date`. Default sort is `created_date desc` (newest first).
                Example: `\"created_date desc,modified_date\"`.
              - `limit`: max items to return. Start at 50 and only raise it if the result is capped
                and you still need more. Values are clamped to `1..=200`; omitting it defaults to 50.
              - `fields`: optional array of field names to keep on each item, e.g.
                `[\"name\"]`. Omit it for the full object. Names match case-insensitively
                and ignore underscores and hyphens, so `asset_id`, `assetId` and
                `asset-id` all work. Any name that matched nothing on any returned item
                is listed in `unmatched_fields`; an empty page reports none, since it
                says nothing about whether a name was spelled right.
                Reach for this whenever you need only a few fields: full objects are wide,
                and a large listing can exceed the response size limit without it.

            Errors:
              - `INVALID_PARAMS` if `filter` is not a valid CEL expression or `order_by` references an unknown field.
              - `INTERNAL_ERROR` for upstream gRPC failures.

            Guidance:
              - Narrow with `filter` whenever you know what you're looking for; pass `limit` regardless, so an
                open-ended listing stays bounded.
              - Default add `is_archived == false` to the filter. Include archived assets only when the user
                explicitly asks for them.
        ",
        annotations(title = "assets/list_assets", read_only_hint = true)
    )]
    pub async fn list_assets(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<ListParams>,
    ) -> error::McpResult {
        let Parameters(ListParams {
            filter,
            limit,
            order_by,
            fields,
        }) = params;

        let page = self
            .asset_service
            .list_assets(&context, filter, order_by, limit)
            .await
            .map_err(from_anyhow)?;

        let assets = with_urls(&page.items, |a| {
            self.url_service.build_asset_url(&a.asset_id).ok()
        })?;

        Ok(list_body("assets", assets, fields, page.has_more).into_result(None))
    }

    #[tool(
        name = "update_asset",
        description = "
            Update one or more assets' tags and/or metadata. Wraps `assets/v1 UpdateAsset`.

            Output:
              - `{ requested_count, selected_count, not_selected, updated_count, successes, failures,
                not_attempted, next_step }`. Each success holds `{ index, result }`, each failure holds
                `{ index, error, outcome_unknown }`, and any failure sets `isError`. Each result is:
              - `{ \"asset\": Asset, \"asset_url\": string|null }`. The returned `Asset` is
                the post-update state from the server; `asset_url` is its Sift web link
                (`<host>/asset/<asset_id>`), or null when the host can't be derived.

            Parameters:
              - `items`: one object per asset. Each item takes the fields below.
              - `asset_id`: required; the id of the asset to update.
              - `tags`: optional; REPLACES the asset's full tag list with this array. To add a
                single tag, first read the current tags via `list_assets` filtered by
                `asset_id == \"<id>\"` and send the union. Pass `[]` to clear all tags.
              - `metadata`: optional; REPLACES the asset's full metadata list. Each entry is
                `{ \"name\": \"<key>\", \"value\": <scalar> }` where `value` is a string,
                number, or boolean. Pass `[]` to clear. A `name` that does not yet exist in
                the organization's metadata schema is created on the fly with type inferred
                from `value`; for an existing key, `value`'s type must match the key's
                current type. Tag names that do not yet exist are likewise created.

              At least one of `tags` or `metadata` must be set; otherwise the update is a no-op
              and the tool returns `INVALID_PARAMS`.

            Errors:
              - `INVALID_PARAMS` if `asset_id` is empty, neither `tags` nor `metadata` is
                provided, the `metadata` list contains duplicate key names, or a value's
                type does not match an existing metadata key's type.
              - `RESOURCE_NOT_FOUND` if no asset matches `asset_id`.
              - `INTERNAL_ERROR` for upstream gRPC failures.
              - `INVALID_PARAMS` before any write for an empty or oversized `items`, duplicate targets,
                unknown item fields, or invalid items; the error names the item index.
              - Item-local errors fail only that item. Backend-wide errors stop the remaining items.

            Guidance:
              - Items run sequentially; the call is not atomic. Never replay the whole call after a
                partial failure. Check `outcome_unknown` items before retrying, and never retry `not_selected` items.
              - This is a write. CONFIRM the target asset and the full proposed `tags` /
                `metadata` lists with the user before invoking — silent truncation is the most
                common foot-gun because the operation is REPLACE, not merge.
              - For appends, always read-modify-write: list the asset by id, append your new
                entry to the existing collection, then call this tool with the union.
              - The asset proto has no `description` field — there is no equivalent to update.
        ",
        annotations(
            title = "assets/update_asset",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
        )
    )]
    pub async fn update_asset(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<BulkItems<UpdateAssetItem>>,
    ) -> error::McpResult {
        self.require_destructive()?;
        self.bulk_write(
            Op::Update,
            params.0,
            "asset",
            |item: UpdateAssetItem| {
                validate_update_asset(&item)?;
                Ok(item)
            },
            |item| Some(item.asset_id.clone()),
            |item| self.update_asset_item(&context, item),
        )
        .await
    }

    async fn update_asset_item(
        &self,
        context: &RequestContext<RoleServer>,
        item: UpdateAssetItem,
    ) -> error::McpResult {
        let UpdateAssetItem {
            asset_id,
            tags,
            metadata,
        } = item;

        let metadata = metadata.map(|m| m.into_iter().map(MetadataValue::from).collect::<Vec<_>>());

        let asset = self
            .asset_service
            .update_asset(context, asset_id, tags, metadata)
            .await
            .map_err(from_anyhow)?;

        let asset_url = self.url_service.build_asset_url(&asset.asset_id).ok();
        Ok(CallToolResult::structured(serde_json::json!({
            "asset": asset,
            "asset_url": asset_url,
        })))
    }
}
