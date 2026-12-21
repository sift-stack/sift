mod config;
mod files;
mod skill;

#[cfg(test)]
mod tests;

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result, anyhow, bail};
use crossterm::style::{StyledContent, Stylize};
use semver::Version;

use crate::{
    cli::{AgentInstallArgs, AgentUpdateArgs},
    cmd::{config as profile_config, config::AppUriState, version},
    util::progress::Spinner,
};

fn ok_status() -> StyledContent<&'static str> {
    "[ok]".green()
}

fn error_status() -> StyledContent<&'static str> {
    "[error]".red()
}

fn warning_status() -> StyledContent<&'static str> {
    "[warning]".yellow()
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(super) enum AccessMode {
    ReadOnly,
    Create,
    Destructive,
}

impl AccessMode {
    fn label(self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::Create => "create tools enabled",
            Self::Destructive => "destructive tools enabled",
        }
    }

    /// Rejects `Create` on hosted MCP, which has no create-only level. Hosted
    /// write access is `Destructive`, written as `--allow-write`.
    fn check_connection(self, remote: bool) -> Result<Self> {
        if remote && self == Self::Create {
            return Err(anyhow!(crate::cmd::mcp::remote::NO_HOSTED_CREATE));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Eq, Hash, PartialEq)]
pub(super) enum Profile {
    Default,
    Named(String),
}

impl Profile {
    fn from_option(profile: Option<String>) -> Self {
        match profile {
            Some(profile) => Self::Named(profile),
            None => Self::Default,
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Default => "default profile".to_string(),
            Self::Named(profile) => format!("profile '{profile}'"),
        }
    }

    fn config_name(&self) -> Option<&str> {
        match self {
            Self::Default => None,
            Self::Named(profile) => Some(profile),
        }
    }

    fn command_prefix(&self) -> String {
        match self {
            Self::Default => "sift-cli".to_string(),
            Self::Named(profile) => format!("sift-cli --profile {profile}"),
        }
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) struct Registration {
    access: AccessMode,
    profile: Profile,
    disable_update_check: bool,
    remote: bool,
}

impl Registration {
    fn new(access: AccessMode, profile: Profile) -> Self {
        Self {
            access,
            profile,
            disable_update_check: false,
            remote: false,
        }
    }

    fn with_update_check_disabled(mut self, disabled: bool) -> Self {
        self.disable_update_check = disabled;
        self
    }

    fn with_remote(mut self, remote: bool) -> Self {
        self.remote = remote;
        self
    }

    fn label(&self) -> String {
        let mut label = format!("{}, {}", self.access.label(), self.profile.label());
        if self.remote {
            label.push_str(", hosted MCP");
        }
        if self.disable_update_check {
            label.push_str(", update check disabled");
        }
        label
    }
}

#[derive(Debug, Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) enum Harness {
    Claude,
    Codex,
    Cursor,
    Gemini,
    Antigravity,
    OpenCode,
}

impl Harness {
    fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Cursor => "Cursor",
            Self::Gemini => "Gemini CLI",
            Self::Antigravity => "Antigravity CLI",
            Self::OpenCode => "OpenCode",
        }
    }
}

pub(super) struct Environment {
    home: PathBuf,
    current_exe: PathBuf,
    path: OsString,
    harnesses: Vec<Harness>,
}

impl Environment {
    fn discover() -> Result<Self> {
        let home = dirs::home_dir().context("failed to locate the user home directory")?;
        let current_exe =
            env::current_exe().context("failed to locate the running sift-cli executable")?;
        let path = env::var_os("PATH").unwrap_or_default();
        let mut environment = Self {
            home,
            current_exe,
            path,
            harnesses: Vec::new(),
        };
        environment.harnesses = environment.detect_harnesses();
        Ok(environment)
    }

    fn detect_harnesses(&self) -> Vec<Harness> {
        let candidates = [
            (Harness::Claude, &["claude"][..], self.home.join(".claude")),
            (Harness::Codex, &["codex"][..], self.home.join(".codex")),
            (
                Harness::Cursor,
                &["cursor", "cursor-agent"][..],
                self.home.join(".cursor"),
            ),
            (
                Harness::Gemini,
                &["gemini"][..],
                self.home.join(".gemini").join("settings.json"),
            ),
            (
                Harness::Antigravity,
                &["agy"][..],
                self.home.join(".gemini").join("antigravity-cli"),
            ),
            (
                Harness::OpenCode,
                &["opencode"][..],
                self.home.join(".config").join("opencode"),
            ),
        ];

        candidates
            .into_iter()
            .filter_map(|(harness, commands, config_path)| {
                let command_exists = commands
                    .iter()
                    .any(|command| self.command_available(command));
                // A config path alone counts, so headless environments
                // without client binaries still install the skill.
                let detected = command_exists || config_path.exists();
                detected.then_some(harness)
            })
            .collect()
    }

