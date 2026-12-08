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
/// The parts below exist on [`SiftMcpLocalServer`] and are absent here. Each one reads or writes
/// a path on the machine that runs the server, or needs a credential the HTTP server does not
/// hold. Address the reason before moving a tool into `tool/core/` or adding an HTTP version of
/// it under `tool/http/`.
///
/// Tools:
///
/// | Tool | Why it is absent |
/// | --- | --- |
/// | `get_data` | Writes a Parquet file to a caller-supplied path. |
/// | `sql` | Reads Parquet files from caller-supplied paths and writes one. |
/// | `upload_dataset` | Reads a Parquet file from a caller-supplied path. |
/// | `create_artifact`, `update_artifact` | Read a file from a caller-supplied path and upload it over REST. |
/// | `get_chart_schema` | Caches the schema on disk and returns the path; fetches it over REST. |
/// | `create_declarative_chart` | Writes the spec to a caller-supplied path; validates and saves it over REST. |
/// | `check_for_updates` | Reports the `sift-cli` release, which a remote caller does not run. |
///
/// Services:
///
/// | Service | Why it is absent |
/// | --- | --- |
/// | `DataService` | Backs `get_data` and `sql`. |
/// | `IngestService` | Backs `upload_dataset`. |
/// | `DeclarativeService` | Backs the two chart tools; needs the REST endpoint and API key. |
/// | `RemoteFileUploader` | Backs artifact file uploads; needs the REST endpoint and API key. |
///
/// Other behavior:
///
/// - Prompts. They direct the agent to `get_data`, `sql`, and `upload_dataset`.
/// - Client events. The reporter posts to the REST endpoint with the API key.
/// - Feature flags come from a [`crate::FeatureFlagProvider`] on each request, not once at startup.
/// - `--ignore-tool` and the create and destructive launch flags.
///
/// Core text that still assumes the local server:
///
/// - The `explore_url` description points the agent at `create_declarative_chart` and `get_data`,
///   and the `list_artifact_versions` description names `update_artifact`.
/// - The create and destructive gate errors name `sift-cli agent update` flags. The HTTP server
///   never returns them, because both gates always pass.
///
/// A path a caller supplies is the isolation problem: on a shared host it lets one user name
/// another user's file. An HTTP version of a file tool must take a name inside a workspace keyed
/// by the authenticated identity, never a path.
pub mod http;
pub use http::SiftMcpHttpServer;
