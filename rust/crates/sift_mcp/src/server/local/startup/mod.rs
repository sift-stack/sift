use std::future::{self, Future};

use anyhow::{Context, Result};
use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt,
    model::{ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig},
    service::{MaybeSendFuture, RequestContext},
    transport::stdio,
};

#[cfg(test)]
mod test;

struct StartupErrorServer {
    message: String,
}

impl StartupErrorServer {
    fn new(message: String) -> Self {
        Self { message }
    }

    fn error(&self) -> ErrorData {
        ErrorData::internal_error(
            self.message.clone(),
            Some(serde_json::json!({
                "status": "stopped",
                "reason": "AppUriRequired",
                "diagnostic_command": "sift-cli agent doctor",
            })),
        )
    }
}

impl ServerHandler for StartupErrorServer {
    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = std::result::Result<ListToolsResult, ErrorData>> + MaybeSendFuture + '_
    {
        future::ready(Err(self.error()))
    }

    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(self.message.clone())
    }
}

pub async fn report_startup_error(message: String) -> Result<()> {
    let service = StartupErrorServer::new(message)
        .serve(stdio())
        .await
        .context("failed to start the MCP profile error server")?;
    service
        .waiting()
        .await
        .context("the MCP profile error server stopped unexpectedly")?;
    Ok(())
}
