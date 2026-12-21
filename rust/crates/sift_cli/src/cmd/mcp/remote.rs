//! `sift-cli mcp --remote`: forwards stdio MCP traffic to hosted Sift MCP.
//!
//! The profile's API key is added here, so it never appears in the MCP
//! client's configuration or environment.

use std::{future::poll_fn, process::ExitCode, sync::Arc, task::Poll};

use anyhow::{Context as _, Result, anyhow, bail};
use rmcp::{
    RoleClient, RoleServer,
    model::{ErrorData, JsonRpcMessage, ServerJsonRpcMessage},
    transport::{
        IntoTransport, StreamableHttpClientTransport, Transport, stdio,
        streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use tokio::task::JoinSet;

use crate::cli::McpArgs;
use crate::cmd::{Context, version};

/// Error for a create-only request on hosted MCP, which has no create-only level.
pub(crate) const NO_HOSTED_CREATE: &str = "Hosted Sift MCP cannot limit a connection to \
     creates. Use `--allow-write` to allow every action that the API key's permissions \
     allow, or remove `--allow-create` for read-only access.";

#[cfg(test)]
mod tests;

pub async fn run(ctx: Context, args: McpArgs) -> Result<ExitCode> {
    super::init_tracing();

    let allow_write = match allow_write(&args) {
        Ok(allow_write) => allow_write,
        Err(error) => return super::report_startup_error(error).await,
    };
    let url = match endpoint(&ctx.rest_uri, allow_write) {
        Ok(url) => url,
        Err(error) => return super::report_startup_error(error).await,
    };
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        %url,
        "forwarding MCP traffic to hosted Sift MCP"
    );

    let remote = hosted_transport(&url, ctx.api_key)?;
    forward(stdio().into_transport(), remote, &url).await?;
    Ok(ExitCode::SUCCESS)
}

fn hosted_transport(
    url: &str,
    api_key: String,
) -> Result<StreamableHttpClientTransport<reqwest::Client>> {
    let http = reqwest::Client::builder()
        .user_agent(version::USER_AGENT)
        // A redirect would drop the read-only query and still send the API key.
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("failed to build the HTTP client for hosted Sift MCP")?;
    Ok(StreamableHttpClientTransport::with_client(
        http,
        StreamableHttpClientTransportConfig::with_uri(url).auth_header(api_key),
    ))
}

/// Whether the hosted connection may change data. Fails on `--allow-create`
/// without `--allow-destructive`.
fn allow_write(args: &McpArgs) -> Result<bool> {
    if args.allow_create && !args.allow_destructive {
        return Err(anyhow!(NO_HOSTED_CREATE));
    }
    Ok(args.allow_write || args.allow_destructive)
}

/// The hosted MCP URL under `rest_uri`. Fails when `rest_uri` is not a URL or
/// has a query or fragment, which would hide the read-only query.
fn endpoint(rest_uri: &str, allow_write: bool) -> Result<String> {
    let mut url = reqwest::Url::parse(rest_uri)
        .with_context(|| format!("the profile's rest_uri `{rest_uri}` is not a valid URL"))?;
    if url.query().is_some() || url.fragment().is_some() {
        bail!("the profile's rest_uri `{rest_uri}` must not have a query or fragment");
    }
    url.path_segments_mut()
        .map_err(|()| anyhow!("the profile's rest_uri `{rest_uri}` is not an HTTP URL"))?
        .pop_if_empty()
        .push("mcp");
    if !allow_write {
        url.set_query(Some("read-only=true"));
    }
    Ok(url.into())
}

/// Pipes messages between the local client and the hosted server until either
/// side closes. A request that cannot be delivered gets a JSON-RPC error reply.
async fn forward<L, R>(mut local: L, mut remote: R, url: &str) -> Result<()>
where
    L: Transport<RoleServer>,
    R: Transport<RoleClient>,
{
    let url: Arc<str> = url.into();
    // Sends run concurrently: a POST can stay open for the whole tool call.
    let mut sends = JoinSet::new();
    loop {
        tokio::select! {
            message = local.receive() => {
                let Some(message) = message else {
                    tracing::info!("the MCP client closed the connection");
                    break;
                };
                let request_id = match &message {
                    JsonRpcMessage::Request(request) => Some(request.id.clone()),
                    _ => None,
                };
                let mut send = Box::pin(remote.send(message));
                // The first poll joins rmcp's FIFO send queue. Polling here, in
                // stdin order, keeps `notifications/initialized` ahead of the
                // requests that follow it, whichever task finishes the send.
                let first = poll_fn(|cx| Poll::Ready(send.as_mut().poll(cx))).await;
                let url = Arc::clone(&url);
                sends.spawn(async move {
                    let result = match first {
                        Poll::Ready(result) => result,
                        Poll::Pending => send.await,
                    };
                    let error = result.err()?;
                    let message = unreachable_message(&url, anyhow::Error::new(error));
                    tracing::error!("{message}");
                    request_id.map(|id| {
                        ServerJsonRpcMessage::error(ErrorData::internal_error(message, None), Some(id))
                    })
                });
            }
            message = remote.receive() => {
                let Some(message) = message else {
                    tracing::error!(%url, "hosted Sift MCP closed the connection");
                    // Report the failed sends that closed it before exiting.
                    while let Some(result) = sends.join_next().await {
                        write_failure(&mut local, result).await?;
                    }
                    break;
                };
                local.send(message).await.context("failed to write to the MCP client")?;
            }
            Some(result) = sends.join_next() => {
                write_failure(&mut local, result).await?;
            }
        }
    }

    sends.abort_all();
    if let Err(error) = remote.close().await {
        tracing::warn!(error = %error, "failed to close the hosted Sift MCP session");
    }
    local
        .close()
        .await
        .context("failed to close the MCP client connection")
}

async fn write_failure<L: Transport<RoleServer>>(
    local: &mut L,
    result: Result<Option<ServerJsonRpcMessage>, tokio::task::JoinError>,
) -> Result<()> {
    match result {
        Ok(Some(failure)) => local
            .send(failure)
            .await
            .context("failed to write to the MCP client"),
        Ok(None) => Ok(()),
        Err(error) if error.is_cancelled() => Ok(()),
        Err(error) => Err(anyhow!("a hosted Sift MCP send task failed: {error}")),
    }
}

fn unreachable_message(url: &str, error: anyhow::Error) -> String {
    format!(
        "Could not reach hosted Sift MCP at {url}: {error:#}. Check the profile's `rest_uri` \
         and API key with `sift-cli ping`, and confirm that hosted MCP is enabled for your \
         organization."
    )
}
