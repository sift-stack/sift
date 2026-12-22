mod config;
mod files;
mod hosted;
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

use hosted::HostedEntry;
pub use hosted::auth_headers;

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
}

#[derive(Debug, Clone, Eq, Hash, PartialEq)]
pub(super) enum Profile {
    Default,
    Named(String),
}

impl Profile {
    /// The profile `--profile` selects. `default` is the default profile unless
    /// sift.toml has a `[default]` table, as when other commands load it.
    fn from_option(profile: Option<String>) -> Self {
        let config = crate::cmd::config::get_config_file_path()
            .and_then(|path| crate::cmd::config::load_config(&path))
            .ok()
            .flatten()
            .unwrap_or_default();
        match crate::cmd::config::resolve_profile(&config, profile) {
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
}

impl Registration {
    fn new(access: AccessMode, profile: Profile) -> Self {
        Self {
            access,
            profile,
            disable_update_check: false,
        }
    }

    fn with_update_check_disabled(mut self, disabled: bool) -> Self {
        self.disable_update_check = disabled;
        self
    }

    fn label(&self) -> String {
        let mut label = format!("{}, {}", self.access.label(), self.profile.label());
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
    /// Claude Code's user config, `.claude.json` in `CLAUDE_CONFIG_DIR` or home.
    claude_config: PathBuf,
    /// Codex's `config.toml` in `CODEX_HOME`, or `~/.codex`.
    codex_config: PathBuf,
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
        let claude_config = env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|dir| !dir.is_empty())
            .map_or_else(|| home.clone(), PathBuf::from)
            .join(".claude.json");
        let codex_config = env::var_os("CODEX_HOME")
            .filter(|dir| !dir.is_empty())
            .map_or_else(|| home.join(".codex"), PathBuf::from)
            .join("config.toml");
        let mut environment = Self {
            home,
            claude_config,
            codex_config,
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
            claude_config: home.join(".claude.json"),
            codex_config: home.join(".codex").join("config.toml"),
            home,
            current_exe,
            path: OsString::new(),
            harnesses,
        }
    }
}

pub async fn install(profile: Option<String>, args: AgentInstallArgs) -> Result<ExitCode> {
    let environment = Environment::discover()?;
    let inventory = hosted::Inventory::load(&environment);
    inventory.print_warnings();
    let profile = Profile::from_option(profile);
    let changes = if args.hosted {
        let allow_write = args.allow_write || args.allow_destructive;
        if args.allow_create && !allow_write {
            bail!(hosted::NO_HOSTED_CREATE);
        }
        plan_hosted_install(&environment, &inventory, profile, allow_write)?
    } else {
        let access = if args.allow_destructive {
            AccessMode::Destructive
        } else if args.allow_create {
            AccessMode::Create
        } else {
            AccessMode::ReadOnly
        };
        let registration = Registration::new(access, profile)
            .with_update_check_disabled(args.disable_update_check);
        Changes::local(registration, &environment, &inventory)
    };
    let result = install_environment(&environment, "Installed", &changes, args.path.as_deref())?;
    if result == ExitCode::SUCCESS {
        print_install_update_notice().await;
    }
    Ok(result)
}

/// What an install or update writes.
#[derive(Default)]
struct Changes {
    /// The local server registration, and the clients to write it to.
    local: Option<(Registration, Vec<Harness>)>,
    hosted: Vec<hosted::Change>,
    /// Labels of hosted entries that already match and are left alone.
    current: Vec<String>,
    blockers: Vec<String>,
    skipped: Vec<(Harness, String)>,
    /// Clients that cannot run a header helper, and the URL to give them.
    manual: Vec<Harness>,
    manual_url: Option<String>,
}

impl Changes {
    /// A local server registration for every client that has no hosted entry
    /// for the same profile.
    fn local(
        registration: Registration,
        environment: &Environment,
        inventory: &hosted::Inventory,
    ) -> Self {
        let (skipped, harnesses): (Vec<_>, Vec<_>) = inventory
            .local_harnesses(environment)
            .into_iter()
            .partition(|harness| inventory.has_hosted(*harness, &registration.profile));
        let skipped = skipped
            .into_iter()
            .map(|harness| {
                (
                    harness,
                    format!(
                        "it has a hosted MCP entry for the {}",
                        registration.profile.label()
                    ),
                )
            })
            .collect();
        Self {
            local: Some((registration, harnesses)),
            skipped,
            ..Self::default()
        }
    }
}

fn plan_hosted_install(
    environment: &Environment,
    inventory: &hosted::Inventory,
    profile: Profile,
    allow_write: bool,
) -> Result<Changes> {
    hosted::check_profile(&profile)?;
    let entry = HostedEntry {
        profile: profile.clone(),
        allow_write,
    };
    let mut changes = Changes {
        manual_url: Some(entry.profile_url()?),
        ..Changes::default()
    };
    for harness in &environment.harnesses {
        if !hosted::supports(*harness) {
            changes.manual.push(*harness);
            continue;
        }
        if let Some(detail) = hosted::unavailable(environment, *harness) {
            changes.skipped.push((*harness, detail));
            continue;
        }
        if inventory.is_unreadable(*harness) {
            changes
                .skipped
                .push((*harness, "its config could not be read".to_string()));
            continue;
        }
        let mut change = hosted::Change::write(*harness, entry.clone())?;
        if let Some(blocker) = inventory.foreign_entry(*harness, &change.name) {
            changes.blockers.push(blocker);
            continue;
        }
        if inventory.get(*harness, "sift").is_none() {
            match config::inspect(*harness, environment)? {
                config::State::Current(local) | config::State::ManagedDrift(local)
                    if local.profile == profile =>
                {
                    change.replaces_local = true;
                }
                config::State::Current(local) | config::State::ManagedDrift(local)
                    if change.name == "sift" =>
                {
                    changes.blockers.push(format!(
                        "{} has a local `sift` entry for the {}. Run `{} agent update --hosted` \
                         to move it to hosted MCP first.",
                        harness.label(),
                        local.profile.label(),
                        local.profile.command_prefix()
                    ));
                    continue;
                }
                config::State::Conflict(detail) if change.name == "sift" => {
                    changes
                        .blockers
                        .push(format!("{} MCP registration: {detail}", harness.label()));
                    continue;
                }
                _ => {}
            }
        }
        changes.hosted.push(change);
    }
    Ok(changes)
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
    let inventory = hosted::Inventory::load(&environment);
    inventory.print_warnings();
    let requested_access = if args.allow_destructive || args.allow_write {
        Some(AccessMode::Destructive)
    } else if args.allow_create {
        Some(AccessMode::Create)
    } else if args.read_only {
        Some(AccessMode::ReadOnly)
    } else {
        None
    };
    let requested_profile = if args.default_profile {
        Some(Profile::Default)
    } else {
        profile.map(|profile| Profile::from_option(Some(profile)))
    };
    let requested_update_check = if args.disable_update_check {
        Some(true)
    } else if args.enable_update_check {
        Some(false)
    } else {
        None
    };

    let mut changes = Changes::default();
    let mut failed_profiles = Vec::new();
    let mut report_failure = |harness: Harness, entry: &HostedEntry, error: anyhow::Error| {
        println!(
            "{} {} hosted MCP `{}`: {error:#}",
            error_status(),
            harness.label(),
            entry.server_name()
        );
        if !failed_profiles.contains(&entry.profile) {
            println!(
                "Fix the {} in sift.toml, or run `{} agent uninstall` to remove its hosted MCP \
                 entries.",
                entry.profile.label(),
                entry.profile.command_prefix()
            );
            failed_profiles.push(entry.profile.clone());
        }
    };

    // Every entry keeps its profile; `--profile` selects which entries to refresh.
    let touches_hosted = args.hosted
        || inventory.managed().any(|(_, _, entry)| {
            requested_profile
                .as_ref()
                .is_none_or(|profile| *profile == entry.profile)
        });
    let requested_write = match requested_access {
        Some(AccessMode::Create) if touches_hosted => bail!(hosted::NO_HOSTED_CREATE),
        Some(access) => Some(access == AccessMode::Destructive),
        None => None,
    };
    for (harness, found, current) in inventory.managed() {
        if requested_profile
            .as_ref()
            .is_some_and(|profile| *profile != current.profile)
        {
            continue;
        }
        if let Some(detail) = hosted::unavailable(&environment, harness) {
            changes.skipped.push((harness, detail));
            continue;
        }
        let entry = HostedEntry {
            profile: current.profile.clone(),
            allow_write: requested_write.unwrap_or(current.allow_write),
        };
        match hosted::Change::write(harness, entry.clone()) {
            Ok(change) if change.is_current(found, &environment) => {
                changes.current.push(change.label());
            }
            Ok(change) => changes.hosted.push(change),
            Err(error) => report_failure(harness, &entry, error),
        }
    }

    let hosted_harnesses = inventory.hosted_harnesses();
    let mut moved = Vec::new();
    if args.hosted {
        for harness in &inventory.local_harnesses(&environment) {
            if !hosted::supports(*harness) {
                changes.manual.push(*harness);
                continue;
            }
            if inventory.is_unreadable(*harness) {
                continue;
            }
            let (config::State::Current(local) | config::State::ManagedDrift(local)) =
                config::inspect(*harness, &environment)?
            else {
                continue;
            };
            if requested_profile
                .as_ref()
                .is_some_and(|profile| *profile != local.profile)
            {
                continue;
            }
            let profile = local.profile;
            hosted::check_profile(&profile)?;
            let allow_write = match (requested_write, local.access) {
                (Some(allow_write), _) => allow_write,
                (None, AccessMode::ReadOnly) => false,
                (None, AccessMode::Destructive) => true,
                (None, AccessMode::Create) => bail!(
                    "Detected MCP clients allow creates only, which hosted Sift MCP does not \
                     support. Add `--read-only` or `--allow-write`."
                ),
            };
            let entry = HostedEntry {
                profile,
                allow_write,
            };
            match hosted::Change::write(*harness, entry.clone()) {
                Ok(mut change) => {
                    if let Some(blocker) = inventory.foreign_entry(*harness, &change.name) {
                        changes.blockers.push(blocker);
                        continue;
                    }
                    // The refresh above may already rewrite this entry.
                    match changes
                        .hosted
                        .iter_mut()
                        .find(|planned| planned.harness == *harness && planned.name == change.name)
                    {
                        Some(planned) => planned.replaces_local = true,
                        None => {
                            change.replaces_local = true;
                            changes.hosted.push(change);
                        }
                    }
                    moved.push(*harness);
                }
                Err(error) => report_failure(*harness, &entry, error),
            }
        }
        if moved.is_empty() && failed_profiles.is_empty() {
            println!("Claude Code and Codex have no local MCP entries to move to hosted MCP.");
        }
    }
    changes.manual_url = changes
        .hosted
        .iter()
        .find_map(|change| match &change.action {
            hosted::Action::Write { url, .. } => Some(url.clone()),
            hosted::Action::Remove => None,
        });

    // With `--profile`, `--hosted` or any hosted entry, refresh only clients
    // that still have a matching local entry, so a client set up by hand is not
    // given the local server.
    let mut local = Vec::new();
    let mut registrations = Vec::new();
    for harness in &inventory.local_harnesses(&environment) {
        if moved.contains(harness) {
            continue;
        }
        let registration = match config::inspect(*harness, &environment)? {
            config::State::Current(registration) | config::State::ManagedDrift(registration) => {
                Some(registration)
            }
            config::State::Unavailable(detail) => {
                changes
                    .blockers
                    .push(format!("{} MCP registration: {detail}", harness.label()));
                continue;
            }
            _ => None,
        };
        let selected = match (&requested_profile, &registration) {
            (Some(requested), Some(registration)) => registration.profile == *requested,
            (Some(_), None) => false,
            (None, _) => true,
        };
        if !selected {
            continue;
        }
        if registration.is_some() || (hosted_harnesses.is_empty() && !args.hosted) {
            local.push(*harness);
        }
        registrations.extend(registration);
    }
    let inference = RegistrationInference::from_registrations(&registrations);

    let unresolved_access = requested_access.is_none() && inference.access.is_mixed();
    let unresolved_profile = requested_profile.is_none() && inference.profile.is_mixed();
    let unresolved_update_check =
        requested_update_check.is_none() && inference.update_check.is_mixed();
    if unresolved_access || unresolved_profile || unresolved_update_check {
        println!("No changes were made because detected MCP clients are not configured uniformly.");
        if unresolved_access {
            println!(
                "- Access modes are mixed. Choose `--allow-destructive`, `--allow-create`, or `--read-only`."
            );
        }
        if unresolved_profile {
            println!(
                "- Profiles are mixed. Run `sift-cli --profile <name> agent update` or \
                 `sift-cli agent update --default-profile` once for each profile, or run \
                 `sift-cli agent uninstall`, then `sift-cli --profile <name> agent install`, \
                 to use one profile everywhere."
            );
        }
        if unresolved_update_check {
            println!(
                "- Update checks are mixed. Choose `--enable-update-check` or `--disable-update-check`."
            );
        }
        return Ok(ExitCode::FAILURE);
    }

    if !local.is_empty() {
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
        let registration =
            Registration::new(access, profile).with_update_check_disabled(disable_update_check);
        changes.local = Some((registration, local));
    }

    let result = install_environment(&environment, "Updated", &changes, None)?;
    Ok(if failed_profiles.is_empty() {
        result
    } else {
        ExitCode::FAILURE
    })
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
    let inventory = hosted::Inventory::load(&environment);
    let hosted_harnesses = inventory.hosted_harnesses();
    let local_harnesses = inventory.local_harnesses(&environment);
    let mut inspected = Vec::new();
    for harness in &local_harnesses {
        inspected.push((*harness, config::inspect(*harness, &environment)?));
    }
    let hosted_checks = inventory
        .managed()
        .map(|(harness, found, entry)| (harness, found, entry, entry.profile_url()))
        .collect::<Vec<_>>();
    spinner.finish_and_clear();
    inventory.print_warnings();

    let mut registrations = Vec::new();
    let mut local_profiles = Vec::new();
    for (harness, state) in inspected {
        if let config::State::Current(registration) | config::State::ManagedDrift(registration) =
            &state
        {
            local_profiles.push((harness, registration.profile.clone()));
        }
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
            // A client with hosted entries needs no local entry.
            config::State::Missing if hosted_harnesses.contains(&harness) => {}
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
    let expected_profile = expected_profile.map(|profile| Profile::from_option(Some(profile)));
    let unexpected_profile = expected_profile.as_ref().is_some_and(|expected| {
        environment.harnesses.iter().any(|harness| {
            !local_profiles
                .iter()
                .any(|(h, profile)| h == harness && profile == expected)
                && !inventory.has_hosted(*harness, expected)
        })
    });
    if unexpected_profile {
        println!(
            "{} Not every detected MCP client has an entry for the requested {}.",
            error_status(),
            expected_profile.as_ref().expect("checked above").label()
        );
        unhealthy = true;
    }
    let integration_unhealthy = unhealthy;

    for (harness, found, entry, url) in &hosted_checks {
        let label = format!("{} hosted MCP `{}`", harness.label(), found.name);
        let current_helper = url
            .as_ref()
            .ok()
            .and_then(|url| entry.helper_command(&environment.current_exe, url).ok());
        match url {
            Ok(url) if found.url.as_deref() != Some(url.as_str()) => {
                println!(
                    "{} {label} does not match the rest_uri of the {}. Run `{} agent update` to \
                     fix it.",
                    error_status(),
                    entry.profile.label(),
                    entry.profile.command_prefix()
                );
                unhealthy = true;
            }
            Ok(_) if found.helper_command != current_helper => {
                println!(
                    "{} {label} runs a different sift-cli than this one. Run `{} agent update` \
                     to point it here.",
                    error_status(),
                    entry.profile.command_prefix()
                );
                unhealthy = true;
            }
            Ok(_) => println!(
                "{} {label} ({}, {})",
                ok_status(),
                entry.access_label(),
                entry.profile.label()
            ),
            Err(error) => {
                println!("{} {label}: {error:#}", error_status());
                println!(
                    "Fix the {} in sift.toml, or run `{} agent uninstall` to remove its hosted \
                     MCP entries.",
                    entry.profile.label(),
                    entry.profile.command_prefix()
                );
                unhealthy = true;
            }
        }
    }
    if hosted_harnesses.contains(&Harness::Codex) && env::var_os("SIFT_CONFIG_FILE").is_some() {
        println!(
            "{} SIFT_CONFIG_FILE is set, but Codex does not pass it to header helpers. Codex \
             hosted MCP entries read the default sift.toml.",
            warning_status()
        );
        warnings = true;
    }
    let names = |harness| {
        let mut names = inventory
            .managed()
            .filter(|(h, _, _)| *h == harness)
            .map(|(_, found, _)| found.name.clone())
            .collect::<Vec<_>>();
        names.sort();
        names
    };
    if hosted_harnesses.len() > 1 && names(Harness::Claude) != names(Harness::Codex) {
        println!(
            "{} Claude Code and Codex have different hosted MCP entries. Run \
             `sift-cli --profile <name> agent install --hosted` for each missing profile.",
            warning_status()
        );
        warnings = true;
    }

    if !mixed_profiles
        && !unexpected_profile
        && let Some(profile) = profiles.first()
    {
        match profile_config::inspect_app_uri(profile.config_name()) {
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
            println!(
                "To use one profile everywhere, run `sift-cli agent uninstall`, then \
                 `sift-cli --profile <name> agent install`."
            );
        }
        if mixed_update_checks {
            println!(
                "Choose one explicitly with `sift-cli agent update --enable-update-check` or \
                 `sift-cli agent update --disable-update-check`."
            );
        }
        if unexpected_profile && !mixed_profiles {
            let prefix = expected_profile
                .as_ref()
                .expect("checked above")
                .command_prefix();
            println!(
                "Run `{prefix} agent install` or `{prefix} agent install --hosted` to add it."
            );
        }
        if blocked
            && !mixed_access
            && !mixed_profiles
            && !mixed_update_checks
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

pub fn uninstall(profile: Option<String>) -> Result<ExitCode> {
    let environment = Environment::discover()?;
    let inventory = hosted::Inventory::load(&environment);
    inventory.print_warnings();
    match profile {
        Some(profile) => {
            let failed = uninstall_profile(
                &environment,
                &inventory,
                &Profile::from_option(Some(profile)),
            );
            Ok(if failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
        None => uninstall_environment(&environment, &inventory),
    }
}

/// Removes the local and hosted MCP entries that use `profile` and keeps the
/// skills. Reports each failure and goes on. Returns whether any removal failed.
fn uninstall_profile(
    environment: &Environment,
    inventory: &hosted::Inventory,
    profile: &Profile,
) -> bool {
    let mut removed = false;
    let mut failed = false;
    for harness in inventory.local_harnesses(environment) {
        let result = config::inspect(harness, environment).and_then(|state| match state {
            config::State::Current(registration) | config::State::ManagedDrift(registration)
                if registration.profile == *profile =>
            {
                config::uninstall(harness, environment)
            }
            config::State::Unavailable(detail) => Err(anyhow!(detail)),
            _ => Ok(false),
        });
        match result {
            Ok(true) => {
                println!("[removed] {} MCP registration", harness.label());
                removed = true;
            }
            Ok(false) => {}
            Err(error) => {
                println!(
                    "{} Could not remove the {} MCP registration: {error:#}",
                    error_status(),
                    harness.label()
                );
                failed = true;
            }
        }
    }
    let (removed_hosted, failed_hosted) = uninstall_hosted(environment, inventory, Some(profile));
    if !removed && !removed_hosted && !failed && !failed_hosted {
        println!("No MCP entries use the {}.", profile.label());
    }
    failed || failed_hosted
}

/// Removes the hosted entries of `profile`, or every hosted entry. Reports
/// each failure and goes on. Returns whether any entry was removed and
/// whether any removal failed.
fn uninstall_hosted(
    environment: &Environment,
    inventory: &hosted::Inventory,
    profile: Option<&Profile>,
) -> (bool, bool) {
    let mut removed = false;
    let mut failed = false;
    for (harness, found, entry) in inventory.managed() {
        if profile.is_some_and(|profile| *profile != entry.profile) {
            continue;
        }
        if let Some(detail) = hosted::unavailable(environment, harness) {
            println!(
                "{} Skipped {} hosted MCP `{}`: {detail}",
                warning_status(),
                harness.label(),
                found.name
            );
            continue;
        }
        let change = hosted::Change::remove(harness, found.name.clone());
        match change.apply(environment) {
            Ok(_) => {
                println!("[removed] {}", change.label());
                removed = true;
            }
            Err(error) => {
                println!(
                    "{} Could not remove {}: {error:#}",
                    error_status(),
                    change.label()
                );
                failed = true;
            }
        }
    }
    (removed, failed)
}

fn uninstall_environment(
    environment: &Environment,
    inventory: &hosted::Inventory,
) -> Result<ExitCode> {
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
    let local_harnesses = inventory.local_harnesses(environment);
    for harness in &local_harnesses {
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
    for harness in &local_harnesses {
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

    if uninstall_hosted(environment, inventory, None).1 {
        println!(
            "Removed the Sift agent skills and local MCP registrations; some hosted MCP entries remain."
        );
        return Ok(ExitCode::FAILURE);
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
    changes: &Changes,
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
    let mut blockers = changes.blockers.clone();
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
    let mut skipped = changes.skipped.clone();
    if let Some((_, harnesses)) = &changes.local {
        for harness in harnesses {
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
    }

    if !blockers.is_empty() {
        spinner.finish_and_clear();
        println!("No changes were made because the existing setup needs attention:");
        for blocker in blockers {
            println!("  - {blocker}");
        }
        return Ok(ExitCode::FAILURE);
    }

    // A local snapshot is taken before its change, so a change that fails
    // halfway is rolled back too. A hosted change undoes its own partial
    // failure, and is undone only if nothing else changed the entry since.
    enum Undo {
        Local(config::Snapshot),
        Hosted(hosted::Applied),
    }
    let mut undo = Vec::new();
    let mut replacements = Vec::new();
    let apply_result = (|| -> Result<()> {
        for target in &targets {
            replacements.push(skill::begin_install(&target.path)?);
        }
        if let Some((registration, _)) = &changes.local {
            for harness in &registrable {
                undo.push(Undo::Local(config::snapshot(*harness, environment)?));
                config::install(*harness, environment, registration)?;
            }
        }
        for change in &changes.hosted {
            if change.replaces_local {
                undo.push(Undo::Local(config::snapshot(change.harness, environment)?));
                config::uninstall(change.harness, environment)?;
            }
            undo.push(Undo::Hosted(change.apply(environment)?));
        }
        Ok(())
    })();
    if let Err(error) = apply_result {
        let mut rollback_errors = Vec::new();
        for step in undo.iter().rev() {
            let result = match step {
                Undo::Local(snapshot) => config::restore(snapshot, environment),
                Undo::Hosted(applied) => hosted::undo(applied, environment),
            };
            if let Err(rollback_error) = result {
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
    if let Some((registration, _)) = &changes.local {
        for harness in &registrable {
            println!(
                "{} {verb} {} MCP registration ({})",
                ok_status(),
                harness.label(),
                registration.label()
            );
        }
    }
    for change in &changes.hosted {
        if change.replaces_local {
            println!(
                "{} Removed {} local MCP registration",
                ok_status(),
                change.harness.label()
            );
        }
        println!("{} {verb} {}", ok_status(), change.label());
    }
    for (harness, detail) in &skipped {
        println!(
            "{} Skipped {} MCP registration: {detail}.",
            warning_status(),
            harness.label(),
        );
    }
    for label in &changes.current {
        println!("{} {label} is current", ok_status());
    }
    hosted::print_manual_setup(&changes.manual, changes.manual_url.as_deref());

    let mut configured = registrable.clone();
    configured.extend(changes.hosted.iter().map(|change| change.harness));
    configured.sort();
    configured.dedup();
    if configured.is_empty() {
        println!(
            "{verb} the Sift agent skill for: {}; no MCP registrations were made.",
            target_label(&environment.harnesses)
        );
    } else {
        println!(
            "{verb} the Sift agent bundle for: {}.",
            harness_labels(&configured)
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
        }
    }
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
