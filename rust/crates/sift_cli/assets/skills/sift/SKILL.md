---
name: sift
description: >-
  Use for Sift tasks: ingesting or importing time-series data, querying
  assets/runs/channels/users, managing calculated channels, rules, and
  user-defined functions, exporting or decimating data, running SQL over data,
  opening a view or making a chart in Explore, Canvas, or Sift Edge Desktop,
  writing code that integrates with Sift, installing, updating, or diagnosing
  the Sift agent integration, or looking up Sift's product and API docs.
  Covers the Sift MCP server (`sift-cli mcp`), `sift-cli`, REST over cURL,
  `sift_client` (Python), and `sift_stream` (Rust).
  Triggers include "import this file into Sift", "stream data to Sift", "list
  assets/runs/channels", "runs I created", "runs a teammate created", "export a
  run", "query Sift", "graph", "plot", "visualize", "open in Explore", "chart
  for a Canvas", "view this in Sift Edge Desktop", "write code to integrate
  with Sift", "how does X work in Sift", "what does this endpoint do", "list
  calculated channels", "preview a rule", or "look up the Sift API reference".
---

<!--
  Managed by sift-cli. Do not edit an installed copy; reinstall it with
  `sift-cli agent install` or `sift-cli agent update`.
-->

# Sift toolbox

Sift is a platform for ingesting, storing, querying, and analyzing time-series
and telemetry data.

## Order of preference

Try these in order. Stop at the first that does the job.

1. **Sift MCP server** — started by `sift-cli mcp`. Structured, authenticated,
   and built for agents. Check here first.
2. **`sift-cli`** — file imports the MCP server does not cover, exports, and
   config.
3. **REST API over cURL** — the complete API surface, for anything the first
   two miss.
4. **Python library (`sift_client`)** — when the task needs a script. The older
   `sift_py` is deprecated. Reach for it only when `sift_client` lacks the
   capability.

## Choose the response surface

Use the lightest surface that fully answers the request. An explicit format or
Sift-entity request always wins.

- **None:** lookups, explanations, how-to answers, and one-off numbers or
  short analysis. Do not wrap a chat-sized answer in a file.
- **Declarative charts:** plots, charts, and timeseries the user wants to see.
  Build or pass a spec to `create_declarative_chart`. It delivers to Explore
  unless the user wants the chart in a Canvas or in Sift Edge Desktop.
- **Explore links:** quick deep-links to specific assets, runs, or channels the
  user wants to inspect in the Sift web app. Use native Sift app
  visualizations instead of creating an intermediate image or HTML.
- **Calculated channels:** reusable CEL transforms (unit conversions, rolling
  windows, derived signals, and simple filters) that should be plottable or
  usable by rules on later runs. List existing calculated channels first to
  check for pre-existing calculated channels that match the candidates.
- **User-defined functions (UDF):** shared CEL logic that would otherwise be
  copied across multiple calculated channels or rules. Keep the calculated
  channel as the named series and put only the shared math in the UDF.
- **Artifacts:** exceptional durable files only when Sift cannot represent the
  result, such as a requested PDF, CSV, image, or custom HTML diagram. Do not
  use artifacts for intermediate plots, Parquet downloads, chat answers,
  Explore views, calculated channels, UDFs, rules, or reports.

For a reusable write, resolve the real channel names and types, propose the
name, expression, bindings, and scope, then wait for confirmation unless the
user explicitly asked you to create it. If two surfaces could work, prefer a
Sift entity over a file, and chat over both for a one-off answer.

## What the MCP server exposes

Each tool's own description carries its parameters, filters, defaults, and
errors. Read the tool schema instead of guessing. This map only tells you what
exists.

Any tool listed below may be absent from the tool list because the account
feature-gates it or the MCP server excludes it at startup. When a tool is
absent, use the alternative the host provides and do not retry the missing
tool.

