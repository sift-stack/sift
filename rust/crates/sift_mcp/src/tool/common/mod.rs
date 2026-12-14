use std::{
    ffi::OsString,
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
};

use anyhow::Context;
pub(crate) mod bulk;
pub(crate) mod bulk_create;
pub(crate) mod expressions;

use rmcp::ErrorData;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::schemars::{self, JsonSchema};
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sift_rs::{
    metadata::v1::{
        MetadataKey, MetadataKeyType, MetadataValue, metadata_value::Value as MetadataValueInner,
    },
    rules::v1::UpdateConditionRequest,
};

/// Shared parameters for the simple `list_*` tools (assets, runs, channels).
/// Resources with extra knobs (e.g. reports' `organization_id`) define their own
/// params struct in their domain module.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListParams {
    pub(crate) filter: String,
    pub(crate) order_by: Option<String>,
    pub(crate) limit: Option<u32>,
    pub(crate) fields: Option<Vec<String>>,
}

/// A single metadata scalar as it arrives over the wire. Flat (untagged) so the
/// value round-trips as a bare JSON string/number/bool, per the flat-params rule.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum MetadataScalar {
    String(String),
    Number(f64),
    Boolean(bool),
}

/// A flat `{ "name": ..., "value": <scalar> }` metadata entry shared by every
/// tool that attaches metadata (data, assets, annotations, reports).
#[derive(Debug, Deserialize, JsonSchema)]
pub struct MetadataEntry {
    pub(crate) name: String,
    pub(crate) value: MetadataScalar,
}

/// Reject a blank required id or name with `INVALID_PARAMS` naming the field.
pub(crate) fn require_non_empty(field: &str, value: &str) -> Result<(), ErrorData> {
    if value.trim().is_empty() {
        return Err(ErrorData::invalid_params(
            format!("`{field}` must not be empty"),
            None,
        ));
    }
    Ok(())
}

/// Resolve two mutually exclusive optional params into the `(first, second)` request
/// fields, with an empty string for the unset one. Returns `INVALID_PARAMS` unless
/// exactly one is set and not blank, since the API would silently pick one for the
/// caller and a blank value would only fail after earlier bulk items were written.
pub(crate) fn exactly_one(
    (first_name, first): (&str, Option<String>),
    (second_name, second): (&str, Option<String>),
) -> Result<(String, String), ErrorData> {
    match (first, second) {
        (Some(first), None) => {
            require_non_empty(first_name, &first)?;
            Ok((first, String::new()))
        }
        (None, Some(second)) => {
            require_non_empty(second_name, &second)?;
            Ok((String::new(), second))
        }
        (Some(_), Some(_)) => Err(ErrorData::invalid_params(
            format!("exactly one of `{first_name}` or `{second_name}` must be set, not both"),
            None,
        )),
        (None, None) => Err(ErrorData::invalid_params(
            format!("one of `{first_name}` or `{second_name}` must be set"),
            None,
        )),
    }
}

/// A trailing clause for a tool's `next_step` that tells the model how to
/// present an entity's Sift web link. The Sift chat renders a Markdown link as
/// a chip whose text must be the entity's own name: `[name](url)`. When the
/// caller has no name in scope, the model is told to supply it. Empty when the
/// URL is `None`, so URL derivation never fails an operation.
pub(crate) fn url_clause(kind: &str, name: Option<&str>, url: Option<&str>) -> String {
    let Some(url) = url else {
        return String::new();
    };
    match name {
        Some(name) => format!(
            " Present it to the user as the Markdown link [{}]({url}).",
            escape_link_text(name)
        ),
        None => format!(
            " Present the {kind} to the user as a Markdown link to {url} whose text is the {kind}'s \
             name, never a bare id or the word \"link\"."
        ),
    }
}

/// Backslash-escape the characters that end or nest Markdown link text. An
/// unbalanced bracket, as in `results v2].csv`, otherwise stops the text from
/// rendering as a link at all.
fn escape_link_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '[' | ']') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// Serialize each item to JSON and inject a `url` field built by `url_of`, so a
/// listing surfaces a clickable Sift web link per row. Items whose url can't be
/// built (host underivable on self-hosted deployments) are returned unchanged,
/// without a `url` field. Mutates only object-shaped values.
pub(crate) fn with_urls<T: Serialize>(
    items: &[T],
    url_of: impl Fn(&T) -> Option<String>,
) -> Result<Vec<Value>, ErrorData> {
    items
        .iter()
        .map(|item| {
            let mut value = serde_json::to_value(item).map_err(|e| {
                ErrorData::internal_error(format!("failed to serialize list item: {e}"), None)
            })?;
            if let (Some(obj), Some(url)) = (value.as_object_mut(), url_of(item)) {
                obj.insert("url".to_string(), Value::String(url));
            }
            Ok(value)
        })
        .collect()
}