    fn command_available(&self, command: &str) -> bool {
        env::split_paths(&self.path).any(|directory| {
            let direct = directory.join(command);
            if is_executable(&direct) {
                return true;
            }
            cfg!(windows)
                && ["exe", "cmd", "bat"].iter().any(|extension| {
                    is_executable(&directory.join(format!("{command}.{extension}")))
                })
        })
    }

    #[cfg(test)]
    fn for_test(home: PathBuf, current_exe: PathBuf, harnesses: Vec<Harness>) -> Self {
        Self {
            home,
            current_exe,
            path: OsString::new(),
            harnesses,
        }
    }
}

pub async fn install(profile: Option<String>, args: AgentInstallArgs) -> Result<ExitCode> {
    let access = if args.allow_destructive || args.allow_write {
        AccessMode::Destructive
    } else if args.allow_create {
        AccessMode::Create
    } else {
        AccessMode::ReadOnly
    };
    let access = access.check_connection(args.remote)?;
    let registration = Registration::new(access, Profile::from_option(profile))
        .with_update_check_disabled(args.disable_update_check)
        .with_remote(args.remote);
    let result = install_environment(
        &Environment::discover()?,
        "Installed",
        &registration,
        args.path.as_deref(),
    )?;
    if result == ExitCode::SUCCESS {
        print_install_update_notice().await;
    }
    Ok(result)
}

async fn print_install_update_notice() {
    let current = match Version::parse(env!("CARGO_PKG_VERSION")) {
        Ok(current) => current,
        Err(_) => return,
    };
    let Ok(Some(latest)) = version::latest_with_cache().await else {
        return;
    };
    if let Some(message) = version::outdated_warning(&current, &latest) {
        println!("\n{message}\n");
    }
}

pub async fn update(profile: Option<String>, args: AgentUpdateArgs) -> Result<ExitCode> {
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    match version::fetch_latest().await {
        Ok(Some(latest)) if latest > current => {
            println!("sift-cli {current} is outdated; the current agent bundle was not installed.");
            println!("Update the CLI and its embedded bundle with:");
            println!("\n  {}\n", version::install_command());
            println!("Then run `sift-cli agent update` again.");
            return Ok(ExitCode::FAILURE);
        }
        Ok(_) => {}
        Err(error) => {
            eprintln!(
                "warning: unable to check GitHub for a newer sift-cli release ({error}); \
                 refreshing the bundle embedded in this CLI"
            );
        }
    }

    let environment = Environment::discover()?;
    let inference = infer_registration(&environment)?;
    let requested_access = if args.allow_destructive || args.allow_write {
        Some(AccessMode::Destructive)
    } else if args.allow_create {
        Some(AccessMode::Create)
    } else if args.read_only {
        Some(AccessMode::ReadOnly)
    } else {
        None
    };
    let explicit_access = requested_access.is_some();
    let requested_profile = if args.default_profile {
        Some(Profile::Default)
    } else {
        profile.map(Profile::Named)
    };
    let requested_update_check = if args.disable_update_check {
        Some(true)
    } else if args.enable_update_check {
        Some(false)
    } else {
        None
    };
    let requested_remote = if args.remote {
        Some(true)
    } else if args.local {
        Some(false)
    } else {
        None
    };

    let unresolved_access = requested_access.is_none() && inference.access.is_mixed();
    let unresolved_profile = requested_profile.is_none() && inference.profile.is_mixed();
    let unresolved_update_check =
        requested_update_check.is_none() && inference.update_check.is_mixed();
    let unresolved_remote = requested_remote.is_none() && inference.remote.is_mixed();
    if unresolved_access || unresolved_profile || unresolved_update_check || unresolved_remote {
        println!("No changes were made because detected MCP clients are not configured uniformly.");
        if unresolved_access {
            println!(
                "- Access modes are mixed. Choose `--allow-destructive`, `--allow-create`, or `--read-only`."
            );
        }
        if unresolved_profile {
            println!("- Profiles are mixed. Choose `--profile <name>` or `--default-profile`.");
        }
        if unresolved_update_check {
            println!(
                "- Update checks are mixed. Choose `--enable-update-check` or `--disable-update-check`."
            );
        }
        if unresolved_remote {
            println!("- Local and hosted MCP are mixed. Choose `--local` or `--remote`.");
        }
        return Ok(ExitCode::FAILURE);
    }

    let access = requested_access.unwrap_or_else(|| match inference.access {
        Inference::Resolved(access) => access,
        Inference::Mixed => unreachable!("mixed access was handled above"),
    });
    let profile = requested_profile.unwrap_or_else(|| match inference.profile {
        Inference::Resolved(profile) => profile,
        Inference::Mixed => unreachable!("mixed profiles were handled above"),
    });
    let disable_update_check =
        requested_update_check.unwrap_or_else(|| match inference.update_check {
            Inference::Resolved(disabled) => disabled,
            Inference::Mixed => unreachable!("mixed update checks were handled above"),
        });
    let remote = requested_remote.unwrap_or_else(|| match inference.remote {
        Inference::Resolved(remote) => remote,
        Inference::Mixed => unreachable!("mixed connections were handled above"),
    });
    if remote && access == AccessMode::Create && !explicit_access {
        bail!(
            "Detected MCP clients allow creates only, which hosted Sift MCP does not support. \
             Add `--read-only` or `--allow-write`."
        );
    }
    let access = access.check_connection(remote)?;
    let registration = Registration::new(access, profile)
        .with_update_check_disabled(disable_update_check)
        .with_remote(remote);

    install_environment(&environment, "Updated", &registration, None)
}

