use std::{fs, path::PathBuf};

use clap::Parser;
use crossterm::style::Stylize;
use serde_json::Value;
use tempdir::TempDir;

use super::{
    AccessMode, Changes, Environment, Harness, Inference, Profile, Registration, config, hosted,
    skill,
};

fn environment(harnesses: Vec<Harness>) -> (TempDir, Environment) {
    let directory = TempDir::new("sift-cli-agent-tests").unwrap();
    let current_exe = directory.path().join("bin").join("sift-cli");
    (
        directory,
        Environment::for_test(PathBuf::new(), current_exe, harnesses),
    )
}

fn default_registration(access: AccessMode) -> Registration {
    Registration::new(access, Profile::Default)
}

fn local_changes(environment: &Environment, access: AccessMode) -> Changes {
    Changes {
        local: Some((default_registration(access), environment.harnesses.clone())),
        ..Changes::default()
    }
}

fn named_registration(access: AccessMode, profile: &str) -> Registration {
    Registration::new(access, Profile::Named(profile.to_string()))
}

#[test]
fn status_tags_use_expected_colors() {
    assert_eq!(super::ok_status(), "[ok]".green());
    assert_eq!(super::error_status(), "[error]".red());
    assert_eq!(super::warning_status(), "[warning]".yellow());
}

#[test]
fn native_config_directories_detect_clients_without_binaries() {
    let directory = TempDir::new("sift-cli-agent-detection").unwrap();
    fs::create_dir_all(directory.path().join(".claude")).unwrap();
    fs::create_dir_all(directory.path().join(".codex")).unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        Vec::new(),
    );

    assert_eq!(
        environment.detect_harnesses(),
        vec![Harness::Claude, Harness::Codex]
    );
}

#[test]
fn google_config_paths_detect_clients_without_binaries() {
    let directory = TempDir::new("sift-cli-agent-google-detection").unwrap();
    fs::create_dir_all(directory.path().join(".gemini/antigravity-cli")).unwrap();
    fs::write(directory.path().join(".gemini/settings.json"), "{}").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        Vec::new(),
    );

    assert_eq!(
        environment.detect_harnesses(),
        vec![Harness::Gemini, Harness::Antigravity]
    );
}

