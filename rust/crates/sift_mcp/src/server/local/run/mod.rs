use anyhow::{Context, Result};
use rmcp::{ServiceExt, transport::stdio};

use super::{SiftMcpLocalServer, update::UpdateCheckReceiver};
use crate::{
    ClientName, FeatureFlags,
    client_event::{ClientEventConfig, ClientEventReporter},
    grpc::GrpcChannel,
    service::remote_files::RestConfig,
};

#[cfg(test)]
mod test;

struct RunConfig {
    app_uri: String,
    allow_create: bool,
    allow_destructive: bool,
    cli_version: String,
    update_check: Option<UpdateCheckReceiver>,
    client_event_reporter: ClientEventReporter,
    feature_flags: FeatureFlags,
    rest_config: Option<RestConfig>,
    ignored_tools: Vec<String>,
    client_name: ClientName,
}

// A canceled server future must not leave a detached download owning its cache.
struct ChartSchemaDownload(Option<tokio::task::JoinHandle<()>>);

impl RunConfig {
    async fn run(self, channel: GrpcChannel) -> Result<()> {
        let has_rest_config = self.rest_config.is_some();
        let server = SiftMcpLocalServer::new_with_client_events(
            channel,
            self.app_uri,
            self.allow_create,
            self.allow_destructive,
            self.cli_version,
            self.update_check,
            self.client_event_reporter,
            self.feature_flags,
            self.rest_config,
            self.ignored_tools,
        )?
        .with_require_selection(self.client_name == ClientName::Chat);
        let _schema_download =
            ChartSchemaDownload(ChartSchemaDownload::start(&server, has_rest_config));
        let service = server
            .serve(stdio())
            .await
            .context("failed to start MCP server")?;
        service
            .waiting()
            .await
            .context("MCP server terminated unexpectedly")?;
        Ok(())
    }
}

impl ChartSchemaDownload {
    /// Refresh the machine-local schema cache if needed without delaying MCP
    /// initialization or unrelated tools. A failed refresh is reported by the
    /// schema tool, which retries on demand.
    fn start(
        server: &SiftMcpLocalServer,
        has_rest_config: bool,
    ) -> Option<tokio::task::JoinHandle<()>> {
        if !has_rest_config || !server.tool_router.has_route("get_chart_schema") {
            return None;
        }
        let declarative = server.declarative_service.clone();
        Some(tokio::spawn(async move {
            if let Err(error) = declarative.chart_schema_path().await {
                eprintln!("Could not refresh the cached chart schema: {error:#}");
            }
        }))
    }
}

impl Drop for ChartSchemaDownload {
    fn drop(&mut self) {
        if let Some(task) = &self.0 {
            task.abort();
        }
    }
}

/// Runs the server, reporting anonymous tool-call events only when a client
/// event config is supplied. `None` leaves the server silent, which is what
/// `sift-cli mcp --disable-nonessential-traffic` passes.
#[allow(clippy::too_many_arguments)]
pub async fn run_with_client_events(
    channel: GrpcChannel,
    app_uri: String,
    allow_create: bool,
    allow_destructive: bool,
    cli_version: String,
    update_check: Option<UpdateCheckReceiver>,
    client_event_config: Option<ClientEventConfig>,
    feature_flags: FeatureFlags,
    rest_config: Option<RestConfig>,
    ignored_tools: Vec<String>,
    client_name: ClientName,
) -> Result<()> {
    let client_event_reporter =
        ClientEventReporter::from_config(client_event_config, client_name, &cli_version);
    let rest_config = rest_config.map(|config| RestConfig {
        client_name,
        ..config
    });
    RunConfig {
        app_uri,
        allow_create,
        allow_destructive,
        cli_version,
        update_check,
        client_event_reporter,
        feature_flags,
        rest_config,
        ignored_tools,
        client_name,
    }
    .run(channel)
    .await
}