pub async fn doctor(expected_profile: Option<String>) -> Result<ExitCode> {
    let environment = Environment::discover()?;
    println!("Sift agent bundle {}", env!("CARGO_PKG_VERSION"));

    let mut unhealthy = check_release().await;
    let mut blocked = false;
    let mut warnings = false;
    if environment.harnesses.is_empty() {
        println!(
            "{} No supported AI coding clients were detected.",
            error_status()
        );
        return Ok(ExitCode::FAILURE);
    }

    println!(
        "Detected: {}",
        environment
            .harnesses
            .iter()
            .map(|harness| harness.label())
            .collect::<Vec<_>>()
            .join(", ")
    );

    for target in skill::targets(&environment) {
        let clients = harness_labels(&target.harnesses);
        match skill::inspect(&target.path)? {
            skill::State::Current => {
                println!("{} {clients} skill: {}", ok_status(), target.path.display());
            }
            skill::State::Missing => {
                println!(
                    "{} {clients} skill is missing: {}",
                    error_status(),
                    target.path.display()
                );
                unhealthy = true;
            }
            skill::State::ManagedOutdated => {
                println!(
                    "{} {clients} skill is from a different sift-cli release: {}",
                    error_status(),
                    target.path.display()
                );
                unhealthy = true;
            }
            skill::State::Conflict => {
                println!(
                    "{} {clients} has an unmanaged skill at {}",
                    error_status(),
                    target.path.display()
                );
                unhealthy = true;
                blocked = true;
            }
        }
    }

    // Skill inspection is local file IO, but each Claude/Codex registration costs an `mcp`
    // subprocess round-trip, so inspect every client under a spinner before reporting.
    let spinner = Spinner::new();
    spinner.set_message(format!("{} Sift MCP registrations...", "Checking".green()));
    let mut inspected = Vec::new();
    for harness in &environment.harnesses {
        inspected.push((*harness, config::inspect(*harness, &environment)?));
    }
    spinner.finish_and_clear();

    let mut registrations = Vec::new();
    for (harness, state) in inspected {
        match state {
            config::State::Current(registration) => {
                println!(
                    "{} {} MCP registration ({})",
                    ok_status(),
                    harness.label(),
                    registration.label()
                );
                registrations.push(registration);
            }
            config::State::Missing => {
                println!(
                    "{} {} MCP registration is missing",
                    error_status(),
                    harness.label()
                );
                unhealthy = true;
            }
            config::State::ManagedDrift(registration) => {
                println!(
                    "{} {} MCP registration differs from the current bundle ({})",
                    error_status(),
                    harness.label(),
                    registration.label()
                );
                registrations.push(registration);
                unhealthy = true;
            }
            config::State::Conflict(detail) => {
                println!(
                    "{} {} MCP registration: {detail}",
                    error_status(),
                    harness.label()
                );
                unhealthy = true;
                blocked = true;
            }
            config::State::Unavailable(detail) => {
                println!(
                    "{} {} MCP registration: {detail}",
                    error_status(),
                    harness.label()
                );
                unhealthy = true;
                blocked = true;
            }
            config::State::Unregistrable(detail) => {
                println!(
                    "{} {} MCP registration not inspectable: {detail}",
                    warning_status(),
                    harness.label()
                );
                warnings = true;
            }
        }
    }
    let inference = RegistrationInference::from_registrations(&registrations);
    let profiles = registrations
        .iter()
        .map(|registration| registration.profile.clone())
        .collect::<Vec<_>>();
    let mixed_access = inference.access.is_mixed();
    if mixed_access {
        println!(
            "{} Detected MCP clients use mixed access modes.",
            error_status()
        );
        unhealthy = true;
    }
    let mixed_profiles = inference.profile.is_mixed();
    if mixed_profiles {
        println!(
            "{} Detected MCP clients use mixed profiles.",
            error_status()
        );
        unhealthy = true;
    }
    let mixed_update_checks = inference.update_check.is_mixed();
    if mixed_update_checks {
        println!(
            "{} Detected MCP clients use mixed update-check settings.",
            error_status()
        );
        unhealthy = true;
    }
    let mixed_remotes = inference.remote.is_mixed();
    if mixed_remotes {
        println!(
            "{} Detected MCP clients mix local and hosted MCP.",
            error_status()
        );
        unhealthy = true;
    }
    let expected_profile = expected_profile.map(Profile::Named);
    let unexpected_profile = expected_profile.as_ref().is_some_and(|expected| {
        profiles.len() != environment.harnesses.len()
            || profiles.iter().any(|installed| installed != expected)
    });
    if unexpected_profile {
        println!(
            "{} Detected MCP clients do not all use the requested {}.",
            error_status(),
            expected_profile.as_ref().expect("checked above").label()
        );
        unhealthy = true;
    }
    let integration_unhealthy = unhealthy;

    // Only the local server reads `app_uri`; `mcp --remote` does not need it.
    let needs_app_uri = registrations
        .iter()
        .any(|registration| !registration.remote);
    if !mixed_profiles
        && !unexpected_profile
        && let Some(profile) = profiles.first()
    {
        match profile_config::inspect_app_uri(profile.config_name()) {
            Ok(_) if !needs_app_uri => {
                println!("{} {} found.", ok_status(), profile.label());
            }
            Err(error) if !needs_app_uri => {
                println!(
                    "{} Could not read {}: {error}",
                    error_status(),
                    profile.label()
                );
                unhealthy = true;
            }
            Ok(AppUriState::Configured(app_uri)) => {
                println!("{} {} app_uri: {app_uri}", ok_status(), profile.label());
            }
            Ok(AppUriState::MissingKnown(app_uri)) => {
                println!("{} {} has no app_uri.", error_status(), profile.label());
                println!(
                    "Run `{} config update --app-uri {app_uri}` to set it.",
                    profile.command_prefix()
                );
                unhealthy = true;
            }
            Ok(AppUriState::MissingUnknown(rest_uri)) => {
                println!("{} {} has no app_uri.", error_status(), profile.label());
                if let Some(rest_uri) = rest_uri {
                    println!("No public Sift app URL maps from {rest_uri}.");
                }
                println!("Open your Sift web app and copy its URL origin.");
                println!(
                    "Then run `{} config update --app-uri <SIFT_WEB_ORIGIN>`.",
                    profile.command_prefix()
                );
                unhealthy = true;
            }
            Ok(AppUriState::Invalid) => {
                println!(
                    "{} {} has an app_uri value that is not a string.",
                    error_status(),
                    profile.label()
                );
                println!(
                    "Set it with `{} config update --app-uri <SIFT_WEB_ORIGIN>`.",
                    profile.command_prefix()
                );
                unhealthy = true;
            }
            Err(error) => {
                println!(
                    "{} Could not inspect app_uri for {}: {error}",
                    warning_status(),
                    profile.label()
                );
                warnings = true;
            }
        }
    }

    if unhealthy {
        if blocked {
            println!(
                "Resolve the reported conflicts or inspection errors before repairing all \
                 detected integrations together."
            );
        }
        if mixed_access {
            println!(
                "Choose one explicitly with `sift-cli agent update --allow-destructive` or \
                 `sift-cli agent update --read-only`."
            );
        }
        if mixed_profiles {
            match expected_profile.as_ref() {
                Some(Profile::Named(profile)) => {
                    println!(
                        "Run `sift-cli agent update --profile {profile}` to switch every detected \
                         integration."
                    );
                }
                _ => {
                    println!(
                        "Choose one explicitly with `sift-cli agent update --profile <name>` or \
                         `sift-cli agent update --default-profile`."
                    );
                }
            }
        }
        if mixed_update_checks {
            println!(
                "Choose one explicitly with `sift-cli agent update --enable-update-check` or \
                 `sift-cli agent update --disable-update-check`."
            );
        }
        if mixed_remotes {
            println!(
                "Choose one explicitly with `sift-cli agent update --local` or \
                 `sift-cli agent update --remote`."
            );
        }
        if unexpected_profile && !mixed_profiles {
            println!(
                "Run `sift-cli agent update --profile {}` to switch every detected integration.",
                match expected_profile.as_ref().expect("checked above") {
                    Profile::Named(profile) => profile,
                    Profile::Default => unreachable!("doctor only accepts named profiles"),
                }
            );
        }
        if blocked
            && !mixed_access
            && !mixed_profiles
            && !mixed_update_checks
            && !mixed_remotes
            && !unexpected_profile
        {
            println!(
                "Then run `sift-cli agent update` to repair all detected integrations together."
            );
        }
        if integration_unhealthy
            && !blocked
            && !mixed_access
            && !mixed_profiles
            && !mixed_update_checks
            && !mixed_remotes
            && !unexpected_profile
        {
            println!("Run `sift-cli agent update` to repair the detected integrations.");
        }
        Ok(ExitCode::FAILURE)
    } else if warnings {
        println!("All detected Sift agent integrations are healthy with warnings.");
        Ok(ExitCode::SUCCESS)
    } else {
        println!("All detected Sift agent integrations are healthy.");
        Ok(ExitCode::SUCCESS)
    }
}