#[test]
fn google_client_lifecycle_manages_configs_and_skills() {
    let (directory, mut environment) = environment(vec![Harness::Gemini, Harness::Antigravity]);
    environment.home = directory.path().to_path_buf();
    let gemini_path = directory.path().join(".gemini/settings.json");
    let antigravity_path = directory.path().join(".gemini/config/mcp_config.json");
    fs::create_dir_all(antigravity_path.parent().unwrap()).unwrap();
    fs::write(&gemini_path, r#"{"theme":"dark"}"#).unwrap();
    fs::write(
        &antigravity_path,
        r#"{"mcpServers":{"other":{"command":"other-server"}}}"#,
    )
    .unwrap();

    let install = super::install_environment(
        &environment,
        "Installed",
        &local_changes(&environment, AccessMode::ReadOnly),
        None,
    )
    .unwrap();

    assert_eq!(
        format!("{install:?}"),
        format!("{:?}", std::process::ExitCode::SUCCESS)
    );
    for harness in [Harness::Gemini, Harness::Antigravity] {
        assert_eq!(
            config::inspect(harness, &environment).unwrap(),
            config::State::Current(default_registration(AccessMode::ReadOnly))
        );
    }
    let targets = skill::targets(&environment);
    assert_eq!(
        targets
            .iter()
            .map(|target| target.path.clone())
            .collect::<Vec<_>>(),
        vec![
            directory.path().join(".agents/skills/sift"),
            directory.path().join(".gemini/config/skills/sift")
        ]
    );
    for target in &targets {
        assert_eq!(skill::inspect(&target.path).unwrap(), skill::State::Current);
    }
    let gemini: Value = serde_json::from_slice(&fs::read(&gemini_path).unwrap()).unwrap();
    assert_eq!(gemini["theme"], "dark");
    let antigravity: Value = serde_json::from_slice(&fs::read(&antigravity_path).unwrap()).unwrap();
    assert_eq!(
        antigravity["mcpServers"]["other"]["command"],
        "other-server"
    );

    let uninstall =
        super::uninstall_environment(&environment, &hosted::Inventory::load(&environment)).unwrap();

    assert_eq!(
        format!("{uninstall:?}"),
        format!("{:?}", std::process::ExitCode::SUCCESS)
    );
    for harness in [Harness::Gemini, Harness::Antigravity] {
        assert_eq!(
            config::inspect(harness, &environment).unwrap(),
            config::State::Missing
        );
    }
    for target in targets {
        assert_eq!(skill::inspect(&target.path).unwrap(), skill::State::Missing);
    }
    let gemini: Value = serde_json::from_slice(&fs::read(gemini_path).unwrap()).unwrap();
    assert_eq!(gemini["theme"], "dark");
    let antigravity: Value = serde_json::from_slice(&fs::read(antigravity_path).unwrap()).unwrap();
    assert_eq!(
        antigravity["mcpServers"]["other"]["command"],
        "other-server"
    );
}

#[test]
fn antigravity_empty_mcp_config_file_is_missing_and_installs_cleanly() {
    let (directory, mut environment) = environment(vec![Harness::Antigravity]);
    environment.home = directory.path().to_path_buf();
    let antigravity_path = directory.path().join(".gemini/config/mcp_config.json");
    fs::create_dir_all(antigravity_path.parent().unwrap()).unwrap();
    fs::write(&antigravity_path, "").unwrap();

    assert_eq!(
        config::inspect(Harness::Antigravity, &environment).unwrap(),
        config::State::Missing
    );

    let install = super::install_environment(
        &environment,
        "Installed",
        &local_changes(&environment, AccessMode::ReadOnly),
        None,
    )
    .unwrap();
    assert_eq!(
        format!("{install:?}"),
        format!("{:?}", std::process::ExitCode::SUCCESS)
    );
    assert_eq!(
        config::inspect(Harness::Antigravity, &environment).unwrap(),
        config::State::Current(default_registration(AccessMode::ReadOnly))
    );
}

#[test]
fn antigravity_disabled_false_is_managed_current() {
    let (directory, mut environment) = environment(vec![Harness::Antigravity]);
    environment.home = directory.path().to_path_buf();
    let antigravity_path = directory.path().join(".gemini/config/mcp_config.json");
    fs::create_dir_all(antigravity_path.parent().unwrap()).unwrap();
    fs::write(
        &antigravity_path,
        format!(
            r#"{{"mcpServers":{{"sift":{{"command":"{}","args":["mcp"],"disabled":false}}}}}}"#,
            environment.current_exe.display()
        ),
    )
    .unwrap();

    assert_eq!(
        config::inspect(Harness::Antigravity, &environment).unwrap(),
        config::State::Current(default_registration(AccessMode::ReadOnly))
    );

    fs::write(
        &antigravity_path,
        format!(
            r#"{{"mcpServers":{{"sift":{{"command":"{}","args":["mcp"],"disabled":true}}}}}}"#,
            environment.current_exe.display()
        ),
    )
    .unwrap();

    assert!(matches!(
        config::inspect(Harness::Antigravity, &environment).unwrap(),
        config::State::Conflict(_)
    ));
}

#[test]
fn install_without_client_binaries_installs_the_skill_and_skips_registration() {
    let directory = TempDir::new("sift-cli-agent-headless-install").unwrap();
    fs::create_dir_all(directory.path().join(".claude")).unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Claude],
    );

    let exit = super::install_environment(
        &environment,
        "Installed",
        &local_changes(&environment, AccessMode::ReadOnly),
        None,
    )
    .unwrap();

    // ExitCode has no PartialEq; its Debug form distinguishes SUCCESS/FAILURE.
    assert_eq!(
        format!("{exit:?}"),
        format!("{:?}", std::process::ExitCode::SUCCESS)
    );
    let skill_path = directory.path().join(".claude/skills/sift/SKILL.md");
    assert_eq!(fs::read_to_string(skill_path).unwrap(), skill::CONTENT);
    assert!(!directory.path().join(".claude.json").exists());
}

