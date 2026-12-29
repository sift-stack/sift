# Change Log
All notable changes to `sift-cli` will be documented in this file.

This project adheres to [Semantic Versioning](http://semver.org/).

## [Unreleased]

### What's New

- **Breaking:** `sift-cli agent update --profile <name>` and
  `--default-profile` now refresh only the entries that use that profile. They
  no longer move every client to that profile. To move the local server to
  another profile, run `sift-cli agent uninstall`, then
  `sift-cli agent install --profile <name>`.
- `sift-cli agent install --hosted` connects Claude Code and Codex to hosted
  Sift MCP with a `sift.toml` profile. Each profile gets its own entry
  (`sift`, or `sift-<profile>`), so several environments can sit side by side.
  The client gets the API key from the profile when it connects, so the key is
  not stored in the client's config or environment, and a key changed with
  `sift-cli config update` applies at the next connection. Entries are
  read-only unless you add `--allow-write`. Cursor, Gemini CLI, Antigravity
  CLI, and OpenCode cannot get a key this way, so install prints the URL to
  set up by hand. Hosted MCP must be enabled for your organization.
- `sift-cli agent update --hosted` moves Claude Code and Codex from the local
  MCP server to hosted MCP, keeping the profile and access mode.
- **Breaking:** `sift-cli --profile <name> agent uninstall` now removes only
  the local and hosted MCP entries that use that profile, and keeps the skills.
  Run `sift-cli agent uninstall` without `--profile` to remove everything.

## [v0.9.3] - December 14, 2026

### What's New

- IRIG 106 Chapter 10 (`.ch10`) files can now be imported with
  `sift-cli import ch10`. The CLI uploads the file as is and Sift decodes it.
  `--scale-values` converts raw values to engineering units with the file's
  TMATS data conversions, and `--parse-error-policy ignore-error` imports what
  decoded when an analog channel can't be decoded. A Chapter 10 import can't
  add data to an existing run, so `--run-id` is not supported.
- New `list_file_attachments` and `download_file_attachment` tools let agents
  find the files attached to runs, assets, annotations and their comments, test
  reports, and test steps, and fetch each one through a short-lived download
  URL. Agents used to send users to the run page to download these by hand.
- New `archive_run` and `unarchive_run` tools archive and restore runs. Both
  need `--allow-destructive`.
- `list_channels` no longer stops at an empty page. The server can return one
  after it hides channels archived on a run, and later pages can still hold
  matches.

## [v0.9.2] - December 7, 2026

### What's New

- `sift-cli import csv` and `sift-cli import parquet` accept `--time-format custom`
  with `--time-format-str` for timestamps in a custom Unix date format, such as
  `%m-%d-%Y %H:%M:%S`.
- `get_data` keeps rows in ascending timestamp order when a pull spans more
  than one run. A page that held two runs could return the later run first, so
  timestamps went backwards and the file had extra rows.
- `get_data` writes one sample per channel per timestamp in every pull. When
  samples share a timestamp, usually because runs overlap on the asset, the
  file keeps the one from the run whose ID sorts last. Exact copies drop
  silently. When the values differ, the result reports how many timestamps
  that happened at in `conflicting_timestamps`.
- `search_docs` returns a `url` on docs.siftstack.com for each search hit and
  each page read. The tool description tells the agent to link that URL when
  it cites a doc, instead of showing the file path.
- `preview_rule` rejects a draft rule that does not hold exactly one
  condition, and tells the agent to preview each condition as its own draft.
  The backend used to return an internal error for these drafts.
- `create_rule` and `update_rule` tell the agent to put each condition in its
  own rule when a rule holds more than one.
- When a tool stops on a backend error, such as an internal error, rate
  limiting, a timeout or a permission error, the error includes the backend's
  own message after the guidance, up to 500 characters. The error data carries
  it as `backend_message`.

## [v0.9.1] - November 17, 2026

### What's New

- `import` accepts `--leave-run-open`. A finished import marks its run stopped
  and fires run-stop automations unless the flag is set. Stop the run after
  the last import. The flag does nothing when the import has no run.
- `import csv` accepts `--run-id`, the id of an existing run. `--run` creates
  a new run each time, because run names are not unique. Use `--run-id` to
  add a file to a run left open with `--leave-run-open`.
- `SIFT_CONFIG_FILE` sets the path of the config file. When it is set and not
  empty, every command reads that file, and `config create` and `config
  update` write to it. Otherwise the CLI uses `sift.toml` in the user config
  directory, as before. `sift_client` reads the same variable.
- New `list_webhooks` tool lists the webhooks a rule can call. It withholds
  credentials: `target_url` keeps only its scheme and the last two labels of
  its host, each header keeps only its name, and the request body template is
  left out.
- `create_rule` and `update_rule` items take `webhook_ids`, so an agent can
  make a rule call a webhook when it fires. On `update_rule` it replaces the
  rule's set, like `asset_ids`, and the item's `warning` names any webhook it
  detached. Both tools check that each webhook exists and is not archived
  before saving the rule, and refuse webhook actions written into the rule's
  conditions.
- `create_rule` now documents the annotation action, and both rule tools
  refuse a rule without exactly one condition instead of passing on Sift's
  internal error.

## [v0.9.0] - November 16, 2026

### What's New

- MCP update, archive and unarchive tools now write 1 to 100 resources per
  call: `update_rule`, `archive_rule`, `unarchive_rule`, `update_artifact`,
  `archive_artifact`, `unarchive_artifact`, `update_run`, `update_asset`,
  `update_calculated_channel`, `archive_calculated_channel`,
  `unarchive_calculated_channel`, `update_user_defined_function`,
  `archive_user_defined_function`, `unarchive_user_defined_function`,
  `update_report`, and `update_report_template`. Each takes an `items` array
  of the fields it took before. This is a breaking change for existing
  callers; pass a one-element `items` list for one resource. Results use the
  same per-item `successes`, `failures`, and `not_attempted` lists as creates.
  A missing or forbidden resource fails only its own item.
- `archive_rule` and `unarchive_rule` now report a missing rule as not found
  instead of reporting success.
- `update_annotation` takes `selected_indices` over `annotation_ids`, so an
  approval host can apply the shared changes to some ids and not others. It
  takes up to 1000 ids, or up to 100 when it runs under an approval host
  (`sift-cli mcp --chat`). Archiving and unarchiving now run per id. The result
  now uses the same per-item `successes`, `failures`, and `not_attempted` lists
  as the other bulk writes, indexed by position in `annotation_ids`. Each
  success holds a compact `annotation_id`, `name`, `state`, `is_archived` and
  `url`, not the full annotation. This is a breaking change: the
  `batch_archive_error` and `archive_skipped` fields are removed.
- Bulk write results no longer repeat a `next_step` inside every item. The
  call-level `next_step` covers the whole batch, and an item carries a `warning`
  only when it needs attention, such as a calculated channel that will not
  evaluate on some assets. `create_artifact` and `update_artifact` items keep a
  one-line `next_step` naming the artifact and version.
- MCP `create_declarative_chart` takes an optional `surface`: `explore`,
  `canvas`, `edge`, or `agents` (agent chat). The default is `agents` inside
  Sift Agents and `explore` elsewhere. It validates the spec for that surface and
  delivers it only when Sift reports no warnings. Otherwise it returns the
  warnings, the parts the surface does not draw, and creates no share link.
  `accept_warnings` delivers the spec anyway, for authoring ahead of support
  that is coming. For Canvas and Sift Edge Desktop it returns the steps to load
  the spec instead of saving a share link. Invalid specs now report each error
  with its JSON Pointer path.
- MCP `create_declarative_chart` takes an optional `output` path. On any
  surface, it writes the delivered spec to that local file. Sending the spec
  just delivered again, to save it, repeats no request to Sift.
- MCP create tools now create 1 to 100 resources per call. `create_annotation`,
  `create_rule`, `create_calculated_channel`, `create_user_defined_function`,
  `create_report`, `create_report_template`, `create_test_report`, and
  `create_artifact` take an `items` array of the fields each one took before.
  This is a breaking change for existing callers; pass a one-element `items`
  list for one resource. `create_annotation` takes `run_id` and
  `organization_id` once, at the top level, for every item. Results list each
  item's outcome by index under `successes`, `failures`, and `not_attempted`.
  An item-specific failure does not stop the others.
- Single-item MCP creates no longer retry on `Unavailable`, to avoid duplicate
  resources. Reads after a create keep their retry.

## [v0.8.3] - November 11, 2026

### What's New

- MCP `list_reports`, `create_report` and `update_report` no longer return the
  per-rule `summaries` of a report. A listing of reports with many rules could
  be megabytes large. Each report now carries `rule_count`, `num_open`,
  `num_failed`, `num_passed` and `rule_status_counts`. Call
  `list_report_rule_summaries` for the per-rule detail.

## [v0.8.2] - November 10, 2026

### What's New

- MCP `get_chart_schema` caches the deployment's declarative chart schema
  locally for 24 hours. `create_declarative_chart` saves a validated spec as an
  Explore share link, available in read-only mode without confirmation because
  it changes no telemetry or other Sift resources. `sift-cli get chart-schema`
  exports a fresh schema to standard output or a file.
- Chart creation now distinguishes invalid specs from other request errors, so
  agents only try to repair specs rejected by validation. The bundled guidance
  also directs agents to use run-scoped sources for saved calculated channels.

## [v0.8.1] - November 9, 2026

### What's New

- MCP `get_data` takes an optional `expressions_json` parameter that evaluates
  unsaved CEL expressions for the asset and run and writes each one as its own
  Parquet column. Agents can test a calculated channel before proposing to save
  it, without writing a new version to the organization. Entries that do not
  resolve are listed in `unresolved_calculated_channels` with the API's reason.
- `export` now exits with an error when the server does not return an export
  job. Before, `export --no-wait` printed a blank job ID, linked to the jobs
  page with an empty `jobId`, and exited 0. Without `--no-wait`, it failed with
  `failed to retrieve job by ID`. Scripts that relied on exit status 0 now
  fail.

## [v0.8.0] - November 3, 2026

### What's New

- MCP `list_*` tools now write `count`, `has_more`, `unmatched_fields`, and
  any other metadata ahead of the items in their text result, so these keys
  survive when an agent harness truncates a large result from the end.
  `structuredContent` is unchanged.
- `config update` without field flags no longer prints `Nothing to update.`
  and exits 0. In a terminal, it now opens an interactive editor. Outside a
  terminal, it exits with status 2. Scripts that call it with no flags now
  fail.
- `config update` stops with a pointer to `config create` when the config file
  is missing. When `--profile` names a profile that does not exist, the
  interactive editor stops the same way. Field flags still create a new named
  profile.
- `config create` now prompts for the profile values in a terminal. It also
  creates new profiles: `sift-cli --profile staging config create`, or, without
  `--profile`, it asks for a name when the default profile is already set up.
  Outside a terminal, it still creates only an empty file.
- The interactive editor lists named profiles to pick from and shows the
  current value of each field. Type a new value to change a field, or leave it
  blank to keep the current value. The API key is not
  shown while you type it. Before it saves, the editor lists only the changed
  fields, with the key masked to its last four characters. It writes nothing
  when no field changed. The confirmation now defaults to yes.
- `--profile default` now selects the top-level profile in every command. Before,
  it looked for a `[default]` table, so `sift-cli --profile default ping`
  failed on a file with only top-level keys. A file that has a `[default]`
  table still uses that table.
- `config update` with field flags prints the fields that changed. It reports
  `No changes` and does not write the file when the values are already set.
- The artifact MCP tools no longer create structured artifacts, because Sift
  no longer supports them. `create_artifact` and `update_artifact` no longer
  accept `payload`, and `create_artifact` rejects `storage_class: "structured"`
  as an unknown storage class. To store JSON, write it to a `.json` file and
  pass it as `file_path`.

## [v0.7.6] - October 26, 2026

### What's New

- `sift-cli export run` and `sift-cli export asset` accept `--no-wait`. The
  command starts the export, prints the job ID and a link to the job on the
  Sift jobs page, and exits without downloading. Nothing is written to
  `--output`.
- `preview_rule`, `list_rule_versions`, `list_calculated_channel_versions`, and
  `list_report_rule_summaries` now show their results to the agent. Their text
  content used to hold only the next-step sentence, so clients that show the
  model only that text, such as Claude Code, never saw the data, and agents
  retried `preview_rule` expecting results.


## [v0.7.5] - October 19, 2026

### What's New

- Building `sift-cli` from source works again. crates.io yanked every `zip`
  release before 9.0.3, so Cargo could no longer resolve the `zip = "8.2"`
  requirement. The workspace now depends on `zip` 9 and commits its
  `Cargo.lock`, so a build from a release tag uses the versions pinned there.
- `get_data` no longer matches archived runs by `run_name`. Before, an archived
  run with the same name as an active one could supply the data in its place.
  A name that matches more than one active run now fails and lists the
  candidate run ids.
- `get_data` accepts `run_id` in place of `run_name`. It is the only way to
  fetch an archived run. The result names the run in `run_id` and sets
  `run_archived` when the run is archived.
- The artifact tools now return the artifact's Sift web link. `list_artifacts`
  rows carry `url`, and `list_artifact_versions`, `download_artifact`,
  `create_artifact`, `update_artifact`, `archive_artifact`, and
  `unarchive_artifact` return `artifact_url`. `download_artifact` links the
  requested version when `artifact_version_id` is set. Agents link the artifact
  page instead of the Sift home page.
- A name with a stray `[` or `]`, such as `results v2].csv`, no longer breaks
  the Markdown link a tool tells the agent to show.
- The Sift skill now says to present a URL a tool returns as a Markdown link
  named for the item, the same as the tools say. It used to ask for plain
  text, so agents got conflicting instructions.

## [v0.7.4] - October 14, 2026

### What's New

- `create_artifact` and the Sift skill now say which link relation to use:
  `source` for the run or asset an artifact was built from, and `derived_from`
  only for another artifact. Agents no longer send `derived_from` for a run and
  get the call rejected.
- `create_report_template` and `update_report_template` now return a
  `report_template_url` link to the template, and `list_report_templates` adds a
  `url` to each template. Agents no longer link a new template to a report's
  page.

## [v0.7.3] - October 7, 2026

### What's New

- `get_data` and `sql` no longer leave an empty Parquet file at `output` when a
  call fails. A failed call also keeps any existing file there.
- `get_data` now requests 100,000 values per page instead of 200, so large pulls
  take far fewer round trips and are much less likely to hit the MCP client's
  request timeout.

## [v0.7.2] - September 29, 2026

### What's New

- `sift-cli mcp` now sends a `User-Agent` when it fetches account feature flags.
  Hosts that reject requests without one no longer disable flag-gated tools.

## [v0.7.1] - September 22, 2026

### What's New

- `get_data` and `sql` now create missing parent directories for `output`.

## [v0.7.0] - September 21, 2026

### What's New

- Added a repeatable, comma-delimited `--ignore-tool <NAME>` flag to `sift-cli mcp`
  that leaves the named tools unregistered. Unknown tool names fail startup.
- `get_data` accepts `channel_id` and `channel_ids` to target specific channel
  registrations. Use exactly one selector: IDs, `channel_names`, or
  `channel_regex`. `empty_channels` now reports raw channel IDs instead of
  names, so a name shared by several registrations no longer hides which one
  returned no samples. Calculated channels are reported by their query key.

## [v0.6.0] - September 17, 2026

### What's New

- Artifact MCP tools now support generic artifact storage classes, structured
  JSON payloads, metadata, links, CEL filtering, ordering, archiving,
  unarchiving, and listing an artifact's version history.
- `sift-cli agent install`, `update`, `doctor`, and `uninstall` now support
  Gemini CLI and Antigravity CLI.

## [v0.5.0] - September 3, 2026

### What's New

- MCAP (`.mcap`) files can now be imported with `sift-cli import mcap`. Every
  decodable topic is imported one channel per flattened field, named
  `<topic>.<field path>`. Only ROS 2 topics (`cdr` messages with `ros2msg`
  schemas) are supported. `--preview` lists the detected channels client-side
  before any upload, and reports the topics it had to skip. Flags cover
  timestamp anchoring for logs on a non-Unix epoch (`--relative-start-time`),
  importing metadata records as run metadata (`--metadata-record`),
  recoverable-error handling (`--parse-error-policy`), and how
  variable-cardinality fields are imported (`--complex-types-import-mode`).
- `create_artifact` accepts a `file_path` and uploads the file as the new
  version's content (streamed to Sift's file store, up to 1 GiB). The response
  then carries the file's name, mime type, `remote_file_id`, and a signed
  `download_url`.