pub fn uninstall() -> Result<ExitCode> {
    uninstall_environment(&Environment::discover()?)
}

fn uninstall_environment(environment: &Environment) -> Result<ExitCode> {
    if environment.harnesses.is_empty() {
        println!("No supported AI coding clients were detected; nothing to uninstall.");
        return Ok(ExitCode::SUCCESS);
    }

    let targets = skill::targets(environment);
    let mut blockers = Vec::new();
    for target in &targets {
        if skill::inspect(&target.path)? == skill::State::Conflict {
            blockers.push(format!(
                "{} has an unmanaged skill at {}",
                harness_labels(&target.harnesses),
                target.path.display()
            ));
        }
    }
    for harness in &environment.harnesses {
        match config::inspect(*harness, environment)? {
            config::State::Conflict(detail) | config::State::Unavailable(detail) => {
                blockers.push(format!("{} MCP registration: {detail}", harness.label()));
            }
            config::State::Unregistrable(_) => {}
            _ => {}
        }
    }
    if !blockers.is_empty() {
        println!("No changes were made because the existing setup needs attention:");
        for blocker in blockers {
            println!("  - {blocker}");
        }
        return Ok(ExitCode::FAILURE);
    }

    for target in targets {
        let clients = harness_labels(&target.harnesses);
        match skill::inspect(&target.path)? {
            skill::State::Missing => println!("[skip] {clients} skill was not installed"),
            skill::State::Current | skill::State::ManagedOutdated => {
                skill::uninstall(&target.path)?;
                println!("[removed] {clients} skill: {}", target.path.display());
            }
            skill::State::Conflict => {
                unreachable!("unmanaged skills are rejected during preflight");
            }
        }
    }

    let mut skipped_registration = false;
    for harness in &environment.harnesses {
        let state = config::inspect(*harness, environment)?;
        match &state {
            config::State::Missing => {
                println!(
                    "[skip] {} MCP registration was not installed",
                    harness.label()
                );
            }
            config::State::Conflict(detail) | config::State::Unavailable(detail) => {
                unreachable!(
                    "{} config changed after preflight: {detail}",
                    harness.label()
                );
            }
            config::State::Unregistrable(detail) => {
                println!(
                    "{} Skipped {} MCP registration: {detail}",
                    warning_status(),
                    harness.label()
                );
                skipped_registration = true;
            }
            config::State::Current(_) | config::State::ManagedDrift(_) => {
                config::uninstall(*harness, environment)?;
                println!("[removed] {} MCP registration", harness.label());
            }
        }
    }

    if skipped_registration {
        println!("Removed the Sift agent skills; inaccessible MCP registrations were unchanged.");
    } else {
        println!("Removed the Sift agent bundle from every detected client.");
    }
    Ok(ExitCode::SUCCESS)
}