#[test]
fn install_with_path_and_no_clients_installs_only_there() {
    let directory = TempDir::new("sift-cli-agent-path-only").unwrap();
    let skill_dir = directory.path().join("resources/skills/sift");
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        Vec::new(),
    );

    let exit = super::install_environment(
        &environment,
        "Installed",
        &local_changes(&environment, AccessMode::ReadOnly),
        Some(&skill_dir),
    )
    .unwrap();

    assert_eq!(
        format!("{exit:?}"),
        format!("{:?}", std::process::ExitCode::SUCCESS)
    );
    assert_eq!(
        fs::read_to_string(skill_dir.join("SKILL.md")).unwrap(),
        skill::CONTENT
    );
    assert_eq!(skill::inspect(&skill_dir).unwrap(), skill::State::Current);
}

#[test]
fn install_with_path_accepts_an_existing_empty_directory() {
    let directory = TempDir::new("sift-cli-agent-empty-path").unwrap();
    let skill_dir = directory.path().join("resources/skills/sift");
    fs::create_dir_all(&skill_dir).unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        Vec::new(),
    );

    assert_eq!(skill::inspect(&skill_dir).unwrap(), skill::State::Missing);
    let exit = super::install_environment(
        &environment,
        "Installed",
        &local_changes(&environment, AccessMode::ReadOnly),
        Some(&skill_dir),
    )
    .unwrap();

    assert_eq!(
        format!("{exit:?}"),
        format!("{:?}", std::process::ExitCode::SUCCESS)
    );
    assert_eq!(skill::inspect(&skill_dir).unwrap(), skill::State::Current);
}

#[test]
fn install_with_path_adds_to_detected_clients() {
    let directory = TempDir::new("sift-cli-agent-path-extra").unwrap();
    let skill_dir = directory.path().join("bundle/skills/sift");
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor],
    );

    super::install_environment(
        &environment,
        "Installed",
        &local_changes(&environment, AccessMode::ReadOnly),
        Some(&skill_dir),
    )
    .unwrap();

    assert_eq!(skill::inspect(&skill_dir).unwrap(), skill::State::Current);
    assert_eq!(
        skill::inspect(&directory.path().join(".agents/skills/sift")).unwrap(),
        skill::State::Current
    );
    assert_eq!(
        config::inspect(Harness::Cursor, &environment).unwrap(),
        config::State::Current(default_registration(AccessMode::ReadOnly))
    );
}

#[test]
fn one_shared_skill_covers_agent_skills_clients() {
    let (directory, mut environment) = environment(vec![
        Harness::Codex,
        Harness::Cursor,
        Harness::Gemini,
        Harness::OpenCode,
    ]);
    environment.home = directory.path().to_path_buf();

    let targets = skill::targets(&environment);

    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].harnesses.len(), 4);
    assert_eq!(
        targets[0].path,
        directory.path().join(".agents/skills/sift")
    );
}

/// The table in SKILL.md is the only index of the reference files. A link to a
/// file the bundle does not carry sends the agent after a path that will not
/// exist once installed, and an unlinked file never gets read at all.
#[test]
fn skill_reference_map_matches_the_bundle() {
    let linked = linked_references(skill::CONTENT);
    let bundled = skill::bundled_references();

    assert!(!bundled.is_empty(), "the bundle carries no reference files");

    for name in &bundled {
        assert!(
            linked.contains(name),
            "references/{name} is bundled but SKILL.md never links to it"
        );
    }
    for name in &linked {
        assert!(
            bundled.contains(name),
            "SKILL.md links to references/{name}, which the bundle does not carry"
        );
    }
}

fn linked_references(content: &str) -> Vec<String> {
    const PREFIX: &str = "references/";
    let mut names = Vec::new();
    for (index, _) in content.match_indices(PREFIX) {
        let rest = &content[index + PREFIX.len()..];
        let Some(end) = rest.find(".md") else {
            continue;
        };
        let name = format!("{}.md", &rest[..end]);
        if name.contains(['/', ')', ' ', '(']) || names.contains(&name) {
            continue;
        }
        names.push(name);
    }
    names
}