- **Setup:** When available, `check_for_updates` reports the installed sift-cli
  version, the latest stable version, and the exact installer command. Servers
  started with `--disable-update-check` omit this tool. `ping` is a
  connectivity check; when it fails, expect every other Sift tool to fail too.
- **Discovery:** `list_assets`, `list_runs`, `list_channels`, `list_reports`,
  `list_report_templates`, `list_rules`, `list_rule_versions`, `list_annotations`,
  `list_artifacts`, `list_artifact_versions`, `list_webhooks`,
  `list_file_attachments`.
- **Artifacts:** `download_artifact` (latest version, or pin `artifact_version_id`),
  `list_artifact_versions` for one artifact's history, newest first.
  The artifact tools, including `list_artifacts` and the artifact writes below,
  are enabled per account by the agents feature flag resolved when the MCP
  server starts, so they may be absent from the tool list. Enabling them
  requires an account setting and an MCP restart.
- **File attachments:** `list_file_attachments` lists the files attached to
  runs, assets, annotations and their comments, test reports, and test steps.
  Scope it with `entity_ids`. `download_file_attachment` returns a short-lived
  signed URL for one file that you can fetch without Sift credentials. Use
  these when a user asks for a file attached to a run or asset, instead of
  sending them to the run page. Artifact files are not attachments: they never
  appear in the list, and `download_file_attachment` refuses them. When the
  user wants everything on a run or asset, also call `list_artifacts` with
  `links.exists(l, l.entity_type == "RUN" && l.entity_id == "<run id>")`
  (`"ASSET"` for an asset), and fetch those with `download_artifact`.
- **Derived channels:** `list_calculated_channels`,
  `list_calculated_channel_versions`, `list_user_defined_functions`,
  `list_user_defined_function_versions`.
- **People:** `list_users`.
- **Rollups:** `list_report_rule_summaries` for a report's rule progress.
- **Rule dry runs:** `preview_rule` returns the annotations a rule would create
  without persisting anything. It is read-only whatever the server's access
  mode, so it needs no write flag.
- **Test results:** `list_test_reports`, `list_test_steps`,
  `list_test_measurements`, `count_test_steps`, `count_test_measurements`.
  These, along with the `create_test_report` and `append_test_measurements`
  writes below, are enabled per account by feature flags resolved when the MCP
  server starts, so they may be absent from the tool list. Enabling them requires
  an account setting and an MCP restart. Tell the account owner to contact Sift
  to enable them, then restart the MCP client.
- **Data:** `get_data` writes channel data to a Parquet file. `sql` queries
  Parquet files. `upload_dataset` streams a Parquet dataset into Sift.
- **Charts:** `get_chart_schema` locates the local schema; `create_declarative_chart`
  checks a spec for the surface that draws it and delivers it only when Sift
  reports no warnings, or the user keeps them. For Explore it saves a share link, and for Canvas or Sift
  Edge Desktop it returns how to load the spec. With
  `output` it also saves the spec as a local YAML file. Chart share links are
  available in read-only mode and need no confirmation.
- **Links:** `explore_url`.
- **Docs:** `search_docs`.
- **Bulk writes:** every `create_*` write, and every `update_*`, `archive_*`
  and `unarchive_*` write except `update_annotation`, takes an `items` array of
  1 to 100 objects. Pass one item to write one resource, or several to write a
  batch in one call. `update_annotation` instead applies one set of changes to
  every id in `annotation_ids`. Results report each item by its position in
  `items` or `annotation_ids`. Never replay a whole call after a partial
  failure; retry only the failed items.
- **Writes:** `create_rule`, `update_rule`, `archive_rule`, `unarchive_rule`,
  `create_annotation`, `update_annotation`, `create_report`, `update_report`,
  `create_report_template`, `update_report_template`,
  `create_calculated_channel`, `update_calculated_channel`,
  `archive_calculated_channel`, `unarchive_calculated_channel`,
  `create_user_defined_function`, `update_user_defined_function`,
  `archive_user_defined_function`, `unarchive_user_defined_function`,
  `create_test_report`, `append_test_measurements`, `update_asset`,
  `update_run`, `archive_run`, `unarchive_run`, `create_artifact`,
  `update_artifact`, `archive_artifact`, `unarchive_artifact`.