- Updated `rmcp` to 3.2.0. A client that names protocol version `2026-07-28`
  over a legacy `initialize` handshake is now answered with `2025-11-25`, as
  that revision has no handshake; stateless 2026 clients are unaffected.
- Added artifact MCP tools: `list_artifacts`, `download_artifact`, and
  `create_artifact`, backed by public `sift.artifacts.v1.ArtifactService`.
  `create_artifact` writes artifact metadata (and can link a new artifact to a
  conversation). Creating requires `--allow-create`; appending a version to an
  existing artifact also requires `--allow-destructive`. `download_artifact` returns
  a `download_url` when the version has uploaded bytes and fails instead of
  returning a partial artifact when that URL cannot be minted. These tools are
  enabled per account by the agents feature flag, resolved at server startup.
- Some MCP tools are now enabled per account by feature flags resolved at server
  startup. A tool absent from the tool list needs its account flag enabled and an
  MCP restart.
- Explore links now carry one source type. The MCP `explore_url` tool accepts
  only `asset_ids` and `run_ids`, and rejects them together with
  `INVALID_PARAMS` unless the new `include_assets_and_runs` flag is set. This
  prevents ambiguous name resolution and stops an agent from mixing an asset
  and run into one view on its own. `sift-cli import` links to the run it
  imported into, and falls back to the asset only when there is no run.
