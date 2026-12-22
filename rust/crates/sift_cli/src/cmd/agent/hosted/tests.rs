use std::path::Path;

use super::{
    Action, Change, HostedEntry, Inventory, endpoint, shell_quote, shell_words, store,
    valid_profile_name,
};
use crate::cmd::agent::{Harness, Profile};

fn entry(profile: Option<&str>, allow_write: bool) -> HostedEntry {
    HostedEntry {
        profile: Profile::from_option(profile.map(str::to_string)),
        allow_write,
    }
}

#[test]
fn server_names_follow_the_profile() {
    assert_eq!(entry(None, false).server_name(), "sift");
    assert_eq!(entry(Some("dev"), false).server_name(), "sift-dev");
}

#[test]
fn endpoint_is_read_only_unless_writes_are_allowed() {
    assert_eq!(
        endpoint("https://api.test.local/", false).unwrap(),
        "https://api.test.local/mcp?read-only=true"
    );
    assert_eq!(
        endpoint("https://api.test.local", true).unwrap(),
        "https://api.test.local/mcp"
    );
    assert_eq!(
        endpoint("https://api.test.local/sift/", false).unwrap(),
        "https://api.test.local/sift/mcp?read-only=true"
    );
}

#[test]
fn endpoint_rejects_a_rest_uri_that_would_hide_the_read_only_query() {
    for rest_uri in [
        "https://api.test.local/mcp#fragment",
        "https://api.test.local?mode=x",
        "api.test.local",
    ] {
        assert!(endpoint(rest_uri, false).is_err(), "{rest_uri}");
    }
}

#[test]
fn helper_commands_round_trip() {
    let sift_cli = Path::new("/Users/a b/bin/sift-cli");
    for entry in [
        entry(None, false),
        entry(Some("dev"), true),
        entry(Some("gov_prod"), false),
    ] {
        let url = entry.url("https://api.test.local").unwrap();
        let command = entry.helper_command(sift_cli);
        assert_eq!(HostedEntry::parse(&url, &command), Some(entry), "{command}");
    }
    assert_eq!(
        entry(Some("dev"), false).helper_command(Path::new("/usr/local/bin/sift-cli")),
        "/usr/local/bin/sift-cli --profile dev agent auth-headers"
    );
}

#[test]
fn entries_not_written_by_sift_cli_are_not_parsed() {
    let url = "https://api.test.local/mcp";
    for command in [
        "/bin/other agent auth-headers",
        "sift-cli agent auth-headers --extra",
        "sift-cli --profile dev agent",
        "sift-cli agent auth-headers; rm -rf /",
        "sift-cli $(whoami) agent auth-headers",
        "echo '{\"Authorization\": \"Bearer x\"}'",
    ] {
        assert_eq!(HostedEntry::parse(url, command), None, "{command}");
    }
    let command = "sift-cli agent auth-headers";
    for url in [
        "https://api.test.local/other",
        "https://api.test.local/mcp?read-only=false",
        "https://api.test.local/mcp#x",
    ] {
        assert_eq!(HostedEntry::parse(url, command), None, "{url}");
    }
}

#[test]
fn hosted_profile_names_are_restricted() {
    for name in ["dev", "gov_prod", "staging-2"] {
        assert!(valid_profile_name(name), "{name}");
    }
    for name in ["", "-dev", "dev.prod", "dev prod", "dev;rm"] {
        assert!(!valid_profile_name(name), "{name}");
    }
}

#[test]
fn shell_quoting_round_trips() {
    for value in [
        "/usr/bin/sift-cli",
        "/Users/a b/sift-cli",
        "/it's/sift-cli",
        "",
    ] {
        assert_eq!(
            shell_words(&shell_quote(value)).unwrap(),
            if value.is_empty() {
                vec![String::new()]
            } else {
                vec![value.to_string()]
            },
            "{value}"
        );
    }
}

fn test_environment(directory: &tempdir::TempDir) -> crate::cmd::agent::Environment {
    crate::cmd::agent::Environment::for_test(
        directory.path().to_path_buf(),
        Path::new("/usr/local/bin/sift-cli").to_path_buf(),
        vec![Harness::Claude, Harness::Codex],
    )
}

