use clap::crate_version;

mod client_event;
pub use client_event::ClientEventConfig;

mod grpc;
pub use grpc::{GrpcChannel, GrpcChannelProvider, SimpleGrpcChannelProvider, grpc_channel};

mod feature_flags;
pub use feature_flags::{FeatureFlagClient, FeatureFlagFuture, FeatureFlagProvider, FeatureFlags};
pub use service::declarative::DeclarativeService;
pub use service::remote_files::RestConfig;

mod server;
pub use server::{
    SiftMcpHttpServer,
    local::{
        run::run_with_client_events,
        startup::report_startup_error,
        update::{UpdateCheck, UpdateCheckReceiver},
    },
};

mod error;
mod policy;
mod service;
mod tool;

#[cfg(test)]
mod test_util;

/// Names this server in the User-Agent of every request it sends to Sift,
/// which is how Sift attributes the activity. It also picks defaults for where
/// the server runs, such as the chart surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClientName {
    /// Local MCP
    #[default]
    SiftMcp,

    /// Hosted MCP
    SiftHostedMcp,

    /// The server running inside a Sift chat pod.
    Chat,
}

impl ClientName {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::SiftMcp => "sift_mcp",
            Self::SiftHostedMcp => "sift_hosted_mcp",
            Self::Chat => "chat",
        }
    }
}

/// The gRPC user agent the caller sets on the channel it builds for this server.
pub fn grpc_user_agent(client_name: ClientName) -> String {
    format!("{}/{}", client_name.as_str(), crate_version!())
}

#[test]
fn grpc_user_agent_names_the_client() {
    let version = clap::crate_version!();
    assert_eq!(
        grpc_user_agent(ClientName::SiftMcp),
        format!("sift_mcp/{version}")
    );
    assert_eq!(grpc_user_agent(ClientName::Chat), format!("chat/{version}"));
}