## Workflows that span tools

- **Start a Sift session.** If `check_for_updates` is available, call it once at
  the start of each session. Call it before any other Sift tool. If it reports
  `update_available`, relay its `message` and exact `install_command`. Repeat
  the notice even if an earlier session reported the same version. If it
  reports `unavailable`, continue with the requested Sift task.
- **Search a list.** Filter with a pattern rather than an exact match. Each
  tool's description names its own filterable fields. When the request is too
  vague to filter on, sample with a small `limit` and ask the user to narrow
  it. For `list_channels`, request only the fields needed (usually `name` and
  `dataType`) on the first call; do not fetch the full payload and retry. Never
  invent or guess a channel selection for a downstream call: if the user's
  request is ambiguous, ask which verified channel they mean.
- **Attribute something to a person.** Resolve the person with `list_users`,
  then filter another list on `created_by_user_id`. For "runs I created", pass
  `me: true`. Never guess which listed user is the caller.
- **Update annotations.** `update_annotation` takes a required
  `annotation_ids` list of 1 to 1000 ids and applies the same changes to every
  target. Set `is_archived: true` to archive or `is_archived: false` to
  unarchive; there is no separate archive tool. Check its per-id `failures`,
  `not_attempted` ids, and archive outcome before reporting success; a partial
  failure sets `isError`.
- **Produce numbers.** `get_data` writes a Parquet file and `sql` then queries
  it. Use a simple relative output name (for example `samples.parquet`) unless
  the runtime explicitly provides a writable path. Pass the exact `output` path
  returned by `get_data` as the `sql.inputs` value. A successful `get_data` does
  not mean every requested channel is in the file: check
  `unmatched_channel_names` and `empty_channels` in the result. Report missing
  names and empty channel IDs before reporting numbers derived from the file.

  For an aggregation, use `sample_ms: 0`, then write a small, ordinary SQL
  query against the exact column name from the Parquet schema. Data columns
  include metadata (`<name> {channel_id="...", run="...", units="..."}`),
  so do not reconstruct or simplify that identifier. If it contains double
  quotes, escape them for a SQL identifier by doubling them (`""`), never with
  backslashes. Prefer an explicit `MIN(column)`, `MAX(column)`, or
  `COUNT(column)` query; do not guess dialect-specific `EXCLUDE` or wildcard
  syntax. After one parse error, read the error and correct the query once; if
  the schema or quoting cannot be resolved with the available tools, stop and
  explain the limitation rather than spending the remaining tool turns on
  guesses.

  Add `upload_dataset` when the result belongs back in Sift.
- **Query many runs, channels, or a long time range.** Test the query once
  first. Fetch one run, one channel, or a short window, and check
  `unmatched_channel_names` and `empty_channels` before you issue the rest. A
  selector mistake repeats in every call. Run four calls or fewer in parallel.
  Split a long range into successive calls with disjoint `[start, end)`
  windows, because one long call can hit the client's request timeout and
  return nothing. Pass every resulting file to one `sql` query instead of
  reading them one at a time in a script.
- **Query a channel registration.** Pass `channel_id` or `channel_ids` to
  `get_data` with the asset and time range to fetch only those registrations.
  Use exactly one selector: IDs, `channel_names`, or `channel_regex`.
  `empty_channels` lists raw channel IDs with no samples in the queried window.
  Calculated channels use their query keys instead. An empty registration does
  not mean other registrations with the same name are empty.
- **Query a derived channel.** `get_data` serves saved calculated channels as
  well as raw ones: name the calculated channel in `channel_names` and it is
  evaluated for the requested asset and run. Confirm the name with
  `list_calculated_channels` filtered on the asset first. A raw channel wins a
  name it shares with a calculated channel, and `channel_regex` matches raw
  channels only, so name calculated channels explicitly. When the result
  carries `unresolved_calculated_channels`, the file is missing those columns:
  tell the user which channels did not resolve rather than reporting the file as
  complete.