#[test]
fn skill_install_is_fresh_and_stateless() {
    let directory = TempDir::new("sift-cli-agent-skill").unwrap();
    let path = directory.path().join(".agents/skills/sift");

    assert_eq!(skill::inspect(&path).unwrap(), skill::State::Missing);
    skill::install(&path).unwrap();
    assert_eq!(skill::inspect(&path).unwrap(), skill::State::Current);

    fs::write(
        path.join("SKILL.md"),
        skill::CONTENT.replace("# Sift toolbox", "# Sift toolbox\n\nOld release."),
    )
    .unwrap();
    assert_eq!(
        skill::inspect(&path).unwrap(),
        skill::State::ManagedOutdated
    );
    skill::install(&path).unwrap();
    assert_eq!(skill::inspect(&path).unwrap(), skill::State::Current);
}

#[test]
fn skill_install_removes_every_stale_managed_file() {
    let directory = TempDir::new("sift-cli-agent-skill-mirror").unwrap();
    let path = directory.path().join(".agents/skills/sift");
    skill::install(&path).unwrap();
    fs::write(path.join("removed.md"), "stale top-level content").unwrap();
    fs::create_dir_all(path.join("old/nested")).unwrap();
    fs::write(path.join("old/nested/removed.md"), "stale nested content").unwrap();

    assert_eq!(
        skill::inspect(&path).unwrap(),
        skill::State::ManagedOutdated
    );
    skill::install(&path).unwrap();

    assert_eq!(skill::inspect(&path).unwrap(), skill::State::Current);
    assert!(!path.join("removed.md").exists());
    assert!(!path.join("old").exists());
    assert_eq!(
        fs::read_to_string(path.join("SKILL.md")).unwrap(),
        skill::CONTENT
    );
}

#[test]
fn successful_reinstall_leaves_no_backup_behind() {
    let directory = TempDir::new("sift-cli-agent-skill-backup").unwrap();
    let path = directory.path().join(".agents/skills/sift");

    skill::install(&path).unwrap();
    skill::install(&path).unwrap();

    let leftovers = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.contains("sift-cli-backup"))
        .collect::<Vec<_>>();

    assert!(leftovers.is_empty(), "backups left behind: {leftovers:?}");
}

#[test]
fn unmanaged_skill_is_never_removed() {
    let directory = TempDir::new("sift-cli-agent-skill-conflict").unwrap();
    let path = directory.path().join(".agents/skills/sift");
    fs::create_dir_all(&path).unwrap();
    fs::write(
        path.join("SKILL.md"),
        "---\nname: sift\n---\nCustom instructions.\n",
    )
    .unwrap();

    assert_eq!(skill::inspect(&path).unwrap(), skill::State::Conflict);
    assert!(!skill::uninstall(&path).unwrap());
    assert!(path.exists());
}

#[test]
fn cursor_config_merge_preserves_other_servers() {
    let directory = TempDir::new("sift-cli-agent-cursor").unwrap();
    let current_exe = directory.path().join("bin/sift-cli");
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        current_exe.clone(),
        vec![Harness::Cursor],
    );
    let path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"{"mcpServers":{"other":{"command":"other-server"}},"setting":true}"#,
    )
    .unwrap();

    config::install(
        Harness::Cursor,
        &environment,
        &default_registration(AccessMode::ReadOnly),
    )
    .unwrap();

    let value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["setting"], true);
    assert_eq!(value["mcpServers"]["other"]["command"], "other-server");
    assert_eq!(
        value["mcpServers"]["sift"]["command"],
        current_exe.to_string_lossy().as_ref()
    );
    assert_eq!(
        config::inspect(Harness::Cursor, &environment).unwrap(),
        config::State::Current(default_registration(AccessMode::ReadOnly))
    );
}

#[test]
fn opencode_config_uses_local_command_array() {
    let directory = TempDir::new("sift-cli-agent-opencode").unwrap();
    let current_exe = directory.path().join("bin/sift-cli");
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        current_exe.clone(),
        vec![Harness::OpenCode],
    );

    config::install(
        Harness::OpenCode,
        &environment,
        &default_registration(AccessMode::ReadOnly),
    )
    .unwrap();

    let path = directory.path().join(".config/opencode/opencode.json");
    let value: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(value["mcp"]["sift"]["type"], "local");
    assert_eq!(value["mcp"]["sift"]["enabled"], true);
    assert_eq!(
        value["mcp"]["sift"]["command"][0],
        current_exe.to_string_lossy().as_ref()
    );
    assert_eq!(value["mcp"]["sift"]["command"][1], "mcp");
}

