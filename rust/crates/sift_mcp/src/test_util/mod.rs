//! Test support: an in-memory gRPC channel and `mockall` mocks of the Sift services.

/// Mock implementations of the Sift protobuf services.
pub mod mock;

/// An in-memory gRPC channel to connect a service under test to a mock server.
pub mod grpc;

use rmcp::{RoleServer, ServerHandler, model::RequestId, service::RequestContext};

/// A request context for calling a tool handler directly in a test. Call it inside a Tokio
/// runtime. The context carries no HTTP request parts and its peer is connected to nothing.
pub fn request_context() -> RequestContext<RoleServer> {
    struct NoServer;
    impl ServerHandler for NoServer {}

    // A context needs a peer, and only a running service can supply one.
    let (transport, _client) = tokio::io::duplex(64);
    let running =
        rmcp::service::serve_directly::<RoleServer, _, _, _, _>(NoServer, transport, None);
    RequestContext::new(RequestId::Number(0), running.peer().clone())
}