/// Normalize a field name for matching so `asset_id`, `assetId`, `asset-id` and
/// `AssetId` all address the same key: case is folded and `_` and `-` are
/// dropped. Callers carry names between tools that spell them differently, and a
/// name that quietly matches nothing is the failure this projection exists to
/// avoid.
///
/// Two source keys on the same object can therefore normalize alike — `asset_id`
/// beside `assetId` would both reduce to `assetid`. The first in key order wins,
/// deterministically. Proto3 JSON emits one casing per field so our shapes do
/// not hit this, but a serializer change could, and picking one is better than
/// erroring on an ambiguity the caller cannot see.
fn normalized(name: &str) -> String {
    name.chars()
        .filter(|c| *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Serialize each item to JSON, adding nothing. The `list_*` tools with no web
/// URL to attach use this where the others use [`with_urls`].
pub(crate) fn to_values<T: Serialize>(items: &[T]) -> Result<Vec<Value>, ErrorData> {
    items
        .iter()
        .map(|item| {
            serde_json::to_value(item).map_err(|e| {
                ErrorData::internal_error(format!("failed to serialize list item: {e}"), None)
            })
        })
        .collect()
}

/// Restrict each object to `fields`. Returns the projected items and any
/// requested name that matched no key on any item — empty when the page itself
/// is empty, since an absent row proves nothing about a field name. Values that are not objects
/// pass through untouched. Key order is unchanged from an unprojected response
/// (`serde_json::Map` sorts), so callers read by name, not position.
///
/// Proto3 omits fields sitting at their default value, so a name can be absent
/// from one item and present on another. Only a name absent from every item
/// counts as unmatched.
pub(crate) fn project_fields(items: Vec<Value>, fields: &[String]) -> (Vec<Value>, Vec<String>) {
    // Nothing came back, so nothing can be said about the field names. Reporting
    // them all as unmatched would read as a spelling problem and send the caller
    // off renaming fields that were fine — the filter simply matched no rows.
    if items.is_empty() {
        return (items, Vec::new());
    }

    let wanted: Vec<String> = fields.iter().map(|f| normalized(f)).collect();
    let mut matched = vec![false; wanted.len()];

    let projected = items
        .into_iter()
        .map(|item| match item {
            Value::Object(mut obj) => {
                let keys: Vec<(String, String)> =
                    obj.keys().map(|k| (normalized(k), k.clone())).collect();
                let mut out = serde_json::Map::new();
                for (i, want) in wanted.iter().enumerate() {
                    let Some((_, key)) = keys.iter().find(|(norm, _)| norm == want) else {
                        continue;
                    };
                    matched[i] = true;
                    if let Some(value) = obj.remove(key) {
                        out.insert(key.clone(), value);
                    }
                }
                Value::Object(out)
            }
            other => other,
        })
        .collect();

    let unmatched = fields
        .iter()
        .zip(&matched)
        .filter(|(_, hit)| !**hit)
        .map(|(name, _)| name.clone())
        .collect();

    (projected, unmatched)
}

/// The key under which `list_body` lists every field requested in `fields`
/// that matched no key on any returned item.
pub(crate) const UNMATCHED_FIELDS_KEY: &str = "unmatched_fields";

/// Build the structured body for a `list_*` tool. Projects the items when
/// `fields` is set, and reports any requested field that matched nothing under
/// [`UNMATCHED_FIELDS_KEY`], so a mistyped name is visible rather than silently
/// narrowing the response. An empty `fields` array is treated as no projection.
///
/// Every body carries `count`, the number of items in this response, and
/// `has_more`, whether the service stopped at `limit` with matches left over.
/// `count` is the size of the page, not the match total — the two fields
/// together are what let a caller tell a complete result from a truncated one
/// instead of guessing from whether `count` happens to equal `limit`. Counting a JSON
/// array by eye is arithmetic a caller should not have to do: an agent asked
/// how many channels an asset has read a 120-row response and reported 122,
/// then explained the discrepancy away rather than trusting its own correct
/// enumeration. The number is free here and exact, so hand it over.
///
/// The returned [`ListBody`] remembers `key`, so [`ListBody::into_result`] can
/// write the items last without the caller naming the key a second time.
pub(crate) fn list_body(
    key: &'static str,
    items: Vec<Value>,
    fields: Option<Vec<String>>,
    has_more: bool,
) -> ListBody {
    let (items, unmatched) = match fields.as_deref() {
        Some(fields) if !fields.is_empty() => project_fields(items, fields),
        _ => (items, Vec::new()),
    };

    let mut body = serde_json::Map::new();
    body.insert("count".to_string(), Value::from(items.len()));
    body.insert("has_more".to_string(), Value::Bool(has_more));
    body.insert(key.to_string(), Value::Array(items));
    if !unmatched.is_empty() {
        body.insert(
            UNMATCHED_FIELDS_KEY.to_string(),
            Value::Array(unmatched.into_iter().map(Value::String).collect()),
        );
    }
    ListBody {
        items_key: key,
        body,
    }
}

/// A `list_*` tool's body together with the key its items live under. Built by
/// [`list_body`]; add tool-specific keys such as `artifact_url` with
/// [`ListBody::insert`] and finish with [`ListBody::into_result`].
#[derive(Debug, Clone)]
pub(crate) struct ListBody {
    items_key: &'static str,
    body: serde_json::Map<String, Value>,
}

impl ListBody {
    /// Add a key alongside the items. It is written ahead of them in the text
    /// block like the rest of the metadata.
    pub(crate) fn insert(&mut self, key: &str, value: Value) {
        debug_assert_ne!(key, self.items_key, "`{key}` would replace the items");
        self.body.insert(key.to_string(), value);
    }

    /// Shape the tool result so the metadata survives truncation. Agent
    /// harnesses cut an oversized tool result from the end, and
    /// `serde_json::Map` sorts keys, so `count`, `has_more` and
    /// [`UNMATCHED_FIELDS_KEY`] land after the items whenever the items key
    /// sorts first (`channels`, `assets`, ...). That loses them on exactly the
    /// large pages where they matter.
    ///
    /// The text block agents read writes every other key first, in their usual
    /// order, then the items. `structuredContent` keeps the body as is, so the
    /// two differ only in key order. Pass `next_step` for a tool that also
    /// leads with an instruction; it becomes its own text block ahead of the
    /// JSON, as in [`read_result`].
    pub(crate) fn into_result(self, next_step: Option<String>) -> CallToolResult {
        let text = json_with_key_last(&self.body, self.items_key);
        let mut content = Vec::with_capacity(2);
        if let Some(next_step) = next_step {
            content.push(ContentBlock::text(next_step));
        }
        content.push(ContentBlock::text(text));

        let mut result = CallToolResult::structured(Value::Object(self.body));
        result.content = content;
        result
    }

    /// The body as plain JSON, for tests that compare or index it.
    #[cfg(test)]
    pub(crate) fn into_value(self) -> Value {
        Value::Object(self.body)
    }
}

/// Serialize `body` with `last` moved to the end, so an agent harness that cuts an
/// oversized result from the end loses the bulky items before the counts and
/// guidance. List and bulk write results both use this.
pub(crate) fn json_with_key_last(body: &serde_json::Map<String, Value>, last: &str) -> String {
    serde_json::to_string(&KeyLast { body, last })
        .unwrap_or_else(|_| Value::Object(body.clone()).to_string())
}

/// `SerializeMap` writes entries in the order they are given, which
/// `serde_json::Map` would otherwise re-sort.
struct KeyLast<'a> {
    body: &'a serde_json::Map<String, Value>,
    last: &'a str,
}

impl Serialize for KeyLast<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = serializer.serialize_map(Some(self.body.len()))?;
        for (key, value) in self.body.iter().filter(|(key, _)| *key != self.last) {
            out.serialize_entry(key, value)?;
        }
        if let Some(value) = self.body.get(self.last) {
            out.serialize_entry(self.last, value)?;
        }
        out.end()
    }
}