#[test]
fn named_profile_is_installed_for_every_json_backed_client() {
    let directory = TempDir::new("sift-cli-agent-profile-install").unwrap();
    let current_exe = directory.path().join("bin/sift-cli");
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        current_exe,
        vec![Harness::Cursor, Harness::OpenCode],
    );
    let registration = named_registration(AccessMode::ReadOnly, "localdev");

    config::install(Harness::Cursor, &environment, &registration).unwrap();
    config::install(Harness::OpenCode, &environment, &registration).unwrap();

    let cursor: Value =
        serde_json::from_slice(&fs::read(directory.path().join(".cursor/mcp.json")).unwrap())
            .unwrap();
    assert_eq!(
        cursor["mcpServers"]["sift"]["args"],
        serde_json::json!(["mcp", "--profile", "localdev"])
    );

    let opencode: Value = serde_json::from_slice(
        &fs::read(directory.path().join(".config/opencode/opencode.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        opencode["mcp"]["sift"]["command"],
        serde_json::json!([
            directory
                .path()
                .join("bin/sift-cli")
                .to_string_lossy()
                .as_ref(),
            "mcp",
            "--profile",
            "localdev"
        ])
    );
    assert_eq!(
        config::inspect(Harness::Cursor, &environment).unwrap(),
        config::State::Current(registration.clone())
    );
    assert_eq!(
        config::inspect(Harness::OpenCode, &environment).unwrap(),
        config::State::Current(registration)
    );
}

#[test]
fn profile_global_flag_is_accepted_after_agent_install() {
    let args =
        crate::cli::Args::try_parse_from(["sift-cli", "agent", "install", "--profile", "localdev"])
            .unwrap();

    assert_eq!(args.profile.as_deref(), Some("localdev"));
}

#[test]
fn custom_same_name_server_is_a_conflict() {
    let directory = TempDir::new("sift-cli-agent-conflict").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor],
    );
    let path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        r#"{"mcpServers":{"sift":{"command":"my-wrapper","args":["mcp"]}}}"#,
    )
    .unwrap();

    assert!(matches!(
        config::inspect(Harness::Cursor, &environment).unwrap(),
        config::State::Conflict(_)
    ));
}

#[test]
fn malformed_config_container_is_caught_during_preflight() {
    let directory = TempDir::new("sift-cli-agent-malformed-config").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor],
    );
    let config_path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(config_path.parent().unwrap()).unwrap();
    fs::write(&config_path, r#"{"mcpServers":[]}"#).unwrap();

    super::install_environment(
        &environment,
        "Installed",
        &local_changes(&environment, AccessMode::ReadOnly),
        None,
    )
    .unwrap();

    assert!(!directory.path().join(".agents/skills/sift").exists());
    assert_eq!(
        fs::read_to_string(config_path).unwrap(),
        r#"{"mcpServers":[]}"#
    );
}

#[test]
fn invalid_json_is_not_skipped_during_install_preflight() {
    let directory = TempDir::new("sift-cli-agent-invalid-json").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor],
    );
    let config_path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(config_path.parent().unwrap()).unwrap();
    fs::write(&config_path, "not JSON").unwrap();

    let exit = super::install_environment(
        &environment,
        "Installed",
        &local_changes(&environment, AccessMode::ReadOnly),
        None,
    )
    .unwrap();

    assert_eq!(
        format!("{exit:?}"),
        format!("{:?}", std::process::ExitCode::FAILURE)
    );
    assert!(!directory.path().join(".agents/skills/sift").exists());
    assert_eq!(fs::read_to_string(config_path).unwrap(), "not JSON");
}

#[cfg(unix)]
#[test]
fn symlinked_skill_is_never_replaced() {
    use std::os::unix::fs::symlink;

    let directory = TempDir::new("sift-cli-agent-symlink").unwrap();
    let source = directory.path().join("source");
    let path = directory.path().join(".agents/skills/sift");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("SKILL.md"), skill::CONTENT).unwrap();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    symlink(&source, &path).unwrap();

    assert_eq!(skill::inspect(&path).unwrap(), skill::State::Conflict);
    assert!(!skill::uninstall(&path).unwrap());
    assert!(path.is_symlink());
}