fn install_environment(
    environment: &Environment,
    verb: &str,
    registration: &Registration,
    extra_skill_path: Option<&Path>,
) -> Result<ExitCode> {
    if environment.harnesses.is_empty() && extra_skill_path.is_none() {
        println!(
            "No supported AI coding clients were detected. Supported clients: \
             Claude Code, Codex, Cursor, Gemini CLI, Antigravity CLI, and OpenCode."
        );
        return Ok(ExitCode::FAILURE);
    }

    // Each detected Claude/Codex client costs several `mcp` subprocess round-trips, so
    // hold a spinner across the whole silent stretch that precedes the result lines.
    let spinner = Spinner::new();
    spinner.set_message(format!("{} Sift MCP and skills...", "Installing".green()));

    let mut targets = skill::targets(environment);
    // Empty harnesses marks the caller-requested --path target; drop it when
    // a detected client already installs to the same directory.
    if let Some(path) = extra_skill_path
        && !targets.iter().any(|target| target.path == path)
    {
        targets.push(skill::Target {
            path: path.to_path_buf(),
            harnesses: Vec::new(),
        });
    }
    let mut blockers = Vec::new();
    for target in &targets {
        if skill::inspect(&target.path)? == skill::State::Conflict {
            blockers.push(format!(
                "{} has an unmanaged skill at {}",
                target_label(&target.harnesses),
                target.path.display()
            ));
        }
    }
    let mut registrable = Vec::new();
    let mut skipped = Vec::new();
    for harness in &environment.harnesses {
        let state = config::inspect(*harness, environment)?;
        match state {
            config::State::Conflict(detail) | config::State::Unavailable(detail) => {
                blockers.push(format!("{} MCP registration: {detail}", harness.label()));
            }
            config::State::Unregistrable(detail) => {
                skipped.push((*harness, detail));
            }
            _ => {
                registrable.push(*harness);
            }
        }
    }

    if !blockers.is_empty() {
        spinner.finish_and_clear();
        println!("No changes were made because the existing setup needs attention:");
        for blocker in blockers {
            println!("  - {blocker}");
        }
        return Ok(ExitCode::FAILURE);
    }

    let config_snapshots = registrable
        .iter()
        .map(|harness| config::snapshot(*harness, environment))
        .collect::<Result<Vec<_>>>()?;
    let mut replacements = Vec::new();
    let mut installed_configs = 0;
    let apply_result = (|| -> Result<()> {
        for target in &targets {
            replacements.push(skill::begin_install(&target.path)?);
        }
        for harness in &registrable {
            config::install(*harness, environment, registration)?;
            installed_configs += 1;
        }
        Ok(())
    })();
    if let Err(error) = apply_result {
        let mut rollback_errors = Vec::new();
        for snapshot in config_snapshots[..installed_configs].iter().rev() {
            if let Err(rollback_error) = config::restore(snapshot, environment) {
                rollback_errors.push(rollback_error.to_string());
            }
        }
        for replacement in replacements.into_iter().rev() {
            if let Err(rollback_error) = replacement.rollback() {
                rollback_errors.push(rollback_error.to_string());
            }
        }
        if rollback_errors.is_empty() {
            return Err(error.context("all earlier agent integration changes were rolled back"));
        }
        return Err(anyhow!(
            "{error:#}; rollback also failed: {}",
            rollback_errors.join("; ")
        ));
    }

    let mut cleanup_errors = Vec::new();
    for replacement in replacements {
        if let Err(error) = replacement.commit() {
            cleanup_errors.push(error.to_string());
        }
    }
    if !cleanup_errors.is_empty() {
        return Err(anyhow!(
            "installed the agent bundle but failed to remove temporary backups: {}",
            cleanup_errors.join("; ")
        ));
    }

    spinner.finish_and_clear();

    for target in &targets {
        println!(
            "{} {verb} {} skill: {}",
            ok_status(),
            target_label(&target.harnesses),
            target.path.display()
        );
    }
    for harness in &registrable {
        println!(
            "{} {verb} {} MCP registration ({})",
            ok_status(),
            harness.label(),
            registration.label()
        );
    }
    for (harness, detail) in &skipped {
        println!(
            "{} Skipped {} MCP registration: {detail}. The skill is installed; rerun \
             `{} agent install` once the client is available.",
            warning_status(),
            harness.label(),
            registration.profile.command_prefix()
        );
    }

    if registrable.is_empty() {
        println!(
            "{verb} the Sift agent skill for: {}; no MCP registrations were made.",
            target_label(&environment.harnesses)
        );
    } else {
        println!(
            "{verb} the Sift agent bundle for: {} ({}).",
            harness_labels(&registrable),
            registration.label()
        );
    }
    Ok(ExitCode::SUCCESS)
}

