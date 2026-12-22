//! Reads and writes hosted MCP entries in Claude Code and Codex.
//!
//! Claude Code entries are read from its user config file but written through
//! `claude mcp`, because Claude Code rewrites that file while it runs. Codex
//! entries are edited in `config.toml` directly, because `codex mcp add` cannot
//! set a header helper and `codex mcp get` redacts it.
//!
//! Every write and rollback rereads the entry first and refuses to change one
//! that sift-cli did not write, or that changed since sift-cli wrote it.

use std::{fs, path::Path};

use anyhow::{Result, anyhow, bail};
use serde_json::{Map, Value, json};

use super::HostedEntry;
use crate::cmd::{
    agent::{
        Environment, Harness,
        config::{SystemRunner, os_args, run_checked},
        files,
    },
    config::load_config_text,
};

/// A `sift-*` entry, or a `sift` entry with a URL. A `sift` entry without one
/// is the local server, which `config` manages. `entry` is None when sift-cli
/// did not write it.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(in crate::cmd::agent) struct Found {
    pub(in crate::cmd::agent) name: String,
    pub(in crate::cmd::agent) url: Option<String>,
    pub(in crate::cmd::agent) helper_command: Option<String>,
    pub(in crate::cmd::agent) entry: Option<HostedEntry>,
}

/// One applied write or removal, for rollback. Entries are compared as JSON.
#[derive(Debug)]
pub(in crate::cmd::agent) struct Applied {
    harness: Harness,
    name: String,
    previous: Option<Value>,
    written: Option<Value>,
}

pub(in crate::cmd::agent) fn supports(harness: Harness) -> bool {
    matches!(harness, Harness::Claude | Harness::Codex)
}

pub(in crate::cmd::agent) fn list(
    harness: Harness,
    environment: &Environment,
) -> Result<Vec<Found>> {
    Ok(servers(harness, environment)?
        .into_iter()
        .filter_map(|(name, server)| found(harness, name, &server))
        .collect())
}

/// Adds or replaces the entry named `name`.
pub(in crate::cmd::agent) fn write(
    harness: Harness,
    environment: &Environment,
    name: &str,
    url: &str,
    helper_command: &str,
) -> Result<Applied> {
    let previous = owned_entry(harness, environment, name)?;
    let written = match harness {
        Harness::Claude => json!({ "type": "http", "url": url, "headersHelper": helper_command }),
        Harness::Codex => json!({ "url": url, "http_headers_helper": helper_command }),
        _ => bail!("{} cannot run a header helper", harness.label()),
    };
    set(
        harness,
        environment,
        name,
        previous.as_ref(),
        Some(&written),
    )?;
    Ok(Applied {
        harness,
        name: name.to_string(),
        previous,
        written: Some(written),
    })
}

pub(in crate::cmd::agent) fn remove(
    harness: Harness,
    environment: &Environment,
    name: &str,
) -> Result<Applied> {
    let previous = owned_entry(harness, environment, name)?;
    set(harness, environment, name, previous.as_ref(), None)?;
    Ok(Applied {
        harness,
        name: name.to_string(),
        previous,
        written: None,
    })
}

/// Puts back the entry an `Applied` replaced, unless something else has
/// changed it since.
pub(in crate::cmd::agent) fn undo(applied: &Applied, environment: &Environment) -> Result<()> {
    let current = servers(applied.harness, environment)?.remove(&applied.name);
    if current != applied.written {
        bail!(
            "{} MCP entry `{}` changed after sift-cli wrote it, so it was left as it is",
            applied.harness.label(),
            applied.name
        );
    }
    set(
        applied.harness,
        environment,
        &applied.name,
        current.as_ref(),
        applied.previous.as_ref(),
    )
}

/// The current entry `name`, if sift-cli wrote it. Fails for an entry that
/// sift-cli did not write.
fn owned_entry(harness: Harness, environment: &Environment, name: &str) -> Result<Option<Value>> {
    let Some(server) = servers(harness, environment)?.remove(name) else {
        return Ok(None);
    };
    match found(harness, name.to_string(), &server) {
        Some(Found { entry: Some(_), .. }) => Ok(Some(server)),
        _ => bail!(
            "{} has a `{name}` MCP entry that sift-cli did not write",
            harness.label()
        ),
    }
}