/// Sift evaluates exactly one condition per rule and answers any other count
/// with an internal error that reads as a backend fault.
pub(crate) fn require_one_condition(
    param: &str,
    conditions: &[UpdateConditionRequest],
) -> Result<(), ErrorData> {
    if conditions.len() == 1 {
        return Ok(());
    }
    Err(ErrorData::invalid_params(
        format!(
            "`{param}` holds {} conditions; a Sift rule takes exactly one, so put each condition \
             in its own rule",
            conditions.len()
        ),
        None,
    ))
}

/// Shape a read tool's result so the calling agent sees both `next_step` and
/// the payload. `CallToolResult::structured` already mirrors `body` into a text
/// content block; replacing `content` with `next_step` alone, as write tools
/// do, leaves the payload only in `structuredContent`, which clients such as
/// Claude Code do not show the model. `preview_rule` hit exactly this: agents
/// saw an annotation count but none of the annotations.
pub(crate) fn read_result(body: Value, next_step: String) -> CallToolResult {
    let mut result = CallToolResult::structured(body);
    result.content.insert(0, ContentBlock::text(next_step));
    result
}

impl From<MetadataEntry> for MetadataValue {
    fn from(entry: MetadataEntry) -> Self {
        let (key_type, value) = match entry.value {
            MetadataScalar::String(s) => {
                (MetadataKeyType::String, MetadataValueInner::StringValue(s))
            }
            MetadataScalar::Number(n) => {
                (MetadataKeyType::Number, MetadataValueInner::NumberValue(n))
            }
            MetadataScalar::Boolean(b) => (
                MetadataKeyType::Boolean,
                MetadataValueInner::BooleanValue(b),
            ),
        };
        MetadataValue {
            key: Some(MetadataKey {
                name: entry.name,
                r#type: key_type.into(),
                ..Default::default()
            }),
            value: Some(value),
            ..Default::default()
        }
    }
}