- Added MCP tools for managing calculated channels: `list_calculated_channels`,
  `list_calculated_channel_versions`, `create_calculated_channel`,
  `update_calculated_channel`, `archive_calculated_channel`, and
  `unarchive_calculated_channel`.
- `get_data` now serves saved calculated channels. A name in `channel_names`
  with no raw-channel match resolves as an active saved calculated channel for
  the asset and run; unresolvable names are reported explicitly.
- `get_data` now accepts `asset_id` as an alternative to `asset_name`; exactly
  one must be set.
- Added `preview_rule`, which dry-runs a saved rule or an ad-hoc draft rule
  config against a run without persisting anything.
- Added MCP tools for managing user-defined functions:
  `list_user_defined_functions`, `list_user_defined_function_versions`,
  `create_user_defined_function`, `update_user_defined_function`,
  `archive_user_defined_function`, and `unarchive_user_defined_function`.
- `update_annotation` now requires `annotation_ids` instead of `annotation_id`,
  a breaking change for existing callers; pass a one-element list for one
  annotation. It updates 1 to 1000 annotations per call with per-ID failure
  reporting, and its new `is_archived` parameter archives or unarchives
  annotations.
- Refreshed the bundled Sift agent skill to cover the expanded MCP tool surface.
- `sift-cli` update messages now use the stable installers at
  `api.siftstack.com/install/sift-cli` instead of version-specific GitHub
  release URLs.
