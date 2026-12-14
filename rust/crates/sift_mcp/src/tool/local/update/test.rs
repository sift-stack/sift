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