/// Matches the usual `ELOOP` limit, so a symlink cycle fails instead of spinning.
const MAX_SYMLINK_HOPS: usize = 40;

/// An output file written to a hidden sibling of its destination and moved into
/// place by `persist`. Dropping it unpersisted, on an error or when the request
/// future is dropped, removes the partial file, so a failed call leaves nothing
/// at the destination and an earlier result there survives.
pub(crate) struct PendingOutput {
    path: PathBuf,
    temp_path: PathBuf,
    file: Option<File>,
    persisted: bool,
}

impl PendingOutput {
    pub(crate) fn create(path: &Path) -> anyhow::Result<Self> {
        // Write next to the file a symlink names, not next to the link, so the
        // rename replaces the target and the link survives.
        let path = resolve_symlinks(path)?;
        let file_name = path
            .file_name()
            .with_context(|| format!("output path `{}` has no file name", path.display()))?;
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).with_context(|| {
                format!("failed to create output directory `{}`", parent.display())
            })?;
        }

        let mut temp_name = OsString::from(".");
        temp_name.push(file_name);
        temp_name.push(format!(".{:016x}.partial", rand::random::<u64>()));
        let temp_path = path.with_file_name(temp_name);

        let file = File::options()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .context("failed to open the output file")?;

        Ok(Self {
            path,
            temp_path,
            file: Some(file),
            persisted: false,
        })
    }

    pub(crate) fn file(&mut self) -> &mut File {
        self.file.as_mut().expect("file is open until persisted")
    }

    pub(crate) fn persist(mut self) -> anyhow::Result<()> {
        if let Some(file) = self.file.take() {
            // Some filesystems can commit the rename before the data, so a
            // crash right after it would leave an empty or truncated output.
            file.sync_all()
                .context("failed to flush the output file to disk")?;
            // Closed before the rename: Windows refuses to rename an open file.
        }

        // Keep the mode of the file being replaced. Ownership and ACLs are not
        // carried over: changing them needs privileges the server lacks.
        match fs::metadata(&self.path) {
            Ok(existing) => fs::set_permissions(&self.temp_path, existing.permissions())
                .context("failed to copy permissions from the existing output file")?,
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => {
                return Err(err).with_context(|| {
                    format!("failed to read existing output `{}`", self.path.display())
                });
            }
        }

        fs::rename(&self.temp_path, &self.path).with_context(|| {
            format!(
                "failed to move output into place at `{}`",
                self.path.display()
            )
        })?;
        self.persisted = true;
        Ok(())
    }
}