- MCP startup now waits for its initial release check and tells agents to repeat
  an available update notice in every session.

## [v0.4.4] - August 24, 2026

### What's New

- Added `sift-cli get asset`, the first of the new `get` subcommands for
  discovering data in Sift from the terminal. It takes `--filter` with a CEL
  expression, `--limit` (default 50), and `--output-format` (`text` or
  `json`).
- MCP `list_*` tools now accept an optional `fields` projection that keeps
  only the named fields on each item, cutting response size for wide objects.
  Names match case-insensitively and ignore underscores and hyphens; names
  that match nothing are reported back in `unmatched_fields`.
- MCP `list_*` responses now report `count` (items in the returned page) and
  `has_more` (whether results were truncated at `limit`), so agents can tell
  a complete listing from a capped one.
- Added a `--disable-nonessential-traffic` flag to `sift-cli mcp` that stops
  the MCP server from making non-essential network requests. Release checks
  stay under `--disable-update-check`.
- `sift-cli agent install` now works in headless environments (container
  builds, CI). A client's config directory counts as detection even when its
  binary is not on PATH, the skill always installs (it is plain file IO), and
  a client-CLI-backed MCP registration that cannot run is skipped with a
  warning instead of failing the install. `agent doctor` reports such a
  registration as a warning rather than an error.
