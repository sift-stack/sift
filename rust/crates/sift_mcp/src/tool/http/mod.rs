use rmcp::handler::server::tool::ToolRouter;

use crate::server::SiftMcpHttpServer;

impl SiftMcpHttpServer {
    /// The tools only the HTTP server has. There are none yet. When the first one is added,
    /// replace this with a `#[tool_router(router = http_router, vis = "pub(crate)")]` impl.
    pub(crate) fn http_router() -> ToolRouter<Self> {
        ToolRouter::new()
    }
}
