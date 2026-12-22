//! Reads and writes hosted MCP entries in Claude Code and Codex.
//!
//! Claude Code entries are read from its user config file but written through
//! `claude mcp`, because Claude Code rewrites that file while it runs. Codex
//! entries are edited in `config.toml` directly, because `codex mcp add` cannot
//! set a header helper and `codex mcp get` redacts it.

use std::{fs, io::ErrorKind, path::Path};

use anyhow::{Context as _, Result, anyhow, bail};
use serde_json::{Value, json};

use super::HostedEntry;
use crate::cmd::{
    agent::{
        Environment, Harness,
        config::{SystemRunner, load_json, os_args, run_checked},
        files,
    },
    config::{load_config, load_config_text},
};

/// A `sift` or `sift-*` entry with a URL. `entry` is None when sift-cli did not
/// write it.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(in crate::cmd::agent) struct Found {
    pub(in crate::cmd::agent) name: String,
    pub(in crate::cmd::agent) url: String,
    pub(in crate::cmd::agent) helper_command: Option<String>,
    pub(in crate::cmd::agent) entry: Option<HostedEntry>,
}

/// The state of one entry before a change, for rollback.
#[derive(Debug)]
pub(in crate::cmd::agent) enum Snapshot {
    Claude {
        name: String,
        previous: Option<Value>,
    },
    Codex {
        contents: Option<Vec<u8>>,
    },
}

pub(in crate::cmd::agent) fn supports(harness: Harness) -> bool {
    matches!(harness, Harness::Claude | Harness::Codex)
}

fn is_sift_name(name: &str) -> bool {
    name == "sift" || name.starts_with("sift-")
}

pub(in crate::cmd::agent) fn list(
    harness: Harness,
    environment: &Environment,
) -> Result<Vec<Found>> {
    match harness {
        Harness::Claude => list_claude(&environment.claude_config),
        Harness::Codex => list_codex(&environment.codex_config),
        _ => Ok(Vec::new()),
    }
}

pub(in crate::cmd::agent) fn snapshot(
    harness: Harness,
    environment: &Environment,
    name: &str,
) -> Result<Snapshot> {
    match harness {
        Harness::Claude => Ok(Snapshot::Claude {
            name: name.to_string(),
            previous: claude_servers(&environment.claude_config)?
                .and_then(|mut servers| servers.remove(name)),
        }),
        Harness::Codex => Ok(Snapshot::Codex {
            contents: load_config_text(&environment.codex_config)?.map(String::into_bytes),
        }),
        _ => bail!("{} has no hosted MCP entries", harness.label()),
    }
}

pub(in crate::cmd::agent) fn restore(snapshot: &Snapshot, environment: &Environment) -> Result<()> {
    match snapshot {
        Snapshot::Claude { name, previous } => {
            if claude_servers(&environment.claude_config)?.is_some_and(|s| s.contains_key(name)) {
                claude_remove(name)?;
            }
            match previous {
                Some(previous) => claude_add(name, previous),
                None => Ok(()),
            }
        }
        Snapshot::Codex { contents } => match contents {
            Some(contents) => files::write_atomic(&environment.codex_config, contents),
            None => match fs::remove_file(&environment.codex_config) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    Err(error).with_context(|| {
                        format!("failed to remove {}", environment.codex_config.display())
                    })
                }
                _ => Ok(()),
            },
        },
    }
}

impl Snapshot {
    /// Whether the entry existed when the snapshot was taken.
    pub(in crate::cmd::agent) fn existed(&self) -> bool {
        match self {
            Self::Claude { previous, .. } => previous.is_some(),
            Self::Codex { .. } => true,
        }
    }
}

/// Adds the entry named `name`, or replaces it when `exists` is set.
pub(in crate::cmd::agent) fn write(
    harness: Harness,
    environment: &Environment,
    name: &str,
    url: &str,
    helper_command: &str,
    exists: bool,
) -> Result<()> {
    match harness {
        Harness::Claude => {
            if exists {
                claude_remove(name)?;
            }
            claude_add(
                name,
                &json!({ "type": "http", "url": url, "headersHelper": helper_command }),
            )
        }
        Harness::Codex => edit_codex(&environment.codex_config, |servers| {
            let table = servers
                .entry(name)
                .or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()))
                .as_table_like_mut()
                .ok_or_else(|| anyhow!("`mcp_servers.{name}` is not a table"))?;
            table.insert("url", toml_edit::value(url));
            table.insert("http_headers_helper", toml_edit::value(helper_command));
            Ok(())
        }),
        _ => bail!("{} cannot run a header helper", harness.label()),
    }
}

pub(in crate::cmd::agent) fn remove(
    harness: Harness,
    environment: &Environment,
    name: &str,
) -> Result<()> {
    match harness {
        Harness::Claude => claude_remove(name),
        Harness::Codex => edit_codex(&environment.codex_config, |servers| {
            servers.remove(name);
            Ok(())
        }),
        _ => Ok(()),
    }
}

fn list_claude(path: &Path) -> Result<Vec<Found>> {
    let Some(servers) = claude_servers(path)? else {
        return Ok(Vec::new());
    };
    Ok(servers
        .into_iter()
        .filter(|(name, _)| is_sift_name(name))
        .filter_map(|(name, server)| {
            let url = server.get("url")?.as_str()?.to_string();
            let helper_command = server
                .get("headersHelper")
                .and_then(Value::as_str)
                .map(str::to_string);
            let entry = helper_command
                .as_deref()
                .filter(|_| server.get("type").and_then(Value::as_str) == Some("http"))
                .filter(|_| server.get("headers").is_none_or(empty_object))
                .and_then(|helper| HostedEntry::parse(&url, helper));
            Some(Found {
                name,
                url,
                helper_command,
                entry,
            })
        })
        .collect())
}

fn list_codex(path: &Path) -> Result<Vec<Found>> {
    let Some(config) = load_config(path)? else {
        return Ok(Vec::new());
    };
    let Some(servers) = config.get("mcp_servers").and_then(toml::Value::as_table) else {
        return Ok(Vec::new());
    };
    Ok(servers
        .iter()
        .filter(|(name, _)| is_sift_name(name))
        .filter_map(|(name, server)| {
            let server = server.as_table()?;
            let url = server.get("url")?.as_str()?.to_string();
            let static_auth = ["bearer_token_env_var", "http_headers", "env_http_headers"]
                .iter()
                .any(|key| server.contains_key(*key));
            let helper_command = server
                .get("http_headers_helper")
                .and_then(toml::Value::as_str)
                .map(str::to_string);
            let entry = helper_command
                .as_deref()
                .filter(|_| !static_auth)
                .and_then(|helper| HostedEntry::parse(&url, helper));
            Some(Found {
                name: name.clone(),
                url,
                helper_command,
                entry,
            })
        })
        .collect())
}

fn empty_object(value: &Value) -> bool {
    value.as_object().is_some_and(serde_json::Map::is_empty)
}

/// The user-scope `mcpServers` of Claude Code. None when the file or key is
/// missing.
fn claude_servers(path: &Path) -> Result<Option<serde_json::Map<String, Value>>> {
    Ok(
        match load_json(path)?.and_then(|mut config| config.remove("mcpServers")) {
            Some(Value::Object(servers)) => Some(servers),
            _ => None,
        },
    )
}

fn edit_codex(path: &Path, edit: impl FnOnce(&mut toml_edit::Table) -> Result<()>) -> Result<()> {
    let contents = load_config_text(path)?.unwrap_or_default();
    let mut document: toml_edit::DocumentMut = contents
        .parse()
        .with_context(|| format!("failed to parse {}", path.display()))?;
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