- Added an optional `--path <DIR>` to `sift-cli agent install` that installs
  the agent skill into the named directory in addition to every detected
  client, for image builds and other environments that package the skill at a
  fixed location. The directory receives `SKILL.md` and `references/`
  directly; rerun with the same `--path` to refresh it. Without `--path`, the
  skill installs only to the default locations for detected clients.

## [v0.4.1] - August 10, 2026

### What's New

- Added an `--allow-create` MCP access tier alongside `--allow-destructive`.
  The server now recognizes three tiers: read-only (default), create (enables
  `create_*`, `upload_dataset`, `append_test_measurements`), and destructive
  (implies create; enables `update_*`, `archive_*`, `unarchive_*`). The flag is
  available on `sift-cli mcp`, `sift-cli agent install`, and
  `sift-cli agent update`; blocked calls now name the exact remediation command
  for the tier they need.
- Add in `check_for_updates` tool into MCP that proactively checks to see if
  the current `sift-cli` version is out of date. Token optimized. If outdated,
  provides a clear installation path for the latest version.

## [v0.4.0] - August 5, 2026

### What's New

- Added `sift-cli agent install`, `update`, `doctor`, and `uninstall` for
  stateless, lockstep management of the release-matched Sift skill and MCP
  sidecar across detected Claude Code, Codex, Cursor, and OpenCode clients.
  Cursor and OpenCode support is new in this release.