#[test]
fn destructive_access_is_a_current_managed_registration() {
    let directory = TempDir::new("sift-cli-agent-destructive-access").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor],
    );
    let path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        r#"{"mcpServers":{"sift":{"command":"sift-cli","args":["mcp","--allow-destructive"]}}}"#,
    )
    .unwrap();

    assert_eq!(
        config::inspect(Harness::Cursor, &environment).unwrap(),
        config::State::Current(default_registration(AccessMode::Destructive))
    );
}

#[test]
fn destructive_install_updates_every_json_backed_client() {
    let directory = TempDir::new("sift-cli-agent-destructive-install").unwrap();
    let current_exe = directory.path().join("bin/sift-cli");
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        current_exe,
        vec![Harness::Cursor, Harness::OpenCode],
    );

    let registration = default_registration(AccessMode::Destructive);
    config::install(Harness::Cursor, &environment, &registration).unwrap();
    config::install(Harness::OpenCode, &environment, &registration).unwrap();

    assert_eq!(
        config::inspect(Harness::Cursor, &environment).unwrap(),
        config::State::Current(registration.clone())
    );
    assert_eq!(
        config::inspect(Harness::OpenCode, &environment).unwrap(),
        config::State::Current(registration)
    );
}

#[test]
fn update_inference_preserves_one_value_and_rejects_mixed_values() {
    assert_eq!(
        super::infer(&[], AccessMode::ReadOnly),
        Inference::Resolved(AccessMode::ReadOnly)
    );
    assert_eq!(
        super::infer(
            &[AccessMode::Destructive, AccessMode::Destructive],
            AccessMode::ReadOnly
        ),
        Inference::Resolved(AccessMode::Destructive)
    );
    assert_eq!(
        super::infer(
            &[AccessMode::ReadOnly, AccessMode::Destructive],
            AccessMode::ReadOnly
        ),
        Inference::Mixed
    );
    assert_eq!(
        super::infer(
            &[
                Profile::Named("localdev".to_string()),
                Profile::Named("localdev".to_string())
            ],
            Profile::Default,
        ),
        Inference::Resolved(Profile::Named("localdev".to_string()))
    );
    assert_eq!(super::infer(&[false, true], false), Inference::Mixed);
}

#[test]
fn update_check_flags_are_mutually_exclusive() {
    assert!(
        crate::cli::Args::try_parse_from([
            "sift-cli",
            "agent",
            "update",
            "--disable-update-check",
            "--enable-update-check",
        ])
        .is_err()
    );
}

#[test]
fn update_access_flags_are_mutually_exclusive() {
    assert!(
        crate::cli::Args::try_parse_from([
            "sift-cli",
            "agent",
            "update",
            "--allow-destructive",
            "--read-only",
        ])
        .is_err()
    );
    assert!(
        crate::cli::Args::try_parse_from([
            "sift-cli",
            "agent",
            "update",
            "--allow-create",
            "--read-only",
        ])
        .is_err()
    );
}

#[test]
fn update_named_and_default_profile_flags_are_mutually_exclusive() {
    assert!(
        crate::cli::Args::try_parse_from([
            "sift-cli",
            "agent",
            "update",
            "--profile",
            "localdev",
            "--default-profile",
        ])
        .is_err()
    );
}

#[test]
fn doctor_fix_flag_is_rejected() {
    assert!(crate::cli::Args::try_parse_from(["sift-cli", "agent", "doctor", "--fix"]).is_err());
}

#[test]
fn uninstall_removes_only_sift_json_entry() {
    let directory = TempDir::new("sift-cli-agent-uninstall").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor],
    );
    let path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"{"mcpServers":{"sift":{"command":"sift-cli","args":["mcp"]},"other":{"command":"other"}}}"#,
    )
    .unwrap();

    assert!(config::uninstall(Harness::Cursor, &environment).unwrap());

    let value: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert!(value["mcpServers"].get("sift").is_none());
    assert_eq!(value["mcpServers"]["other"]["command"], "other");
}