#[derive(Debug, Eq, PartialEq)]
enum Inference<T> {
    Resolved(T),
    Mixed,
}

impl<T> Inference<T> {
    fn is_mixed(&self) -> bool {
        matches!(self, Self::Mixed)
    }
}

/// The one value every registration shares, or `default` when there are none.
fn infer<T: Clone + PartialEq>(values: &[T], default: T) -> Inference<T> {
    match values.first() {
        Some(first) if values.iter().any(|value| value != first) => Inference::Mixed,
        Some(first) => Inference::Resolved(first.clone()),
        None => Inference::Resolved(default),
    }
}

struct RegistrationInference {
    access: Inference<AccessMode>,
    profile: Inference<Profile>,
    update_check: Inference<bool>,
    remote: Inference<bool>,
}

impl RegistrationInference {
    fn from_registrations(registrations: &[Registration]) -> Self {
        fn field<T>(registrations: &[Registration], get: impl Fn(&Registration) -> T) -> Vec<T> {
            registrations.iter().map(get).collect()
        }
        Self {
            access: infer(&field(registrations, |r| r.access), AccessMode::ReadOnly),
            profile: infer(
                &field(registrations, |r| r.profile.clone()),
                Profile::Default,
            ),
            update_check: infer(&field(registrations, |r| r.disable_update_check), false),
            remote: infer(&field(registrations, |r| r.remote), false),
        }
    }
}

