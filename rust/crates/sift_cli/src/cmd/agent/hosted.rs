//! Hosted Sift MCP entries: one native HTTP entry per profile in each client.
//!
//! The client connects to hosted MCP directly. Its header helper runs
//! `sift-cli agent auth-headers`, which reads the API key from the profile, so
//! the key is never stored in the client's configuration or environment.

use std::path::Path;

use anyhow::{Result, anyhow, bail};

use super::{
    Environment, Harness, Profile,
    config::{is_sift_cli, valid_profile},
};
use crate::cmd::Context;

mod store;
#[cfg(test)]
mod tests;

pub(super) use store::{Applied, Found, supports, undo};

const READ_ONLY_QUERY: &str = "read-only=true";

/// Error for a create-only request on hosted MCP, which has no create-only level.
pub(super) const NO_HOSTED_CREATE: &str = "Hosted Sift MCP cannot limit a connection to \
     creates. Use `--allow-write` to allow every action that the API key's permissions \
     allow, or `--read-only`.";

/// Every `sift-*` entry, and every `sift` entry with a URL, in the detected
/// Claude Code and Codex configs.
pub(super) struct Inventory {
    found: Vec<(Harness, Found)>,
    unreadable: Vec<(Harness, String)>,
}

impl Inventory {
    /// Reads every client's config. A config that cannot be read is reported
    /// by `print_warnings` and treated as having no hosted entries.
    pub(super) fn load(environment: &Environment) -> Self {
        let mut found = Vec::new();
        let mut unreadable = Vec::new();
        for harness in &environment.harnesses {
            match store::list(*harness, environment) {
                Ok(entries) => found.extend(entries.into_iter().map(|entry| (*harness, entry))),
                Err(error) => unreadable.push((*harness, format!("{error:#}"))),
            }
        }
        Self { found, unreadable }
    }

    pub(super) fn print_warnings(&self) {
        for (harness, error) in &self.unreadable {
            println!(
                "{} Could not read the {} config, so its hosted MCP entries were not checked: \
                 {error}",
                super::warning_status(),
                harness.label()
            );
        }
    }

    pub(super) fn is_unreadable(&self, harness: Harness) -> bool {
        self.unreadable.iter().any(|(h, _)| *h == harness)
    }

