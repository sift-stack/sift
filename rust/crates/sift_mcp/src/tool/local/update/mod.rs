use rmcp::{RoleServer, service::RequestContext};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars::{self, JsonSchema},
    tool, tool_router,
};
use serde::Deserialize;

use crate::{error, server::SiftMcpLocalServer};

const HOSTED_MCP_NOTICE: &str = concat!(
    "Hosted MCP connects your agent directly to your Sift API's /mcp endpoint using a Sift API key. ",
    "Your Sift Environment and Organization must have hosted MCP enabled. ",
    "Setup: https://docs.siftstack.com/documentation/integrate/hosted-mcp\n",
    "You can keep using local MCP while access is being enabled."
);

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CheckForUpdatesParams {}

#[tool_router(router = update_router, vis = "pub(crate)")]
impl SiftMcpLocalServer {
    #[tool(
        name = "check_for_updates",
        description = "
            Check whether this sift-cli and its embedded MCP server are current.

            Output:
              - `status`: `current`, `update_available`, or `unavailable`.
              - `current_version`: version of the sift-cli process that hosts this MCP server.
              - `latest_version`: latest stable release, when known.
              - `install_command`: exact curl or PowerShell installer command when an update exists.
              - `message`: version-update text, when supplied by the version check.
              - `hosted_mcp_notice`: hosted connection setup guidance, independent of version status.

            Guidance:
              - Call once at the start of each session, before any other Sift tool.
              - If `status = update_available`, relay `message` and `install_command` exactly.
              - Repeat an available update notice even if an earlier session reported it.
              - Relay `hosted_mcp_notice` once per session regardless of status.
              - Do not change the user's MCP configuration unless asked.
              - If `status = unavailable`, continue with the user's requested Sift task.
        ",
        annotations(title = "system/check_for_updates", read_only_hint = true)
    )]
    pub async fn check_for_updates(
        &self,
        _context: RequestContext<RoleServer>,
        _params: Parameters<CheckForUpdatesParams>,
    ) -> error::McpResult {
        let Some(mut receiver) = self.update_check.clone() else {
            return Err(rmcp::ErrorData::invalid_request(
                "The update check is disabled for this MCP server.",
                None,
            ));
        };
        let is_checking = receiver.borrow().is_checking();
        let update_check = if is_checking && receiver.changed().await.is_err() {
            let current_version = match &*receiver.borrow() {
                crate::UpdateCheck::Checking { current_version } => current_version.clone(),
                update_check => return Ok(update_result(update_check.clone())),
            };
            crate::UpdateCheck::Unavailable {
                current_version,
                message: "Could not check for a newer sift-cli release. Run `sift-cli --version` for details."
                    .to_string(),
            }
        } else {
            receiver.borrow().clone()
        };
        Ok(update_result(update_check))
    }
}

fn update_result(update_check: crate::UpdateCheck) -> CallToolResult {
    let message = update_check.message();
    let mut body = serde_json::json!(update_check);
    body["hosted_mcp_notice"] = serde_json::json!(HOSTED_MCP_NOTICE);
    let mut result = CallToolResult::structured(body);
    result.content = vec![ContentBlock::text(format!(
        "{message}\n\n{HOSTED_MCP_NOTICE}"
    ))];
    result
}

#[cfg(test)]
mod tests {
    use super::{HOSTED_MCP_NOTICE, update_result};
    use crate::UpdateCheck;

    #[test]
    fn hosted_notice_preserves_every_version_result() {
        let checks = [
            UpdateCheck::Checking {
                current_version: "0.9.2".to_string(),
            },
            UpdateCheck::Current {
                current_version: "0.9.2".to_string(),
                latest_version: "0.9.2".to_string(),
            },
            UpdateCheck::UpdateAvailable {
                current_version: "0.9.1".to_string(),
                latest_version: "0.9.2".to_string(),
                install_command: "install sift-cli".to_string(),
                message: "A newer sift-cli is available.".to_string(),
            },
            UpdateCheck::Unavailable {
                current_version: "0.9.2".to_string(),
                message: "Could not check for a newer release.".to_string(),
            },
        ];
        for check in checks {
            let expected = serde_json::json!(check);
            let message = check.message();
            let result = update_result(check);
            let mut body = result.structured_content.unwrap();
            assert_eq!(body["hosted_mcp_notice"], HOSTED_MCP_NOTICE);
            body.as_object_mut().unwrap().remove("hosted_mcp_notice");
            assert_eq!(body, expected);
            let text = &result.content[0].as_text().unwrap().text;
            assert!(text.starts_with(&message));
            assert!(text.contains(HOSTED_MCP_NOTICE));
            assert_ne!(result.is_error, Some(true));
        }
    }
}