fn infer_registration(environment: &Environment) -> Result<RegistrationInference> {
    let mut registrations = Vec::new();
    for harness in &environment.harnesses {
        match config::inspect(*harness, environment)? {
            config::State::Current(registration) | config::State::ManagedDrift(registration) => {
                registrations.push(registration);
            }
            _ => {}
        }
    }
    Ok(RegistrationInference::from_registrations(&registrations))
}

async fn check_release() -> bool {
    let current = match Version::parse(env!("CARGO_PKG_VERSION")) {
        Ok(current) => current,
        Err(error) => {
            println!(
                "{} Could not parse the installed CLI version: {error}",
                warning_status()
            );
            return false;
        }
    };
    let latest = {
        let spinner = Spinner::new();
        spinner.set_message(format!(
            "{} for a newer sift-cli release...",
            "Checking".green()
        ));
        version::latest_with_cache().await
    };
    match latest {
        Ok(Some(latest)) if latest > current => {
            println!(
                "{} sift-cli {current} is outdated; latest is {latest}",
                error_status()
            );
            println!("Update with:\n\n  {}\n", version::install_command());
            true
        }
        Ok(Some(_)) => {
            println!("{} sift-cli {current} is current", ok_status());
            false
        }
        Ok(None) => {
            println!(
                "{} No stable sift-cli releases were found on GitHub",
                warning_status()
            );
            false
        }
        Err(error) => {
            println!(
                "{} Could not check for a newer sift-cli release: {error}",
                warning_status()
            );
            false
        }
    }
}

/// `harness_labels`, with a name for the caller-requested `--path` target.
fn target_label(harnesses: &[Harness]) -> String {
    if harnesses.is_empty() {
        "requested --path".to_string()
    } else {
        harness_labels(harnesses)
    }
}

fn harness_labels(harnesses: &[Harness]) -> String {
    harnesses
        .iter()
        .map(|harness| harness.label())
        .collect::<Vec<_>>()
        .join("/")
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}