#[test]
fn profile_uninstall_removes_only_that_profiles_local_entry() {
    let directory = TempDir::new("sift-cli-agent-profile-uninstall").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor],
    );
    let path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"{"mcpServers":{"sift":{"command":"sift-cli","args":["mcp","--profile","vast"]}}}"#,
    )
    .unwrap();
    let inventory = hosted::Inventory::load(&environment);

    assert!(!super::uninstall_profile(
        &environment,
        &inventory,
        &Profile::Named("dev".to_string())
    ));
    let value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(value["mcpServers"].get("sift").is_some());

    assert!(!super::uninstall_profile(
        &environment,
        &inventory,
        &Profile::Named("vast".to_string())
    ));
    let value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(value["mcpServers"].get("sift").is_none());
}

#[test]
fn profile_uninstall_fails_on_an_unreadable_config() {
    let directory = TempDir::new("sift-cli-agent-profile-uninstall-unreadable").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor],
    );
    let path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{not json").unwrap();
    let inventory = hosted::Inventory::load(&environment);

    assert!(super::uninstall_profile(
        &environment,
        &inventory,
        &Profile::Named("vast".to_string())
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), "{not json");
}

#[test]
fn install_preflight_keeps_every_target_unchanged_on_conflict() {
    let directory = TempDir::new("sift-cli-agent-install-preflight").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor],
    );
    let config_path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(config_path.parent().unwrap()).unwrap();
    fs::write(
        config_path,
        r#"{"mcpServers":{"sift":{"command":"custom-sift","args":["mcp"]}}}"#,
    )
    .unwrap();

    super::install_environment(
        &environment,
        "Installed",
        &local_changes(&environment, AccessMode::ReadOnly),
        None,
    )
    .unwrap();

    assert!(!directory.path().join(".agents/skills/sift").exists());
}

#[cfg(unix)]
#[test]
fn failed_later_client_install_rolls_back_earlier_clients_and_skills() {
    use std::os::unix::fs::PermissionsExt;

    let directory = TempDir::new("sift-cli-agent-install-rollback").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor, Harness::OpenCode],
    );
    let cursor_path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(cursor_path.parent().unwrap()).unwrap();
    let original_cursor = br#"{"mcpServers":{"other":{"command":"other"}}}"#;
    fs::write(&cursor_path, original_cursor).unwrap();

    let opencode_dir = directory.path().join(".config/opencode");
    fs::create_dir_all(&opencode_dir).unwrap();
    fs::set_permissions(&opencode_dir, fs::Permissions::from_mode(0o555)).unwrap();

    let result = super::install_environment(
        &environment,
        "Installed",
        &local_changes(&environment, AccessMode::ReadOnly),
        None,
    );

    fs::set_permissions(&opencode_dir, fs::Permissions::from_mode(0o755)).unwrap();
    let error = result.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("all earlier agent integration changes were rolled back")
    );
    assert_eq!(fs::read(&cursor_path).unwrap(), original_cursor);
    assert!(!directory.path().join(".agents/skills/sift").exists());
}

#[test]
fn uninstall_preflight_keeps_every_target_unchanged_on_conflict() {
    let directory = TempDir::new("sift-cli-agent-uninstall-preflight").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Cursor],
    );
    let skill_path = directory.path().join(".agents/skills/sift");
    skill::install(&skill_path).unwrap();
    let config_path = directory.path().join(".cursor/mcp.json");
    fs::create_dir_all(config_path.parent().unwrap()).unwrap();
    fs::write(
        config_path,
        r#"{"mcpServers":{"sift":{"command":"custom-sift","args":["mcp"]}}}"#,
    )
    .unwrap();

    super::uninstall_environment(&environment, &hosted::Inventory::load(&environment)).unwrap();

    assert!(skill_path.exists());
}

#[test]
fn uninstall_without_client_binary_removes_the_skill() {
    let directory = TempDir::new("sift-cli-agent-headless-uninstall").unwrap();
    let environment = Environment::for_test(
        directory.path().to_path_buf(),
        directory.path().join("bin/sift-cli"),
        vec![Harness::Claude],
    );
    let skill_path = directory.path().join(".claude/skills/sift");
    skill::install(&skill_path).unwrap();

    let exit =
        super::uninstall_environment(&environment, &hosted::Inventory::load(&environment)).unwrap();

    assert_eq!(
        format!("{exit:?}"),
        format!("{:?}", std::process::ExitCode::SUCCESS)
    );
    assert!(!skill_path.exists());
}