- **Test a calculated channel before saving it.** Evaluate the draft with
  `get_data`'s `expressions_json`, which saves nothing, and propose the save
  only after the column checks out.
- **Author or change a calculated channel.** A calculated channel is a CEL
  expression plus an asset scope. `create_calculated_channel` and
  `update_calculated_channel` take the expression with `$1`, `$2`, …
  placeholders plus `expression_channel_references_json`, a JSON string array
  mapping each placeholder to a channel. Resolve those channel names with
  `list_channels` first. An update creates a new version and leaves earlier
  versions intact; `list_calculated_channel_versions` shows that history.
  Archiving sets an archived state, which `unarchive_calculated_channel` clears;
  it is not a versioned, history-visible change.
- **Use or change a user-defined function.** Call
  `list_user_defined_functions` before writing an expression that calls a UDF:
  it gives the exact name, input order, and output type the expression must
  match. An update creates a new version and leaves earlier ones intact, so
  `list_user_defined_function_versions` gives history and pinned version ids.
  Send a rename on its own. The API applies a `name` change by itself and
  ignores every other field, so `update_user_defined_function` rejects `name`
  combined with anything else.
- **Create an artifact.** `create_artifact` accepts `title`, `summary`,
  metadata, links, and `file_path`. Choose `storage_class=file` for
  previewable files or `storage_class=blob` for opaque intermediates. To
  store JSON, such as a computed table, write it to a `.json` file and pass
  that as `file_path`. `created_via` defaults to `agent`; set it only for
  `canvas` or direct `upload` writes. Link entity types are
  `conversation`, `canvas`, `run`, `asset`, `artifact`, and `tool_use`.
  Record what an artifact was built from with relation `source` and the run
  or asset id. `derived_from` is only for another artifact; the server
  rejects it for runs and assets. Pass
  `conversation_id` to link a new artifact to a chat, and set
  `authoring_kind=agent` when a Sift agent produced it. Append a version with
  `artifact_id`. Creating needs `--allow-create`; appending also needs
  `--allow-destructive`. Use `list_artifacts` with CEL `filter` and `order_by`
  such as `created_date desc`; read one artifact's history with
  `list_artifact_versions`; fetch a version or its `download_url` with
  `download_artifact`.
- **Archive an artifact.** `archive_artifact` hides an artifact from default
  listings without deleting its versions, links, or files. Find archived
  artifacts with `list_artifacts` and `include_archived=true`, then restore one
  with `unarchive_artifact`. Both writes need `--allow-destructive`.
- **Author a chart.** Call `get_chart_schema` once, reuse its local `schema_path`,
  and follow [declarative charts](references/declarative-charts.md) to author
  panels, pick the surface, and deliver the chart with `create_declarative_chart`,
  or to assemble several charts into one workspace.
  Use `explore_url` for a quick read-only deep-link. For a chart and numbers,
  also use `get_data` and `sql`.
- **Answer a question about how Sift works.** Call `search_docs`. Do not answer
  from memory, and cite the page you used.
- **Create an asset.** There is no `create_asset` MCP tool because Sift creates
  assets implicitly on ingest. The MCP path is `upload_dataset` with the target
  asset name; the asset is registered as a side effect. `upload_dataset` is a
  create tool, so it is gated by `--allow-create`. If the server is read-only,
  DO NOT reach for the REST `CreateAsset` RPC, `sift-cli import`, `sift_stream`,
  or a gRPC client to make the asset another way. Surface the block: name the
  gated tool and the exact `sift-cli agent update --allow-create` command, and
  wait for the user to widen access.
