use std::{
    io::{self, IsTerminal},
    process::ExitCode,
};

use anyhow::{Context as _, Error, Result};
use semver::Version;
use sift_rs::{Credentials, SiftChannelBuilder};
use tokio::sync::watch;
use tracing_subscriber::EnvFilter;

use crate::cli::McpArgs;
use crate::cmd::{Context, version};
use crate::util::tty::Output;

pub mod remote;

pub async fn report_startup_error(error: Error) -> Result<ExitCode> {
    let message = format!("{error:#}");
    Output::new().line(&message).eprint();
    if io::stdin().is_terminal() {
        return Ok(ExitCode::FAILURE);
    }
    sift_mcp::report_startup_error(message).await?;
    Ok(ExitCode::FAILURE)
}

/// stdout carries the MCP protocol, so every diagnostic goes to stderr,
/// which MCP clients capture in their logs. Without a subscriber the
/// server runs silent and an unexpected death leaves no evidence behind.
fn init_tracing() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
}

pub async fn run(ctx: Context, args: McpArgs, app_uri: String) -> Result<ExitCode> {
    init_tracing();

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        uri = %ctx.grpc_uri,
        "starting Sift MCP server"
    );

    let update_check = wait_for_initial_update_check(select_update_check(
        args.disable_update_check,
        start_update_check,
    ))
    .await;
    let cli_version = env!("CARGO_PKG_VERSION").to_string();
    let client_event_config = select_client_event_config(args.disable_nonessential_traffic, || {
        sift_mcp::ClientEventConfig::new(ctx.rest_uri.clone(), ctx.api_key.clone())
    });
    if client_event_config.is_none() {
        tracing::info!("non-essential traffic is disabled");
    }
    let client_name = if args.chat {
        sift_mcp::ClientName::Chat
    } else {
        sift_mcp::ClientName::SiftMcp
    };
    let feature_flags =
        sift_mcp::FeatureFlags::fetch(&ctx.rest_uri, &ctx.api_key, client_name, &cli_version)
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(
                    error = format!("{error:#}"),
                    "failed to fetch feature flags; flag-gated tools are disabled"
                );
                sift_mcp::FeatureFlags::default()
            });

    let rest_config = sift_mcp::RestConfig::new(ctx.rest_uri.clone(), ctx.api_key.clone());
    let credentials = Credentials::Config {
        uri: ctx.grpc_uri,
        apikey: ctx.api_key,
    };
    let use_tls = !ctx.disable_tls;
    let server = async {
        let channel = SiftChannelBuilder::new(credentials)
            .use_tls(use_tls)
            .user_agent(sift_mcp::grpc_user_agent(client_name))
            .build()
            .context("failed to build gRPC channel to connect to Sift")?;
        sift_mcp::run_with_client_events(
            sift_mcp::grpc_channel(channel),
            app_uri,
            args.allow_create,
            args.allow_destructive,
            cli_version,
            update_check,
            client_event_config,
            feature_flags,
            Some(rest_config),
            args.ignore_tool,
            client_name,
        )
        .await
    };
    match server.await {
        Ok(_) => {
            tracing::info!("Sift MCP server exited cleanly");
            Ok(ExitCode::SUCCESS)
        }
        Err(err) => {
            tracing::error!(error = ?err, "Sift MCP server terminated");
            Err(err)
        }
    }
}

fn select_update_check<F>(
    disable_update_check: bool,
    start: F,
) -> Option<sift_mcp::UpdateCheckReceiver>
where
    F: FnOnce() -> sift_mcp::UpdateCheckReceiver,
{
    (!disable_update_check).then(start)
}

async fn wait_for_initial_update_check(
    update_check: Option<sift_mcp::UpdateCheckReceiver>,
) -> Option<sift_mcp::UpdateCheckReceiver> {
    let mut receiver = update_check?;
    if matches!(&*receiver.borrow(), sift_mcp::UpdateCheck::Checking { .. }) {
        let _ = receiver.changed().await;
    }
    Some(receiver)
}

fn select_client_event_config<F>(
    disable_nonessential_traffic: bool,
    build: F,
) -> Option<sift_mcp::ClientEventConfig>
where
    F: FnOnce() -> sift_mcp::ClientEventConfig,
{
    (!disable_nonessential_traffic).then(build)
}

