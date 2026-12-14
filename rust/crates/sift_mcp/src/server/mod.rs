pub mod core;
pub use core::SiftMcpCore;

pub mod local;
pub use local::SiftMcpLocalServer;

/// The HTTP variant of the server. It serves [`SiftMcpCore`] to remote callers through the gRPC
/// channels a [`crate::GrpcChannelProvider`] supplies, with create and destructive tools always
/// enabled.
///
/// # Delta from the local server
///
/// The HTTP server combines the shared core with file-free variants under `tool/http/`.
/// Caller-supplied filesystem paths are never accepted by the hosted variants.
///
/// Tools:
///
/// | Local behavior | HTTP behavior |
/// | --- | --- |
/// | `get_data` writes a Parquet file. | `export_data` starts a backend export; `get_export_status` returns job state and a download URL. |
/// | `sql` and `upload_dataset` read caller-supplied files. | Not registered. |
/// | `create_artifact`, `update_artifact` can upload a local file. | Write metadata and links only; metadata edits retain existing file content. |
/// | `get_chart_schema` caches a schema file and returns its path. | Returns JSON or a JSON Pointer fragment, without a filesystem cache. |
/// | `create_declarative_chart` can write the spec to a local file. | Returns a backend share link or the validated spec for the client to load. |
/// | `check_for_updates` reports the local `sift-cli` release. | Not registered. |
///
/// Services:
///
/// | Service | HTTP behavior |
/// | --- | --- |
/// | `DataService`, `IngestService` | Local file tools only; not constructed here. |
/// | `ExportService` | Backend-owned exports/jobs; no export bytes are stored in the MCP pod. |
/// | `DeclarativeService` | Request-local credentials and result caches, with a shared HTTP pool and no filesystem cache. Chart tools require a REST endpoint. |
/// | `RemoteFileUploader` | Local artifact uploads only; not constructed here. |
///
/// Other behavior:
///
/// - Prompts are local-only: they direct the agent to `get_data`, `sql`, and `upload_dataset`.
/// - Client events are local-only: their reporter uses the CLI's stored API key.
/// - Feature flags come from a [`crate::FeatureFlagProvider`] on each HTTP request, rather
///   than once at startup. The shared tool-to-flag table applies in both modes.
/// - `--ignore-tool` and the create/destructive launch flags are local-only. HTTP still
///   applies tool feature flags and backend authorization, even though its launch gates pass.
///
/// Core text that still assumes the local server:
///
/// - The `explore_url` description points the agent at `create_declarative_chart` and `get_data`.
/// - The create and destructive gate errors name `sift-cli agent update` flags. The HTTP server
///   never returns them, because both gates always pass.
///
/// A caller-supplied path is an isolation risk on a shared host. Hosted variants avoid those
/// paths entirely; do not add arbitrary server-local paths to their arguments.
pub mod http;
pub use http::SiftMcpHttpServer;