- **Evaluate rules against a run.** Find rules with `list_rules` and author rules
  with `create_rule`. Dry-run first: `preview_rule` returns the annotations a
  rule would generate for one run and persists nothing. It takes either a saved
  rule (`rule_id` or `rule_name`) or a fully ad-hoc `draft_rule_config` JSON
  string, so a rule need not be saved to be tested. Use `create_report` when the
  evaluation should persist. To reuse the same rule set across many runs, bundle
  standard rules (`is_external: false`) into a template with `create_report_template`,
  then call `create_report` with `report_template_id`. For a one-off — or for
  ad-hoc rules (`is_external: true`, which the API also calls "external" but
  cannot be attached to a template) — skip the template and pass `rule_ids`,
  `rule_client_keys`, or `rule_version_ids` directly to `create_report`. Track
  progress via `list_report_rule_summaries`.
- **Alert outside Sift when a rule fires.** Find the webhook with
  `list_webhooks`, then pass its id in an item's `webhook_ids` on `create_rule`
  or `update_rule`. On `update_rule` it replaces the rule's set, like
  `asset_ids`, so include the webhooks the rule already calls. Do not write
  webhook actions into `conditions`. These tools cannot create a webhook; when none fits, tell
  the user to create one in the Sift web app.

## Rules that always apply

- **Stop on empty list results.** If any `list_*` tool returns no items, tell
  the user that nothing matched and ask how to proceed. Do not make subsequent
  tool calls using an empty or placeholder name or id from the missing result.
- **Present a returned URL as a Markdown link.** Use the item's name as the
  text, or what an Explore view shows, never a bare id or the word "link". The
  links from `explore_url`, `create_declarative_chart`, and the `View in Sift:`
  line from `sift-cli import` are deliverables. Never invent a URL that a tool
  did not return.
- **Confirm every data-changing write before you run it.** Show the user the
  proposed change and its target, then wait for approval. Chart share links
  are a read-only exception: they save a view, not data, and need no approval.
- **Write tools are off by default.** Read-only is the default access mode.
  Other `create_*` tools, `upload_dataset`, and `append_test_measurements`
  need `--allow-create`. `update_*`, `archive_*`, and `unarchive_*` need
  `--allow-destructive` (which implies create). If a call is blocked, tell the
  user that this access is disabled by default and ask for explicit approval.
  Never widen access silently.
- **A blocked MCP tool is a user policy signal, not a transport error.** If
  the MCP gate blocks a write, do NOT route around it — do not shell to
  `sift-cli import`, `curl` against the REST API, `sift_client` Python, or
  another MCP server that happens to be in destructive mode. Surface the
  block and the exact remediation command; wait for the user to widen access.
  The procedure is in [references/agent-setup.md](references/agent-setup.md).
- **"No dedicated MCP tool" is not the same as "can't do this in MCP".**
  Several creates happen as side effects of other MCP tools — an asset is
  created when `upload_dataset` names one that doesn't exist, a run is
  created when a `create_report`/`create_test_report`/`upload_dataset` names
  one, and a tag is created when `create_annotation` includes a name that
  doesn't exist (there is no `create_tag` tool). When the user asks for a create
  with no matching `create_*` tool, look for the tool that creates it as a side
  effect before falling out of MCP. If that side-effect tool is gated and
  blocked, that IS the block — surface it, do not treat "no `create_asset` tool"
  as license to shell out to REST/gRPC/`sift-cli import`.
- **Choose one profile for the session and keep it.** Never switch profiles to
  recover from a failure. Surface the failure and ask the user.

## Reference files

Read the file that matches the task in front of you. Do not read them all.

| When the task is | Read |
|---|---|
| any `sift-cli` invocation: import, export, config | [references/cli.md](references/cli.md) |
| a declarative chart spec | [references/declarative-charts.md](references/declarative-charts.md) |
| a quick Explore link | [references/explore-links.md](references/explore-links.md) |
| install, update, or diagnose the Sift integration | [references/agent-setup.md](references/agent-setup.md) |
| code written against Sift's libraries or REST API | [references/integration-code.md](references/integration-code.md) |