- Added safe-by-default, lockstep MCP access controls: install defaults to
  read-only, update preserves the existing mode, explicit flags enable or
  disable destructive tools for all detected clients, and doctor reports mixed
  modes.
- The `agent` command and `mcp` sidecar are no longer behind a Cargo feature
  and ship in every build. `cargo build -p sift_cli` now includes them by
  default; the prior `--features mcp` flag is gone.
- Split the installed skill into a router (`SKILL.md`) plus dedicated
  reference files under `references/` for better token efficiency and clearer
  agent guidance.
- Added a `list_users` MCP tool. Combined with the other list tools, this
  supports patterns like "runs I created" or "assets created by <teammate>"
  without guessing IDs.
- Added report-template MCP tools: `list_report_templates`,
  `create_report_template`, and `update_report_template`. Templates bundle a
  reusable set of rules that any `create_report` call can inherit via
  `report_template_id`.
- Improved MCP filter guidance: agents default `is_archived == false` on
  every list call, use regex/case-insensitive matching
  (`name.matches("(?i)...")`) instead of `==` for text search, and always
  pass `limit` to keep results within the context window.
- MCP tool calls no longer proceed on an empty list result. Empty lists
  surface to the user for guidance instead of triggering a follow-up call
  with an empty ID.
- Added an opt-in `test-reports` Cargo feature on `sift_mcp` (forwarded from
  `sift_cli`) that gates the test-report tools. Off by default; enable with
  `--features test-reports` when a build needs them.
- Added `app_uri` as a required profile field. Profile setup now asks for the
  web app origin. `sift-cli agent doctor` treats a missing value as an error and
  prints the config command. `sift-cli mcp` does not expose tools for an
  incomplete profile. MCP links now use only the selected profile value. The
  MCP tool-list error includes the config command.
- Removed the project-scoped `install agent-skills` workflow. Existing Sift
  blocks in project `AGENTS.md` files must be removed manually because the new
  lifecycle is user-scoped.
- Reduced MCP list defaults from 200 records to 50 and the maximum from 1000 to
  200 to protect agent context windows.
- Removed the MCP server, built-in prompt, and agent skill pages from the
  bundled `sift-cli` documentation. The agent-facing tool surface is documented
  in the installed skill instead.