/// Replaces `current` with `next` in the client's config.
fn set(
    harness: Harness,
    environment: &Environment,
    name: &str,
    current: Option<&Value>,
    next: Option<&Value>,
) -> Result<()> {
    match harness {
        Harness::Claude => {
            if current.is_some() {
                claude_remove(name)?;
            }
            let Some(next) = next else {
                return Ok(());
            };
            if let Err(error) = claude_add(name, next) {
                // Put back what `claude mcp remove` deleted.
                if let Some(current) = current {
                    claude_add(name, current).map_err(|restore| {
                        anyhow!("{error:#}; restoring `{name}` also failed: {restore:#}")
                    })?;
                }
                return Err(error);
            }
            Ok(())
        }
        Harness::Codex => edit_codex(&environment.codex_config, |servers| {
            match next {
                Some(next) => {
                    servers.insert(name, toml_item(next)?);
                }
                None => {
                    servers.remove(name);
                }
            }
            Ok(())
        }),
        _ => Ok(()),
    }
}

fn found(harness: Harness, name: String, server: &Value) -> Option<Found> {
    if !(name == "sift" || name.starts_with("sift-")) {
        return None;
    }
    let url = server
        .get("url")
        .and_then(Value::as_str)
        .map(str::to_string);
    if name == "sift" && url.is_none() {
        return None;
    }
    let (helper_key, owned_shape) = match harness {
        Harness::Claude => (
            "headersHelper",
            server.get("type").and_then(Value::as_str) == Some("http")
                && only_keys(server, &["type", "url", "headersHelper"]),
        ),
        Harness::Codex => (
            "http_headers_helper",
            only_keys(server, &["url", "http_headers_helper"]),
        ),
        _ => return None,
    };
    let helper_command = server
        .get(helper_key)
        .and_then(Value::as_str)
        .map(str::to_string);
    let entry = match (&url, &helper_command) {
        (Some(url), Some(helper)) if owned_shape => HostedEntry::parse(&name, url, helper),
        _ => None,
    };
    Some(Found {
        name,
        url,
        helper_command,
        entry,
    })
}

fn only_keys(server: &Value, allowed: &[&str]) -> bool {
    server
        .as_object()
        .is_some_and(|server| server.keys().all(|key| allowed.contains(&key.as_str())))
}

/// The client's MCP servers as JSON. Empty when the config does not exist.
fn servers(harness: Harness, environment: &Environment) -> Result<Map<String, Value>> {
    let (path, key) = match harness {
        Harness::Claude => (&environment.claude_config, "mcpServers"),
        Harness::Codex => (&environment.codex_config, "mcp_servers"),
        _ => return Ok(Map::new()),
    };
    let Some(text) = load_config_text(path)?.filter(|text| !text.trim().is_empty()) else {
        return Ok(Map::new());
    };
    let mut config: Value = match harness {
        Harness::Claude => serde_json::from_str(&text)
            .map_err(|_| anyhow!("{} is not valid JSON", path.display()))?,
        _ => {
            let table: toml::Table = text
                .parse()
                .map_err(|_| anyhow!("{} is not valid TOML", path.display()))?;
            serde_json::to_value(table)?
        }
    };
    Ok(match config.get_mut(key).map(Value::take) {
        Some(Value::Object(servers)) => servers,
        _ => Map::new(),
    })
}

fn toml_item(value: &Value) -> Result<toml_edit::Item> {
    let table: toml::Table = serde_json::from_value(value.clone())?;
    let document: toml_edit::DocumentMut = toml::to_string(&table)?.parse()?;
    Ok(toml_edit::Item::Table(document.as_table().clone()))
}

fn edit_codex(path: &Path, edit: impl FnOnce(&mut toml_edit::Table) -> Result<()>) -> Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        bail!(
            "{} is a symbolic link, which sift-cli does not edit. Replace the link with the file \
             it points to, then try again.",
            path.display()
        );
    }
    let contents = load_config_text(path)?.unwrap_or_default();
    let mut document: toml_edit::DocumentMut = contents
        .parse()
        .map_err(|_| anyhow!("{} is not valid TOML", path.display()))?;
    let servers = document
        .entry("mcp_servers")
        .or_insert_with(|| {
            let mut table = toml_edit::Table::new();
            table.set_implicit(true);
            toml_edit::Item::Table(table)
        })
        .as_table_mut()
        .ok_or_else(|| anyhow!("`mcp_servers` in {} is not a table", path.display()))?;
    edit(servers)?;
    files::write_atomic(path, document.to_string().as_bytes())
}

fn claude_add(name: &str, entry: &Value) -> Result<()> {
    run_checked(
        &SystemRunner,
        "claude",
        &os_args([
            "mcp",
            "add-json",
            "--scope",
            "user",
            name,
            &entry.to_string(),
        ]),
        "add the Claude Code hosted MCP entry",
    )
}

fn claude_remove(name: &str) -> Result<()> {
    run_checked(
        &SystemRunner,
        "claude",
        &os_args(["mcp", "remove", name, "--scope", "user"]),
        "remove the Claude Code hosted MCP entry",
    )
}