#[test]
fn codex_entries_are_written_and_removed_without_touching_other_settings() {
    let directory = tempdir::TempDir::new("sift-cli-hosted-codex").unwrap();
    let environment = test_environment(&directory);
    let config = directory.path().join(".codex/config.toml");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(
        &config,
        "# my settings\nmodel = \"x\"\n\n[mcp_servers.other]\ncommand = \"other\"\n",
    )
    .unwrap();

    let dev = entry(Some("dev"), false);
    let change = Change {
        harness: Harness::Codex,
        name: dev.server_name(),
        action: Action::Write {
            url: dev.url("https://api.test.local").unwrap(),
            entry: dev,
        },
        replaces_local: false,
    };
    change.apply(&environment, false).unwrap();

    let contents = std::fs::read_to_string(&config).unwrap();
    assert!(
        contents.starts_with("# my settings\nmodel = \"x\"\n"),
        "{contents}"
    );
    assert!(contents.contains("[mcp_servers.other]"), "{contents}");
    assert!(contents.contains("[mcp_servers.sift-dev]"), "{contents}");
    let found = store::list(Harness::Codex, &environment).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "sift-dev");
    assert_eq!(found[0].url, "https://api.test.local/mcp?read-only=true");
    assert_eq!(found[0].entry, Some(entry(Some("dev"), false)));

    Change::remove(Harness::Codex, "sift-dev".to_string())
        .apply(&environment, true)
        .unwrap();
    let contents = std::fs::read_to_string(&config).unwrap();
    assert!(!contents.contains("sift-dev"), "{contents}");
    assert!(contents.contains("[mcp_servers.other]"), "{contents}");
}

#[test]
fn codex_entries_with_static_credentials_are_not_managed() {
    let directory = tempdir::TempDir::new("sift-cli-hosted-codex-static").unwrap();
    let environment = test_environment(&directory);
    let config = directory.path().join(".codex/config.toml");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(
        &config,
        "[mcp_servers.sift-dev]\nurl = \"https://api.test.local/mcp\"\n\
         bearer_token_env_var = \"SIFT_DEV_API_KEY\"\n\
         http_headers_helper = \"sift-cli --profile dev agent auth-headers\"\n\
         [mcp_servers.sift]\ncommand = \"sift-cli\"\nargs = [\"mcp\"]\n",
    )
    .unwrap();

    let found = store::list(Harness::Codex, &environment).unwrap();
    assert_eq!(found.len(), 1, "the stdio `sift` entry is the local server");
    assert_eq!(found[0].entry, None);
}

#[test]
fn claude_entries_are_read_from_the_user_config() {
    let directory = tempdir::TempDir::new("sift-cli-hosted-claude").unwrap();
    let environment = test_environment(&directory);
    let sift_cli = Path::new("/usr/local/bin/sift-cli");
    let managed = entry(Some("dev"), true);
    std::fs::write(
        directory.path().join(".claude.json"),
        serde_json::json!({
            "mcpServers": {
                "sift": { "type": "stdio", "command": "sift-cli", "args": ["mcp"] },
                "sift-dev": {
                    "type": "http",
                    "url": managed.url("https://api.test.local").unwrap(),
                    "headersHelper": managed.helper_command(sift_cli),
                },
                "sift-prod": {
                    "type": "http",
                    "url": "https://api.test.local/mcp",
                    "headers": { "Authorization": "Bearer ${SIFT_PROD_API_KEY}" },
                },
                "other": { "type": "http", "url": "https://example.test/mcp" },
            }
        })
        .to_string(),
    )
    .unwrap();

    let mut found = store::list(Harness::Claude, &environment).unwrap();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(
        found
            .iter()
            .map(|found| (found.name.as_str(), found.entry.clone()))
            .collect::<Vec<_>>(),
        [("sift-dev", Some(managed)), ("sift-prod", None)]
    );

    let inventory = Inventory::load(&environment).unwrap();
    assert_eq!(inventory.harnesses(), [Harness::Claude]);
    assert!(inventory.get(Harness::Claude, "sift-prod").is_some());
    assert!(inventory.get(Harness::Claude, "sift").is_none());
}
