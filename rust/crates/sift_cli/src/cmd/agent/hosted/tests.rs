use std::{fs, path::Path};

use tempdir::TempDir;

use super::{
    Action, Change, HostedEntry, Inventory, auth_headers, endpoint, shell_word, shell_words, store,
    valid_profile_name,
};
use crate::cmd::{
    Context,
    agent::{Environment, Harness, Profile},
};

const SIFT_CLI: &str = "/usr/local/bin/sift-cli";
const REST_URI: &str = "https://api.test.local";

fn entry(profile: Option<&str>, allow_write: bool) -> HostedEntry {
    HostedEntry {
        profile: Profile::from_option(profile.map(str::to_string)),
        allow_write,
    }
}

fn test_environment(directory: &TempDir) -> Environment {
    Environment::for_test(
        directory.path().to_path_buf(),
        Path::new(SIFT_CLI).to_path_buf(),
        vec![Harness::Claude, Harness::Codex],
    )
}

fn write_codex(directory: &TempDir, contents: &str) -> std::path::PathBuf {
    let config = directory.path().join(".codex/config.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, contents).unwrap();
    config
}

fn codex_write(dev: &HostedEntry) -> Change {
    Change {
        harness: Harness::Codex,
        name: dev.server_name(),
        action: Action::Write {
            url: dev.url(REST_URI).unwrap(),
            entry: dev.clone(),
        },
        replaces_local: false,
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
        endpoint(REST_URI, true).unwrap(),
        "https://api.test.local/mcp"
    );
    assert_eq!(
        endpoint("https://api.test.local/sift/", false).unwrap(),
        "https://api.test.local/sift/mcp?read-only=true"
    );
}

#[test]
fn endpoint_rejects_unsafe_rest_uris_without_repeating_them() {
    for rest_uri in [
        "https://api.test.local/mcp#fragment",
        "https://api.test.local?mode=x",
        "api.test.local",
        "file:///etc/passwd",
        "https://user:secret-password@api.test.local",
    ] {
        let error = endpoint(rest_uri, false).unwrap_err().to_string();
        assert!(!error.contains("secret-password"), "{error}");
        assert!(!error.contains(rest_uri), "{error}");
    }
}

#[test]
fn helper_commands_round_trip() {
    for sift_cli in [SIFT_CLI, "/Users/Jane Doe/bin/sift-cli"] {
        for entry in [
            entry(None, false),
            entry(Some("dev"), true),
            entry(Some("gov_prod"), false),
        ] {
            let url = entry.url(REST_URI).unwrap();
            let command = entry.helper_command(Path::new(sift_cli), &url).unwrap();
            assert_eq!(
                HostedEntry::parse(&entry.server_name(), &url, &command),
                Some(entry),
                "{command}"
            );
        }
    }
    let dev = entry(Some("dev"), false);
    assert_eq!(
        dev.helper_command(Path::new(SIFT_CLI), &dev.url(REST_URI).unwrap())
            .unwrap(),
        "/usr/local/bin/sift-cli --profile dev agent auth-headers --endpoint \
         https://api.test.local/mcp"
    );
    assert_eq!(
        dev.helper_command(
            Path::new("/Users/Jane Doe/sift-cli"),
            &dev.url(REST_URI).unwrap()
        )
        .unwrap(),
        "\"/Users/Jane Doe/sift-cli\" --profile dev agent auth-headers --endpoint \
         https://api.test.local/mcp"
    );
}

#[test]
fn entries_not_written_by_sift_cli_are_not_parsed() {
    let url = "https://api.test.local/mcp";
    let ok = "sift-cli agent auth-headers --endpoint https://api.test.local/mcp";
    assert!(HostedEntry::parse("sift", url, ok).is_some());
    // An entry renamed by hand.
    assert_eq!(HostedEntry::parse("sift-other", url, ok), None);
    for command in [
        "/bin/other agent auth-headers --endpoint https://api.test.local/mcp",
        "sift-cli agent auth-headers",
        "sift-cli agent auth-headers --endpoint https://other.test/mcp",
        "sift-cli agent auth-headers --endpoint https://api.test.local/mcp --extra",
        "sift-cli agent auth-headers --endpoint https://api.test.local/mcp; rm -rf /",
        "sift-cli $(whoami) agent auth-headers --endpoint https://api.test.local/mcp",
        "'sift-cli' agent auth-headers --endpoint https://api.test.local/mcp",
        "\"sift-cli$HOME\" agent auth-headers --endpoint https://api.test.local/mcp",
        "echo '{\"Authorization\": \"Bearer x\"}'",
    ] {
        assert_eq!(HostedEntry::parse("sift", url, command), None, "{command}");
    }
    for url in [
        "https://api.test.local/other",
        "https://api.test.local/mcp?read-only=false",
        "https://api.test.local/mcp#x",
    ] {
        assert_eq!(HostedEntry::parse("sift", url, ok), None, "{url}");
    }
}

#[test]
fn shell_words_reject_characters_a_shell_would_expand() {
    assert_eq!(
        shell_word("/usr/bin/sift-cli").unwrap(),
        "/usr/bin/sift-cli"
    );
    assert_eq!(
        shell_word("C:/Users/Jane Doe/sift-cli.exe").unwrap(),
        "\"C:/Users/Jane Doe/sift-cli.exe\""
    );
    for value in ["/a/$HOME/sift-cli", "/a\"b", "C:\\a", "/a/%PATH%", "/a/b!"] {
        assert!(shell_word(value).is_err(), "{value}");
    }
    assert_eq!(
        shell_words("\"/Users/Jane Doe/sift-cli\" agent").unwrap(),
        ["/Users/Jane Doe/sift-cli", "agent"]
    );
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
fn auth_headers_refuse_a_profile_that_points_elsewhere() {
    let ctx = Context {
        grpc_uri: "https://grpc.test.local".to_string(),
        api_key: "secret-key".to_string(),
        disable_tls: false,
        rest_uri: "https://api.prod.test".to_string(),
        app_uri: None,
    };
    let error = auth_headers(&ctx, "https://api.dev.test/mcp").unwrap_err();
    assert!(!error.to_string().contains("secret-key"), "{error}");
    auth_headers(&ctx, "https://api.prod.test/mcp").unwrap();
}

#[test]
fn sift_toml_parse_errors_do_not_quote_the_file() {
    let directory = TempDir::new("sift-cli-toml-error").unwrap();
    let path = directory.path().join("sift.toml");
    fs::write(
        &path,
        "rest_uri = \"https://api.test\"\napi_key = \"secret-key\n",
    )
    .unwrap();
    let error = crate::cmd::config::load_config(&path).unwrap_err();
    let error = format!("{error:#}");
    assert!(!error.contains("secret-key"), "{error}");
    assert!(error.contains("line 2"), "{error}");
}

#[test]
fn codex_entries_are_written_and_removed_without_touching_other_settings() {
    let directory = TempDir::new("sift-cli-hosted-codex").unwrap();
    let environment = test_environment(&directory);
    let config = write_codex(
        &directory,
        "# my settings\nmodel = \"x\"\n\n[mcp_servers.other]\ncommand = \"other\"\n",
    );

    let dev = entry(Some("dev"), false);
    codex_write(&dev).apply(&environment).unwrap();

    let contents = fs::read_to_string(&config).unwrap();
    assert!(
        contents.starts_with("# my settings\nmodel = \"x\"\n"),
        "{contents}"
    );
    assert!(contents.contains("[mcp_servers.other]"), "{contents}");
    let found = store::list(Harness::Codex, &environment).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "sift-dev");
    assert_eq!(found[0].entry, Some(dev));

    Change::remove(Harness::Codex, "sift-dev".to_string())
        .apply(&environment)
        .unwrap();
    let contents = fs::read_to_string(&config).unwrap();
    assert!(!contents.contains("sift-dev"), "{contents}");
    assert!(contents.contains("[mcp_servers.other]"), "{contents}");
}

#[test]
fn entries_sift_cli_did_not_write_are_never_replaced() {
    let directory = TempDir::new("sift-cli-hosted-foreign").unwrap();
    let environment = test_environment(&directory);
    let original = "[mcp_servers.sift-dev]\ncommand = \"my-server\"\n\n\
                    [mcp_servers.sift-prod]\nurl = \"https://api.test.local/mcp\"\n\
                    bearer_token_env_var = \"SIFT_PROD_API_KEY\"\n\n\
                    [mcp_servers.sift]\ncommand = \"sift-cli\"\nargs = [\"mcp\"]\n";
    let config = write_codex(&directory, original);

    let found = store::list(Harness::Codex, &environment).unwrap();
    assert_eq!(found.len(), 2, "the stdio `sift` entry is the local server");
    assert!(found.iter().all(|found| found.entry.is_none()));
    let inventory = Inventory::load(&environment);
    assert!(
        inventory
            .foreign_entry(Harness::Codex, "sift-dev")
            .is_some()
    );

    let error = codex_write(&entry(Some("dev"), false))
        .apply(&environment)
        .unwrap_err();
    assert!(error.to_string().contains("did not write"), "{error}");
    let error = Change::remove(Harness::Codex, "sift-prod".to_string())
        .apply(&environment)
        .unwrap_err();
    assert!(error.to_string().contains("did not write"), "{error}");
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
}

#[test]
fn rollback_leaves_an_entry_that_changed_after_the_write() {
    let directory = TempDir::new("sift-cli-hosted-undo").unwrap();
    let environment = test_environment(&directory);
    let config = write_codex(&directory, "");

    let dev = entry(Some("dev"), false);
    let applied = codex_write(&dev).apply(&environment).unwrap();
    let edited = fs::read_to_string(&config)
        .unwrap()
        .replace("read-only=true\"", "read-only=true\"\ntool_timeout_sec = 5");
    assert!(edited.contains("tool_timeout_sec"), "{edited}");
    fs::write(&config, &edited).unwrap();

    assert!(store::undo(&applied, &environment).is_err());
    assert_eq!(fs::read_to_string(&config).unwrap(), edited);

    // An entry that did not change is rolled back.
    fs::write(&config, "").unwrap();
    let applied = codex_write(&dev).apply(&environment).unwrap();
    store::undo(&applied, &environment).unwrap();
    assert!(
        store::list(Harness::Codex, &environment)
            .unwrap()
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_codex_config_is_not_replaced() {
    let directory = TempDir::new("sift-cli-hosted-symlink").unwrap();
    let environment = test_environment(&directory);
    let target = directory.path().join("dotfiles-config.toml");
    fs::write(&target, "model = \"x\"\n").unwrap();
    fs::create_dir_all(directory.path().join(".codex")).unwrap();
    std::os::unix::fs::symlink(&target, directory.path().join(".codex/config.toml")).unwrap();

    let error = codex_write(&entry(Some("dev"), false))
        .apply(&environment)
        .unwrap_err();
    assert!(error.to_string().contains("symbolic link"), "{error}");
    assert!(
        fs::symlink_metadata(directory.path().join(".codex/config.toml"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn claude_entries_are_read_from_the_user_config() {
    let directory = TempDir::new("sift-cli-hosted-claude").unwrap();
    let environment = test_environment(&directory);
    let managed = entry(Some("dev"), true);
    let url = managed.url(REST_URI).unwrap();
    fs::write(
        directory.path().join(".claude.json"),
        serde_json::json!({
            "mcpServers": {
                "sift": { "type": "stdio", "command": "sift-cli", "args": ["mcp"] },
                "sift-dev": {
                    "type": "http",
                    "url": url,
                    "headersHelper": managed.helper_command(Path::new(SIFT_CLI), &url).unwrap(),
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

    let inventory = Inventory::load(&environment);
    assert_eq!(inventory.hosted_harnesses(), [Harness::Claude]);
    assert_eq!(
        inventory.local_harnesses(&environment),
        [Harness::Claude, Harness::Codex],
        "the stdio `sift` entry is still managed as the local server"
    );
}

#[test]
fn an_unreadable_config_does_not_stop_other_clients() {
    let directory = TempDir::new("sift-cli-hosted-unreadable").unwrap();
    let environment = test_environment(&directory);
    fs::write(directory.path().join(".claude.json"), "{ half written").unwrap();
    write_codex(&directory, "");
    codex_write(&entry(Some("dev"), false))
        .apply(&environment)
        .unwrap();

    let inventory = Inventory::load(&environment);
    assert!(inventory.is_unreadable(Harness::Claude));
    assert!(!inventory.is_unreadable(Harness::Codex));
    assert_eq!(inventory.hosted_harnesses(), [Harness::Codex]);
}
