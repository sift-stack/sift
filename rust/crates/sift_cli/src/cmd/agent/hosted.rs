//! Hosted Sift MCP entries: one native HTTP entry per profile in each client.
//!
//! The client connects to hosted MCP directly. Its header helper runs
//! `sift-cli agent auth-headers`, which reads the API key from the profile, so
//! the key is never stored in the client's configuration or environment.

use std::path::Path;

use anyhow::{Context as _, Result, anyhow, bail};

use super::{
    Environment, Harness, Profile,
    config::{is_sift_cli, valid_profile},
};
use crate::cmd::Context;

mod store;
#[cfg(test)]
mod tests;

pub(super) use store::{Found, Snapshot, restore, snapshot, supports};

const READ_ONLY_QUERY: &str = "read-only=true";

/// Error for a create-only request on hosted MCP, which has no create-only level.
pub(super) const NO_HOSTED_CREATE: &str = "Hosted Sift MCP cannot limit a connection to \
     creates. Use `--allow-write` to allow every action that the API key's permissions \
     allow, or `--read-only`.";

/// Every `sift` and `sift-*` HTTP entry in the detected Claude Code and Codex
/// configs.
pub(super) struct Inventory {
    found: Vec<(Harness, Found)>,
}

impl Inventory {
    pub(super) fn load(environment: &Environment) -> Result<Self> {
        let mut found = Vec::new();
        for harness in &environment.harnesses {
            for entry in store::list(*harness, environment)? {
                found.push((*harness, entry));
            }
        }
        Ok(Self { found })
    }

    /// Clients with at least one entry that sift-cli wrote. The local server
    /// code leaves these clients alone.
    pub(super) fn harnesses(&self) -> Vec<Harness> {
        let mut harnesses = self
            .managed()
            .map(|(harness, _, _)| harness)
            .collect::<Vec<_>>();
        harnesses.dedup();
        harnesses
    }

    pub(super) fn managed(&self) -> impl Iterator<Item = (Harness, &Found, &HostedEntry)> {
        self.found
            .iter()
            .filter_map(|(harness, found)| Some((*harness, found, found.entry.as_ref()?)))
    }

    /// The detected clients without hosted entries, which keep the local server.
    pub(super) fn local_harnesses(&self, environment: &Environment) -> Vec<Harness> {
        let hosted = self.harnesses();
        environment
            .harnesses
            .iter()
            .filter(|harness| !hosted.contains(harness))
            .copied()
            .collect()
    }

    /// An error when `name` is an entry that sift-cli did not write, which a
    /// write must not replace.
    pub(super) fn foreign_entry(&self, harness: Harness, name: &str) -> Option<String> {
        self.get(harness, name)
            .filter(|found| found.entry.is_none())
            .map(|_| {
                format!(
                    "{} has a `{name}` MCP entry that sift-cli did not write",
                    harness.label()
                )
            })
    }

    pub(super) fn get(&self, harness: Harness, name: &str) -> Option<&Found> {
        self.found
            .iter()
            .find(|(h, found)| *h == harness && found.name == name)
            .map(|(_, found)| found)
    }
}

#[derive(Debug)]
pub(super) enum Action {
    Write { entry: HostedEntry, url: String },
    Remove,
}

/// One hosted entry to add, replace or remove.
#[derive(Debug)]
pub(super) struct Change {
    pub(super) harness: Harness,
    pub(super) name: String,
    pub(super) action: Action,
    /// Remove the client's local `sift` entry first.
    pub(super) replaces_local: bool,
}

impl Change {
    /// Writes `entry` with the URL built from its profile's `rest_uri`.
    pub(super) fn write(harness: Harness, entry: HostedEntry) -> Result<Self> {
        Ok(Self {
            harness,
            name: entry.server_name(),
            action: Action::Write {
                url: entry.profile_url()?,
                entry,
            },
            replaces_local: false,
        })
    }

    pub(super) fn remove(harness: Harness, name: String) -> Self {
        Self {
            harness,
            name,
            action: Action::Remove,
            replaces_local: false,
        }
    }

    /// Whether `found` already matches this write.
    pub(super) fn is_current(&self, found: &Found, environment: &Environment) -> bool {
        match &self.action {
            Action::Write { entry, url } => {
                found.url == *url
                    && found.helper_command.as_deref()
                        == Some(entry.helper_command(&environment.current_exe).as_str())
            }
            Action::Remove => false,
        }
    }

    /// `exists` says whether the entry is already in the client's config.
    pub(super) fn apply(&self, environment: &Environment, exists: bool) -> Result<()> {
        match &self.action {
            Action::Write { entry, url } => store::write(
                self.harness,
                environment,
                &self.name,
                url,
                &entry.helper_command(&environment.current_exe),
                exists,
            ),
            Action::Remove => store::remove(self.harness, environment, &self.name),
        }
    }

    pub(super) fn label(&self) -> String {
        match &self.action {
            Action::Write { entry, .. } => format!(
                "{} hosted MCP `{}` ({}, {})",
                self.harness.label(),
                self.name,
                entry.access_label(),
                entry.profile.label()
            ),
            Action::Remove => format!("{} hosted MCP `{}`", self.harness.label(), self.name),
        }
    }
}