    /// Clients with at least one entry that sift-cli wrote.
    pub(super) fn hosted_harnesses(&self) -> Vec<Harness> {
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

    /// Clients whose `sift` entry, if any, is the local server. A hosted `sift`
    /// entry takes that name, so those clients have no local entry.
    pub(super) fn local_harnesses(&self, environment: &Environment) -> Vec<Harness> {
        environment
            .harnesses
            .iter()
            .filter(|harness| self.get(**harness, "sift").is_none())
            .copied()
            .collect()
    }

    pub(super) fn has_hosted(&self, harness: Harness, profile: &Profile) -> bool {
        self.managed()
            .any(|(h, _, entry)| h == harness && entry.profile == *profile)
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
                found.url.as_deref() == Some(url.as_str())
                    && found.helper_command.as_deref()
                        == entry
                            .helper_command(&environment.current_exe, url)
                            .ok()
                            .as_deref()
            }
            Action::Remove => false,
        }
    }

    pub(super) fn apply(&self, environment: &Environment) -> Result<Applied> {
        match &self.action {
            Action::Write { entry, url } => store::write(
                self.harness,
                environment,
                &self.name,
                url,
                &entry.helper_command(&environment.current_exe, url)?,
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
    /// binary, and the entry's `url`. Clients run it through `sh` or `cmd`.
    /// The command passes the URL without its query, so `auth-headers` refuses
    /// to send the key once the profile points somewhere else.
    pub(super) fn helper_command(&self, sift_cli: &Path, url: &str) -> Result<String> {
        let sift_cli = sift_cli.to_string_lossy();
        // `sh` reads backslashes as escapes; Windows accepts forward slashes.
        let sift_cli = if cfg!(windows) {
            sift_cli.replace('\\', "/")
        } else {
            sift_cli.into_owned()
        };
        let mut command = shell_word(&sift_cli)?;
        if let Profile::Named(profile) = &self.profile {
            command.push_str(" --profile ");
            command.push_str(profile);
        }
        command.push_str(" agent auth-headers --endpoint ");
        command.push_str(&shell_word(without_query(url))?);
        Ok(command)
    }

    /// Reads back the entry named `name` from its URL and helper command. None
    /// when sift-cli did not write it under that name.
    pub(super) fn parse(name: &str, url: &str, helper_command: &str) -> Option<Self> {
        let allow_write = allow_write_from_url(url)?;
        let words = shell_words(helper_command)?;
        let (command, args) = words.split_first()?;
        if !is_sift_cli(command) {
            return None;
        }
        let (profile, rest) = match args {
            [flag, profile, rest @ ..] if flag == "--profile" && valid_profile_name(profile) => {
                (Profile::Named(profile.clone()), rest)
            }
            rest => (Profile::Default, rest),
        };
        let [agent, auth, flag, endpoint] = rest else {
            return None;
        };
        let entry = Self {
            profile,
            allow_write,
        };
        (agent == "agent"
            && auth == "auth-headers"
            && flag == "--endpoint"
            && endpoint == without_query(url)
            && entry.server_name() == name)
            .then_some(entry)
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

/// The hosted MCP URL under `rest_uri`. Fails when `rest_uri` is not an HTTP
/// URL, holds credentials, or has a query or fragment. Errors never repeat
/// `rest_uri`, which may hold credentials.
fn endpoint(rest_uri: &str, allow_write: bool) -> Result<String> {
    let mut url = reqwest::Url::parse(rest_uri)
        .map_err(|_| anyhow!("the profile's rest_uri is not a valid URL"))?;
    if !matches!(url.scheme(), "http" | "https") {
        bail!("the profile's rest_uri must be an http or https URL");
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("the profile's rest_uri must not contain a user name or password");
    }
    if url.query().is_some() || url.fragment().is_some() {
        bail!("the profile's rest_uri must not have a query or fragment");
    }
    url.path_segments_mut()
        .map_err(|()| anyhow!("the profile's rest_uri is not an HTTP URL"))?
        .pop_if_empty()
        .push("mcp");
    if !allow_write {
        url.set_query(Some(READ_ONLY_QUERY));
    }
    Ok(url.into())
}

fn without_query(url: &str) -> &str {
    url.split_once('?').map_or(url, |(base, _)| base)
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
///
/// Fails without printing the key when `expected_endpoint`, the URL the client
/// connects to, is not the profile's hosted MCP URL.
pub fn auth_headers(ctx: &Context, expected_endpoint: &str) -> Result<()> {
    if endpoint(&ctx.rest_uri, true)? != expected_endpoint {
        bail!(
            "This hosted MCP entry connects to {expected_endpoint}, which is not the profile's \
             rest_uri, so the API key was not sent. Run `sift-cli agent update` to update the \
             entry."
        );
    }
    let headers = serde_json::json!({ "Authorization": format!("Bearer {}", ctx.api_key) });
    println!("{headers}");
    Ok(())
}

/// Characters that mean the same in `sh` and `cmd` without quotes.
fn plain_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "/._-+:@".contains(c)
}

/// `value` as one word for both `sh` and `cmd`: bare, or in double quotes.
/// Fails for characters that either shell expands inside double quotes.
fn shell_word(value: &str) -> Result<String> {
    if !value.is_empty() && value.chars().all(plain_char) {
        return Ok(value.to_string());
    }
    if let Some(c) = value
        .chars()
        .find(|c| "\"$`\\%!^".contains(*c) || c.is_control())
    {
        bail!("`{value}` contains `{c}`, which a header helper command cannot quote safely");
    }
    Ok(format!("\"{value}\""))
}

/// Splits a command made of bare and double-quoted words, the forms that
/// `shell_word` writes. None for any other shell syntax.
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
            '"' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '"' => break,
                        c if "$`\\%!^".contains(c) || c.is_control() => return None,
                        c => word.push(c),
                    }
                }
            }
            c if plain_char(c) => {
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