- Replaced the ASCII loading indicator with a braille spinner across the
  `agent` commands.

### Bug Fixes

- `create_report` now actually starts the rule evaluation for the new report
  instead of leaving it in the initial state.
- Various fixes surfaced during the internal alpha across the MCP data,
  reports, and rules tools.

## [v0.3.0] - July 13, 2026

### What's New

#### ULog imports
PX4 ULog (`.ulg`) files can now be imported directly with `sift-cli import ulog`. Every logged topic is imported one channel per field, named `<message>_<multi_id>.<field>`, and logged status text becomes `log_messages` channels. `--preview` lists the detected channels client-side before any upload. Flags cover timestamp anchoring for logs without a GPS time fix (`--relative-start-time`), importing info and parameter values as run metadata (`--info-key`, `--param-key`), and recoverable-error handling (`--parse-error-policy`).

#### Version command with update checks
`sift-cli --version` (`-V`) prints the installed version, checks GitHub for the latest release, and prints an install command when a newer version is available.

#### Help pages overhaul
Every `sift-cli` subcommand's help page is now grouped by section (required, optional, and per-topic headings like `Time` and `Advanced`) and ends with a concrete example. Running a subcommand with no arguments prints the help page instead of a bare error.

Two import commands changed shape so each help page only lists the flags that apply:
- `import hdf5 --schema <SCHEMA>` splits into `import hdf5 one-d`, `two-d`, and `compound`.
- `import parquet cpr --mode <MODE>` splits into `import parquet cpr single` and `multi`.

### Bug Fixes
- `sift-cli doc` now prints a clickable `http://localhost:<port>` URL when the server binds to `0.0.0.0`, instead of the non-clickable `tcp://0.0.0.0:<port>`.
- `sift-cli install completions` now carries a help description alongside `install agent-skills`.