fn start_update_check() -> sift_mcp::UpdateCheckReceiver {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let current = match Version::parse(&current_version) {
        Ok(current) => current,
        Err(error) => {
            tracing::debug!(%error, "could not parse the installed sift-cli version");
            return ready_update_check(sift_mcp::UpdateCheck::Unavailable {
                current_version,
                message: "Could not parse the installed sift-cli version. Run `sift-cli --version` for details."
                    .to_string(),
            });
        }
    };

    if let Some(cached) = version::read_release_cache() {
        let update_check = match cached {
            version::CachedRelease::Latest(latest) => {
                update_check_from_versions(&current, &latest)
            }
            version::CachedRelease::Unavailable => sift_mcp::UpdateCheck::Unavailable {
                current_version,
                message: "Could not check for a newer sift-cli release. Run `sift-cli --version` for details."
                    .to_string(),
            },
        };
        log_update_notice(&update_check);
        return ready_update_check(update_check);
    }

    let (sender, receiver) = watch::channel(sift_mcp::UpdateCheck::Checking {
        current_version: current_version.clone(),
    });
    tokio::spawn(async move {
        let update_check = match version::fetch_latest().await {
            Ok(Some(latest)) => update_check_from_versions(&current, &latest),
            Ok(None) => sift_mcp::UpdateCheck::Unavailable {
                current_version,
                message:
                    "No stable sift-cli release was found. Run `sift-cli --version` for details."
                        .to_string(),
            },
            Err(error) => {
                tracing::debug!(%error, "could not check for a newer sift-cli release");
                sift_mcp::UpdateCheck::Unavailable {
                    current_version,
                    message: "Could not check for a newer sift-cli release. Run `sift-cli --version` for details."
                        .to_string(),
                }
            }
        };
        log_update_notice(&update_check);
        if sender.send(update_check).is_err() {
            tracing::debug!("the MCP server closed before the update check completed");
        }
    });
    receiver
}

fn update_check_from_versions(current: &Version, latest: &Version) -> sift_mcp::UpdateCheck {
    match version::outdated_warning(current, latest) {
        Some(message) => sift_mcp::UpdateCheck::UpdateAvailable {
            current_version: current.to_string(),
            latest_version: latest.to_string(),
            install_command: version::install_command(),
            message,
        },
        None => sift_mcp::UpdateCheck::Current {
            current_version: current.to_string(),
            latest_version: latest.to_string(),
        },
    }
}

fn log_update_notice(update_check: &sift_mcp::UpdateCheck) {
    if let sift_mcp::UpdateCheck::UpdateAvailable { message, .. } = update_check {
        tracing::warn!("{message}");
    }
}

