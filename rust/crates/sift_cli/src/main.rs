use anyhow::{Context as AnyhowContext, Result};
use crossterm::style::Stylize;
use std::{future::Future, process::ExitCode};
use tokio::runtime;

mod cli;
use cli::{Cmd, ConfigCmd};

mod cmd;
use cmd::Context;

mod util;
use util::tty::Output;

use clap::{CommandFactory, Parser};

use crate::cli::{AgentCmd, InstallCmd};

const BIN_NAME: &str = "sift-cli";

fn main() -> ExitCode {
    let args = cli::Args::parse();

    match run(args) {
        Err(err) => {
            Output::new().line(format!("{err:?}")).eprint();
            ExitCode::FAILURE
        }
        Ok(exit_code) => exit_code,
    }
}

fn run_future<F>(fut: F) -> Result<ExitCode>
where
    F: Future<Output = Result<ExitCode>> + 'static,
{
    let runtime = runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("failed to initialize Tokio runtime")?;

    runtime.block_on(fut)
}

fn run_future_mt<F>(fut: F) -> Result<ExitCode>
where
    F: Future<Output = Result<ExitCode>> + 'static,
{
    let runtime = runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("failed to initialize Tokio runtime")?;

    runtime.block_on(fut)
}

fn run(clargs: cli::Args) -> Result<ExitCode> {
    if clargs.version {
        return run_future(cmd::version::run());
    }

    let Some(cmd) = clargs.cmd else {
        cli::Args::command().print_help()?;
        return Ok(ExitCode::SUCCESS);
    };

    // These commands don't require `Context`
    match cmd {
        Cmd::Config(cmd) => match cmd {
            ConfigCmd::Show => return cmd::config::show(),
            ConfigCmd::Create => return cmd::config::create(clargs.profile),
            ConfigCmd::Where => return cmd::config::config_where(),
            ConfigCmd::Update(args) => return cmd::config::update(clargs.profile, args),
        },
        Cmd::Doc(args) => return run_future(cmd::doc::serve(args)),
        Cmd::Install(cmd) => match cmd {
            InstallCmd::Completions(cmd) => match cmd {
                cli::CompletionsCmd::Print(args) => return cmd::install::completions::print(args),
                cli::CompletionsCmd::Update => return cmd::install::completions::update(),
            },
        },
        Cmd::Agent(cmd) => match cmd {
            AgentCmd::Install(args) => {
                return run_future(cmd::agent::install(clargs.profile, args));
            }
            AgentCmd::Update(args) => {
                return run_future(cmd::agent::update(clargs.profile, args));
            }
            AgentCmd::Doctor => return run_future(cmd::agent::doctor(clargs.profile)),
            AgentCmd::Uninstall => return cmd::agent::uninstall(clargs.profile),
            AgentCmd::AuthHeaders(args) => {
                let ctx = Context::new(clargs.profile, clargs.disable_tls)?;
                cmd::agent::auth_headers(&ctx, &args.endpoint)?;
                return Ok(ExitCode::SUCCESS);
            }
        },
        _ => (),
    }

    let ctx = Context::new(clargs.profile.clone(), clargs.disable_tls)?;

    if let Cmd::Mcp(args) = cmd {
        let app_uri = match ctx.require_app_uri(clargs.profile.as_deref()) {
            Ok(app_uri) => app_uri.to_string(),
            Err(error) => return run_future_mt(cmd::mcp::report_startup_error(error)),
        };
        return run_future_mt(cmd::mcp::run(ctx, args, app_uri));
    }

    let profile = clargs
        .profile
        .as_ref()
        .map_or_else(|| "default".to_string().cyan(), |s| s.clone().cyan());

    if !matches!(&cmd, Cmd::Get(cli::GetCmd::ChartSchema(_))) {
        Output::new()
            .line(format!("{} profile '{profile}'", "Using".green()))
            .print();
    }

    // These commands require `Context`
    match cmd {
        Cmd::Import(cmd) => match cmd {
            cli::ImportCmd::Csv(args) => run_future(cmd::import::csv::run(ctx, args)),
            cli::ImportCmd::Parquet(cmd) => match cmd {
                cli::ImportParquetCmd::FlatDataset(args) => {
                    run_future(cmd::import::parquet::flat_dataset::run(ctx, args))
                }
                cli::ImportParquetCmd::ChannelPerRow(cmd) => match cmd {
                    cli::ImportParquetCprCmd::Single(args) => run_future(
                        cmd::import::parquet::channel_per_row_dataset::run(ctx, args.into()),
                    ),
                    cli::ImportParquetCprCmd::Multi(args) => run_future(
                        cmd::import::parquet::channel_per_row_dataset::run(ctx, args.into()),
                    ),
                },
            },
            cli::ImportCmd::Tdms(args) => {
                run_future(cmd::import::tdms::detect_tdms_config::run(ctx, args))
            }
            cli::ImportCmd::Hdf5(cmd) => match cmd {
                cli::ImportHdf5Cmd::OneD(args) => {
                    run_future(cmd::import::hdf5::import::run(ctx, args.into()))
                }
                cli::ImportHdf5Cmd::TwoD(args) => {
                    run_future(cmd::import::hdf5::import::run(ctx, args.into()))
                }
                cli::ImportHdf5Cmd::Compound(args) => {
                    run_future(cmd::import::hdf5::import::run(ctx, args.into()))
                }
            },
            cli::ImportCmd::Ulog(args) => run_future(cmd::import::ulog::import::run(ctx, args)),
            cli::ImportCmd::Mcap(args) => run_future(cmd::import::mcap::import::run(ctx, args)),
            cli::ImportCmd::Ch10(args) => run_future(cmd::import::ch10::run(ctx, args)),
            cli::ImportCmd::Backup(args) => match args.cmd {
                Some(cli::BackupCmd::Ls(ls_args)) => {
                    run_future(cmd::import::backup::ls(ctx, ls_args))
                }
                None => run_future(cmd::import::backup::run(ctx, args.import_args)),
            },
        },
        Cmd::Export(cmd) => match cmd {
            cli::ExportCmd::Run(args) => run_future(cmd::export::run(ctx, args)),
            cli::ExportCmd::Asset(args) => run_future(cmd::export::asset(ctx, args)),
        },
        Cmd::Get(cmd) => match cmd {
            cli::GetCmd::Asset(args) => run_future(cmd::get::assets::run(ctx, args)),
            cli::GetCmd::ChartSchema(args) => run_future(cmd::get::chart_schema::run(ctx, args)),
        },
        Cmd::Ping => run_future(cmd::ping::run(ctx)),
        _ => Ok(ExitCode::SUCCESS),
    }
}