### Full Changelog
- [ULog imports](https://github.com/sift-stack/sift/commit/535774fa9)
- [`sift-cli --version` with update checks](https://github.com/sift-stack/sift/commit/883386f5c)
- [Help pages overhaul](https://github.com/sift-stack/sift/pull/675)
- [Clickable localhost URL for doc server](https://github.com/sift-stack/sift/commit/32293298b)
- [Help description for `install completions`](https://github.com/sift-stack/sift/commit/0c8549d1e)

## [v0.3.0-alpha.1] - June 26, 2026

### What's New

#### MCP server is always bundled
The `mcp` Cargo feature is gone. Every `sift-cli` build ships with the MCP server, so users register it with one line (`claude mcp add sift -- sift-cli mcp`) without rebuilding from source.

#### Major MCP tool expansion
The MCP surface grew substantially. New domain-oriented routers cover:
- **Annotations:** `list_annotations`, `create_annotation`, `update_annotation`.
- **Reports:** `list_reports`, `list_report_rule_summaries`, `create_report`, `update_report`.
- **Rules:** `list_rules`, `list_rule_versions`, `create_rule`, `update_rule`, `archive_rule`, `unarchive_rule`.
- **Test results:** `list_test_reports`, `create_test_report`, `list_test_steps`, `count_test_steps`, `list_test_measurements`, `count_test_measurements`, `append_test_measurements`.
- **Docs:** `search_docs` searches and reads Sift's product documentation (`docs.siftstack.com`), including the REST/gRPC API reference, in a single tool with search and read modes.
- **Assets:** `update_asset` joins the existing `list_assets`.
- **Runs:** `update_run` joins the existing `list_runs`.

#### MCP rate-limiting and retries
Rate-limited responses from the Sift API are surfaced to the agent with structured guidance to back off, and a shared retry policy handles `Unavailable` errors with exponential backoff plus jitter across every service.

#### Imports return an Explore URL
Every `sift-cli import` subcommand now prints an Explore URL when the upload finishes, so users jump straight to the imported data. Configure the destination web app with the new `app_uri` field via `sift-cli config update --app-uri ...`.

#### Tool recipe guide
A new `rust/crates/sift_mcp/CLAUDE.md` documents the recipe for adding MCP tools end to end: anti-bloat gate, service/tool split, flat parameter rules, description structure, field-mask handling for updates, and the pre-merge checklist. The skill files (`SKILL.md` / `AGENTS.md`) were updated in lockstep.

### Bug Fixes
- Corrected wording on the `update_asset` tool description.

### Full Changelog
- [MCP rate-limiting](https://github.com/sift-stack/sift/commit/9eb9250a2)
- [Tool recipe guide and domain router refactor](https://github.com/sift-stack/sift/commit/679ca6fa2)
- [`update_asset` tool](https://github.com/sift-stack/sift/commit/2df0f1461)
- [CLI guidance in agent skills](https://github.com/sift-stack/sift/commit/46599f164)
- [Data review tools (annotations, reports, rules, runs)](https://github.com/sift-stack/sift/commit/5959d16ff)
- [Fix wording on `update_asset`](https://github.com/sift-stack/sift/commit/55a15dc0d)
- [Test results MCP tools](https://github.com/sift-stack/sift/commit/6945f8474)
- [Return Explore URL after import](https://github.com/sift-stack/sift/commit/25259625f)
- [Drop the `mcp` feature flag](https://github.com/sift-stack/sift/commit/09478bcd5)
- [Docs search MCP tool](https://github.com/sift-stack/sift/commit/af2d878bf)

## [v0.2.0] - June 12, 2026

### What's New

#### New file format support
HDF5 and TDMS files can now be imported directly. HDF5 supports one-dimensional, two-dimensional, and compound dataset layouts, with recursive traversal of nested groups, automatic detection of time-stamp channels, and a preview mode that surfaces any datasets the parser couldn't map.

#### Parquet import and export improvements
Parquet imports now run schema detection client-side, auto-detect the time column, and recognize `scpr` / `mcpr` shapes. Parquet is also added as an export format with its own CLI flags.

#### `ping` subcommand
A new `sift-cli ping` verifies your credentials and connectivity to Sift before running any data operations.

#### Bundled documentation
`sift-cli doc` serves a bundled documentation site locally, generated from mdBook sources committed alongside the CLI.

#### Quality of life
- `sift-cli config update` allows partial updates instead of requiring every field.
- Windows builds with the vendored HDF5 dependency now link against the static MSVC CRT.

### Bug Fixes
- Recursive and nested HDF5 imports now work correctly.

### Full Changelog
- [HDF5 imports](https://github.com/sift-stack/sift/commit/4b269e842)
- [TDMS imports](https://github.com/sift-stack/sift/commit/d1cbf7e26)
- [Parquet client-side schema detection](https://github.com/sift-stack/sift/commit/05fc9c383)
- [Parquet `scpr` / `mcpr` imports](https://github.com/sift-stack/sift/commit/2d07ea629)
- [Parquet export CLI args](https://github.com/sift-stack/sift/commit/ab47756b5)
- [Auto-detect Parquet time columns](https://github.com/sift-stack/sift/commit/633be813d)
- [HDF5 / TDMS preview shows time-stamp channels](https://github.com/sift-stack/sift/commit/34fb87146)
- [Surface skipped HDF5 channels in preview](https://github.com/sift-stack/sift/commit/a486bbde9)
- [`ping` subcommand](https://github.com/sift-stack/sift/commit/f4bf87852)
- [Bundled CLI documentation](https://github.com/sift-stack/sift/commit/ce4b30389)
- [Fix recursive HDF5 imports](https://github.com/sift-stack/sift/commit/565294bdf)
- [Allow partial config updates](https://github.com/sift-stack/sift/commit/f45a79708)
- [Static MSVC CRT for vendored HDF5 on Windows](https://github.com/sift-stack/sift/commit/a7c215a13)

## [v0.1.0] - March 23, 2026

### What's New

#### Calculated channel support
The CLI now supports calculated channels when exporting data.

#### Binary renamed to `sift-cli`
The final binary has been renamed from `sift_cli` to `sift-cli` to follow new standardized naming conventions across Sift tools.

### Full Changelog
- [Support calculated channels in CLI](https://github.com/sift-stack/sift/commit/666ad02d)