fn ready_update_check(update_check: sift_mcp::UpdateCheck) -> sift_mcp::UpdateCheckReceiver {
    watch::channel(update_check).1
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use clap::{CommandFactory, Parser};
    use semver::Version;
    use tokio::sync::watch;

    use super::{
        select_client_event_config, select_update_check, update_check_from_versions,
        wait_for_initial_update_check,
    };

    #[test]
    fn disable_update_check_flag_is_accepted() {
        let args = crate::cli::Args::try_parse_from(["sift-cli", "mcp", "--disable-update-check"])
            .unwrap();
        let Some(crate::cli::Cmd::Mcp(args)) = args.cmd else {
            panic!("expected the MCP command");
        };

        assert!(args.disable_update_check);
    }

    #[test]
    fn ignore_tool_flag_accepts_repeated_and_delimited_values() {
        let repeated = crate::cli::Args::try_parse_from([
            "sift-cli",
            "mcp",
            "--ignore-tool",
            "a",
            "--ignore-tool",
            "b",
        ])
        .unwrap();
        let Some(crate::cli::Cmd::Mcp(repeated)) = repeated.cmd else {
            panic!("expected the MCP command");
        };
        assert_eq!(repeated.ignore_tool, ["a", "b"]);

        let delimited =
            crate::cli::Args::try_parse_from(["sift-cli", "mcp", "--ignore-tool", "a,b"]).unwrap();
        let Some(crate::cli::Cmd::Mcp(delimited)) = delimited.cmd else {
            panic!("expected the MCP command");
        };
        assert_eq!(delimited.ignore_tool, ["a", "b"]);
        assert!(
            crate::cli::Args::try_parse_from(["sift-cli", "mcp", "--ignore-tool", "a,"]).is_err()
        );
    }

    #[test]
    fn disabled_update_check_does_not_start_the_check() {
        let called = Cell::new(false);

        let update_check = select_update_check(true, || {
            called.set(true);
            watch::channel(sift_mcp::UpdateCheck::Checking {
                current_version: "0.4.0".to_string(),
            })
            .1
        });

        assert!(update_check.is_none());
        assert!(!called.get());
    }

    #[tokio::test]
    async fn initial_update_check_finishes_before_the_server_starts() {
        let (sender, receiver) = watch::channel(sift_mcp::UpdateCheck::Checking {
            current_version: "0.3.0".to_string(),
        });
        tokio::spawn(async move {
            tokio::task::yield_now().await;
            sender
                .send(sift_mcp::UpdateCheck::UpdateAvailable {
                    current_version: "0.3.0".to_string(),
                    latest_version: "0.4.0".to_string(),
                    install_command: "install".to_string(),
                    message: "update available".to_string(),
                })
                .unwrap();
        });

        let update_check = wait_for_initial_update_check(Some(receiver)).await.unwrap();

        assert!(matches!(
            &*update_check.borrow(),
            sift_mcp::UpdateCheck::UpdateAvailable { .. }
        ));
    }

    #[test]
    fn disable_nonessential_traffic_flag_is_accepted() {
        let args =
            crate::cli::Args::try_parse_from(["sift-cli", "mcp", "--disable-nonessential-traffic"])
                .unwrap();
        let Some(crate::cli::Cmd::Mcp(args)) = args.cmd else {
            panic!("expected the MCP command");
        };

        assert!(args.disable_nonessential_traffic);
        assert!(!args.disable_update_check);
    }

    #[test]
    fn chat_flag_is_accepted_and_hidden() {
        let args = crate::cli::Args::try_parse_from(["sift-cli", "mcp", "--chat"]).unwrap();
        let Some(crate::cli::Cmd::Mcp(args)) = args.cmd else {
            panic!("expected the MCP command");
        };
        assert!(args.chat);

        let help = crate::cli::Args::command()
            .find_subcommand_mut("mcp")
            .unwrap()
            .render_long_help()
            .to_string();
        assert!(!help.contains("--chat"));
    }

    #[test]
    fn disabled_nonessential_traffic_does_not_build_a_client_event_config() {
        let called = Cell::new(false);

        let client_event_config = select_client_event_config(true, || {
            called.set(true);
            sift_mcp::ClientEventConfig::new(
                "https://rest.test.local".to_string(),
                "test-key".to_string(),
            )
        });

        assert!(client_event_config.is_none());
        assert!(!called.get());
    }

    #[test]
    fn enabled_nonessential_traffic_builds_a_client_event_config() {
        let client_event_config = select_client_event_config(false, || {
            sift_mcp::ClientEventConfig::new(
                "https://rest.test.local".to_string(),
                "test-key".to_string(),
            )
        });

        assert!(client_event_config.is_some());
    }

    #[test]
    fn update_check_contains_the_exact_install_command() {
        let current = Version::parse("0.3.0").unwrap();
        let latest = Version::parse("0.4.0").unwrap();

        let update_check = update_check_from_versions(&current, &latest);

        match update_check {
            sift_mcp::UpdateCheck::UpdateAvailable {
                current_version,
                latest_version,
                install_command,
                message,
            } => {
                assert_eq!(current_version, "0.3.0");
                assert_eq!(latest_version, "0.4.0");
                assert!(message.ends_with(&format!("  {install_command}")));
                assert!(install_command.contains("https://api.siftstack.com/install/sift-cli"));
            }
            update_check => panic!("expected an available update, got {update_check:?}"),
        }
    }

    #[test]
    fn update_check_reports_a_current_binary() {
        let current = Version::parse("0.4.0").unwrap();
        let latest = Version::parse("0.4.0").unwrap();

        let update_check = update_check_from_versions(&current, &latest);

        assert!(matches!(
            update_check,
            sift_mcp::UpdateCheck::Current { .. }
        ));
    }
}