/// Follows `path` through any symlinks to the file they name. A dangling link
/// resolves to its missing target, which the write then creates, as opening the
/// link for writing would have.
fn resolve_symlinks(path: &Path) -> anyhow::Result<PathBuf> {
    let mut resolved = path.to_path_buf();
    for _ in 0..MAX_SYMLINK_HOPS {
        match fs::symlink_metadata(&resolved) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let target = fs::read_link(&resolved)
                    .with_context(|| format!("failed to read symlink `{}`", resolved.display()))?;
                // `join` keeps an absolute target as is.
                resolved = match resolved.parent() {
                    Some(parent) => parent.join(target),
                    None => target,
                };
            }
            _ => return Ok(resolved),
        }
    }
    anyhow::bail!("too many levels of symbolic links at `{}`", path.display())
}

impl Drop for PendingOutput {
    fn drop(&mut self) {
        if !self.persisted {
            drop(self.file.take());
            let _ = fs::remove_file(&self.temp_path);
        }
    }
}

#[cfg(test)]
mod test;

#[cfg(test)]
pub(crate) mod test_support {
    use super::ListParams;
    use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult};
    use serde_json::Value;
    use std::path::PathBuf;
    use tempdir::TempDir;

    /// The paths directly inside `dir`, to show that a write left no stray files.
    pub(crate) fn dir_entries(dir: &TempDir) -> Vec<PathBuf> {
        std::fs::read_dir(dir.path())
            .expect("read dir")
            .map(|entry| entry.expect("dir entry").path())
            .collect()
    }

    /// Build `Parameters<ListParams>` for a tool test.
    pub(crate) fn list_params(filter: &str, limit: Option<u32>) -> Parameters<ListParams> {
        Parameters(ListParams {
            filter: filter.into(),
            order_by: None,
            limit,
            fields: None,
        })
    }

    /// Build `Parameters<ListParams>` requesting a field projection.
    pub(crate) fn list_params_with_fields(filter: &str, fields: &[&str]) -> Parameters<ListParams> {
        Parameters(ListParams {
            filter: filter.into(),
            order_by: None,
            limit: None,
            fields: Some(fields.iter().map(|f| (*f).to_string()).collect()),
        })
    }

    /// Extract the structured JSON body from a tool result.
    pub(crate) fn structured(result: CallToolResult) -> Value {
        result
            .structured_content
            .expect("expected structured content")
    }

    /// Collect the text of every content block, which is what clients such as
    /// Claude Code show the model.
    pub(crate) fn content_texts(result: &CallToolResult) -> Vec<String> {
        result
            .content
            .iter()
            .map(|block| {
                block
                    .as_text()
                    .expect("expected a text content block")
                    .text
                    .clone()
            })
            .collect()
    }

    /// Assert that every key in `earlier` is written before `later` in `text`.
    /// List tools write their metadata ahead of the items so it survives an
    /// agent harness truncating the result from the end.
    pub(crate) fn assert_keys_before(text: &str, earlier: &[&str], later: &str) {
        let offset = |key: &str| {
            text.find(&format!("\"{key}\":"))
                .unwrap_or_else(|| panic!("missing key `{key}` in {text}"))
        };
        let later_at = offset(later);
        for key in earlier {
            assert!(
                offset(key) < later_at,
                "`{key}` must come before `{later}` in {text}"
            );
        }
    }

    /// Build a bulk write tool's params from a JSON `items` array and an optional mask.
    pub(crate) fn bulk_params<T>(
        items: Value,
        selected_indices: Option<Vec<usize>>,
    ) -> Parameters<super::bulk::BulkItems<T>> {
        Parameters(
            serde_json::from_value(
                serde_json::json!({"items": items, "selected_indices": selected_indices}),
            )
            .expect("valid bulk params"),
        )
    }

    /// The `result` of the first success in a bulk write. Panics when any item failed.
    pub(crate) fn first_result(result: CallToolResult) -> Value {
        let body = structured(result);
        assert_eq!(
            body["failures"],
            serde_json::json!([]),
            "expected no failures in {body}"
        );
        body["successes"][0]["result"].clone()
    }

    /// Extract a single field from a tool result's structured JSON body.
    pub(crate) fn structured_field(result: CallToolResult, key: &str) -> Value {
        let mut value = structured(result);
        value
            .get_mut(key)
            .unwrap_or_else(|| panic!("missing key `{key}` in structured content"))
            .take()
    }
}