/// Fails for a profile name that hosted entries cannot use.
pub(super) fn check_profile(profile: &Profile) -> Result<()> {
    if let Profile::Named(name) = profile
        && !valid_profile_name(name)
    {
        bail!(
            "Hosted MCP entries need a profile name made of letters, digits, `-` and `_`. \
             Rename profile '{name}' in sift.toml to use it with hosted MCP."
        );
    }
    Ok(())
}

/// Why the client's hosted entries cannot be changed now, if they cannot.
pub(super) fn unavailable(environment: &Environment, harness: Harness) -> Option<String> {
    (harness == Harness::Claude && !environment.command_available("claude"))
        .then(|| "`claude` is not available on PATH".to_string())
}

/// Tells the user how to connect clients that cannot run a header helper.
pub(super) fn print_manual_setup(harnesses: &[Harness], url: Option<&str>) {
    if harnesses.is_empty() {
        return;
    }
    println!(
        "{} {} cannot read the API key from a sift.toml profile, so hosted Sift MCP was not \
         set up there. To connect one by hand, add an HTTP MCP server for {} with the header \
         `Authorization: Bearer <API key>`, and use the client's environment variable syntax to \
         keep the key out of its config.",
        super::warning_status(),
        super::harness_labels(harnesses),
        url.unwrap_or("`<rest_uri>/mcp`"),
    );
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) struct HostedEntry {
    pub(super) profile: Profile,
    pub(super) allow_write: bool,
}

impl HostedEntry {
    pub(super) fn access_label(&self) -> &'static str {
        if self.allow_write {
            "write access"
        } else {
            "read-only"
        }
    }

    /// `sift` for the default profile, otherwise `sift-<profile>`.
    pub(super) fn server_name(&self) -> String {
        match &self.profile {
            Profile::Default => "sift".to_string(),
            Profile::Named(profile) => format!("sift-{profile}"),
        }
    }

    fn url(&self, rest_uri: &str) -> Result<String> {
        endpoint(rest_uri, self.allow_write)
    }

    /// The URL under the profile's `rest_uri`. Loads the whole profile, so a
    /// profile without an API key fails here too.
    pub(super) fn profile_url(&self) -> Result<String> {
        let ctx = Context::new(self.profile.config_name().map(str::to_string), false)?;
        self.url(&ctx.rest_uri)
    }

    /// The header helper command for `sift_cli`, the absolute path of this
    /// binary. Clients run it through a shell.
    pub(super) fn helper_command(&self, sift_cli: &Path) -> String {
        let mut command = shell_quote(&sift_cli.to_string_lossy());
        if let Profile::Named(profile) = &self.profile {
            command.push_str(" --profile ");
            command.push_str(profile);
        }
        command.push_str(" agent auth-headers");
        command
    }

    /// Reads an entry back from its URL and helper command. None when either
    /// was not written by [`HostedEntry`].
    pub(super) fn parse(url: &str, helper_command: &str) -> Option<Self> {
        let allow_write = allow_write_from_url(url)?;
        let words = shell_words(helper_command)?;
        let (command, args) = words.split_first()?;
        if !is_sift_cli(command) {
            return None;
        }
        let profile = match args {
            [agent, auth] if agent == "agent" && auth == "auth-headers" => Profile::Default,
            [flag, profile, agent, auth]
                if flag == "--profile"
                    && valid_profile_name(profile)
                    && agent == "agent"
                    && auth == "auth-headers" =>
            {
                Profile::Named(profile.clone())
            }
            _ => return None,
        };
        Some(Self {
            profile,
            allow_write,
        })
    }
}

/// Profile names that are safe in a server name, a TOML key and a shell
/// command without quoting.
fn valid_profile_name(profile: &str) -> bool {
    valid_profile(profile)
        && profile
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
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
        url.set_query(Some(READ_ONLY_QUERY));
    }
    Ok(url.into())
}

/// Whether an entry URL allows writes. None for a URL that `endpoint` does not
/// produce.
fn allow_write_from_url(url: &str) -> Option<bool> {
    let url = reqwest::Url::parse(url).ok()?;
    if url.fragment().is_some() || url.path_segments()?.next_back() != Some("mcp") {
        return None;
    }
    match url.query() {
        None => Some(true),
        Some(READ_ONLY_QUERY) => Some(false),
        Some(_) => None,
    }
}

/// Prints the profile's `Authorization` header as a JSON object, the format
/// that MCP client header helpers read from stdout.
pub fn auth_headers(ctx: &Context) -> Result<()> {
    let headers = serde_json::json!({ "Authorization": format!("Bearer {}", ctx.api_key) });
    println!("{headers}");
    Ok(())
}

/// Quotes `value` for a POSIX shell when it has characters a shell would
/// interpret.
fn shell_quote(value: &str) -> String {
    let plain = !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-+:@%,=".contains(c));
    if plain {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', r"'\''"))
    }
}

/// Splits a command made of plain and single-quoted words, the forms that
/// `shell_quote` writes. None for any other shell syntax.
fn shell_words(command: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' if in_word => {
                words.push(std::mem::take(&mut word));
                in_word = false;
            }
            ' ' => {}
            '\'' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => word.push(c),
                    }
                }
            }
            '\\' => {
                in_word = true;
                word.push(chars.next()?);
            }
            c if c.is_ascii_alphanumeric() || "/._-+:@%,=".contains(c) || !c.is_ascii() => {
                in_word = true;
                word.push(c);
            }
            _ => return None,
        }
    }
    if in_word {
        words.push(word);
    }
    Some(words)
}
