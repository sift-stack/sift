use clap::{Parser, Subcommand, ValueEnum, crate_version};
use clap_complete::Shell;
use parquet::{ChannelMode, ComplexTypesMode};
pub mod ch10;
pub mod hdf5;
pub mod mcap;
pub mod tdms;
pub mod ulog;
use ch10::Ch10ParseErrorPolicy;
use hdf5::Hdf5Schema;
use mcap::{McapComplexTypesMode, McapParseErrorPolicy};
use std::{net::SocketAddr, path::PathBuf};
use tdms::TdmsFallbackMethod;
use ulog::UlogParseErrorPolicy;

pub mod channel;
use channel::DataType;

pub mod export;
pub mod parquet;

pub mod time;
use time::TimeFormat;

#[derive(Parser)]
#[command(
    version = crate_version!(),
    about = "Sift command-line interface for importing and exporting time-series data.",
    disable_version_flag = true,
    override_usage = "sift-cli <COMMAND>",
)]
pub struct Args {
    #[command(subcommand)]
    pub cmd: Option<Cmd>,

    /// Print the installed CLI version and check for a newer release on GitHub
    #[arg(short = 'V', long)]
    pub version: bool,

    /// Use a named profile from the config file
    #[arg(long, global = true)]
    pub profile: Option<String>,

    #[arg(long, global = true, hide = true)]
    pub disable_tls: bool,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Import time series files into Sift
    #[command(subcommand)]
    Import(ImportCmd),

    /// Export asset/run data from Sift
    #[command(subcommand)]
    Export(ExportCmd),

    /// Get commands to discover and pull data from Sift
    #[command(subcommand)]
    Get(GetCmd),

    /// Ping the Sift API to verify credentials and connectivity
    Ping,

    /// Manage Sift CLI configuration
    #[command(subcommand)]
    Config(ConfigCmd),

    Doc(DocArgs),

    #[command(subcommand)]
    Install(InstallCmd),

    /// Manage the Sift integration for detected AI coding clients
    #[command(subcommand)]
    Agent(AgentCmd),

    /// Start the Sift MCP server
    #[command(hide = true)]
    Mcp(McpArgs),
}

#[derive(clap::Args)]
pub struct McpArgs {
    /// Enable data-changing creates, ingest, and appends. Otherwise these calls
    /// return an error asking the caller to relaunch with this flag. Chart share
    /// links are a read-only exception. Implied by `--allow-destructive`.
    #[arg(long)]
    pub allow_create: bool,

    /// Expose destructive tools (updates, archives, restores). When omitted,
    /// destructive tool calls return an error instructing the caller to
    /// relaunch the server with this flag. Also enables create tools.
    #[arg(long)]
    pub allow_destructive: bool,

    /// Disable the MCP update tool and all automatic release checks
    #[arg(long)]
    pub disable_update_check: bool,

    /// Prevents the named tools from being registered
    #[arg(
        long,
        value_delimiter = ',',
        value_parser = clap::builder::NonEmptyStringValueParser::new()
    )]
    pub ignore_tool: Vec<String>,

    /// Disable non-essential network traffic. Startup feature-flag resolution and
    /// declarative chart schema downloads are essential and remain enabled.
    /// Release checks are controlled separately by `--disable-update-check`.
    #[arg(long)]
    pub disable_nonessential_traffic: bool,

    #[arg(long, hide = true)]
    pub chat: bool,
}

/// Serve the bundled Sift CLI user documentation over HTTP.
#[derive(clap::Args)]
pub struct DocArgs {
    /// Address the documentation HTTP server binds to.
    #[arg(long, default_value_t = Self::default_addr())]
    pub addr: SocketAddr,
}

/// Install optional Sift tooling
#[derive(Subcommand)]
pub enum InstallCmd {
    /// Install or print shell completions for sift-cli
    #[command(subcommand)]
    Completions(CompletionsCmd),
}

/// Manage Sift's release-matched skill and MCP sidecar as one bundle.
#[derive(Subcommand)]
pub enum AgentCmd {
    /// Install every detected client in safe mode using the default profile unless selected
    Install(AgentInstallArgs),

    /// Refresh every client while preserving its profile, access, and update-check settings.
    /// With `--profile`, refresh only the entries that use that profile.
    Update(AgentUpdateArgs),

    /// Check the CLI version, skill files, MCP profiles, access, and update-check settings
    Doctor,

    /// Remove Sift-owned agent files and registrations. With `--profile`,
    /// remove only the local and hosted MCP entries that use that profile.
    Uninstall,

    /// Print the profile's hosted MCP `Authorization` header as JSON. MCP
    /// clients run this as a header helper.
    #[command(hide = true)]
    AuthHeaders(AgentAuthHeadersArgs),
}

#[derive(clap::Args)]
pub struct AgentAuthHeadersArgs {
    /// The hosted MCP URL the client connects to, without its query. The key
    /// is printed only when it is the profile's hosted MCP URL.
    #[arg(long)]
    pub endpoint: String,
}

#[derive(clap::Args)]
pub struct AgentInstallArgs {
    /// Connect Claude Code and Codex to hosted Sift MCP at the profile's
    /// `rest_uri`, as a `sift-<profile>` entry (`sift` for the default profile).
    /// The client gets the API key from the profile when it connects. Other
    /// clients are skipped with setup steps. Read-only unless `--allow-write`
    /// is set.
    #[arg(long)]
    pub hosted: bool,

    /// With `--hosted`, allow every action that the API key's Sift permissions
    /// allow
    #[arg(long, requires = "hosted", conflicts_with = "allow_create")]
    pub allow_write: bool,

    /// Enable tools that create new resources for every detected MCP client.
    /// Not supported with `--hosted`.
    #[arg(long)]
    pub allow_create: bool,

    /// Enable tools that modify or archive resources for every detected MCP client.
    /// Also enables create tools.
    #[arg(long)]
    pub allow_destructive: bool,

    /// Disable release checks in every installed MCP server
    #[arg(long, conflicts_with = "hosted")]
    pub disable_update_check: bool,

    /// Install the agent skill into this directory too, even when no clients
    /// are detected. Rerun with the same --path to refresh it.
    #[arg(long, value_name = "DIR")]
    pub path: Option<std::path::PathBuf>,
}

#[derive(clap::Args)]
pub struct AgentUpdateArgs {
    /// Replace the local MCP server entry in Claude Code and Codex with a
    /// hosted Sift MCP entry for the same profile
    #[arg(long)]
    pub hosted: bool,

    /// Allow every action that the API key's Sift permissions allow. On the
    /// local server this is the same as `--allow-destructive`.
    #[arg(long, conflicts_with_all = ["read_only", "allow_create"])]
    pub allow_write: bool,

    /// Enable tools that create new resources for every detected MCP client.
    /// Not supported by hosted MCP entries.
    #[arg(long, conflicts_with = "read_only")]
    pub allow_create: bool,

    /// Enable tools that modify or archive resources for every detected MCP client.
    /// Also enables create tools.
    #[arg(long, conflicts_with = "read_only")]
    pub allow_destructive: bool,

    /// Disable create and destructive tools for every detected MCP client
    #[arg(long, conflicts_with_all = ["allow_create", "allow_destructive", "allow_write"])]
    pub read_only: bool,

    /// Refresh only the entries that use the default profile
    #[arg(long, conflicts_with = "profile")]
    pub default_profile: bool,

    /// Disable release checks in every detected MCP server
    #[arg(long, conflicts_with = "enable_update_check")]
    pub disable_update_check: bool,

    /// Enable release checks in every detected MCP server
    #[arg(long, conflicts_with = "disable_update_check")]
    pub enable_update_check: bool,
}

#[derive(Subcommand)]
pub enum ExportCmd {
    /// Export data for a run
    Run(ExportRunArgs),

    /// Export data for an asset
    Asset(ExportAssetArgs),
}

#[derive(clap::Args)]
pub struct ExportRunArgs {
    /// The name of the run
    #[arg(short, long, group = "run_identifier")]
    pub name: Option<String>,

    /// The ID of the run
    #[arg(short, long, group = "run_identifier")]
    pub run_id: Option<String>,

    /// The client key of the run
    #[arg(short = 'k', long, group = "run_identifier")]
    pub client_key: Option<String>,

    #[command(flatten)]
    pub common: ExportArgs,
}

#[derive(clap::Args)]
pub struct ExportAssetArgs {
    /// The name of the asset
    pub asset: String,

    #[command(flatten)]
    pub common: ExportArgs,
}

#[derive(clap::Args)]
pub struct ExportArgs {
    /// The file to generate
    #[arg(short, long)]
    pub output: PathBuf,

    /// File format for the output file
    #[arg(short, long)]
    pub format: export::Format,

    /// Regular expression used to filter channels to include in the export
    #[arg(short = 'x', long)]
    pub channel_regex: Option<String>,

    /// Name of channel to include in the export; can be specified multiple times
    #[arg(short, long)]
    pub channel: Vec<String>,

    /// ID of channel to include in the export; can be specified multiple times
    #[arg(long)]
    pub channel_id: Vec<String>,

    /// Print the export job ID and a link to track it in Sift, then exit without
    /// downloading. Nothing is written to --output
    #[arg(long)]
    pub no_wait: bool,

    /// Regular expression used to filter calculated channels to include in the export
    #[arg(long)]
    pub calculated_channel_regex: Option<String>,

    /// Name of calculated channel to include in the export; can be specified multiple times
    #[arg(long)]
    pub calculated_channel: Vec<String>,

    /// ID of calculated channel to include in the export; can be specified multiple times
    #[arg(long)]
    pub calculated_channel_id: Vec<String>,

    /// Start time in RFC 3339 format (required for asset exports)
    #[arg(long)]
    pub start: Option<String>,

    /// Stop time in RFC 3339 format (required for asset exports)
    #[arg(long)]
    pub stop: Option<String>,
}

#[derive(Subcommand)]
pub enum CompletionsCmd {
    /// Print completions for your shell
    Print(CompletionsPrintArgs),

    /// Attempts to automatically update this CLI's completions file for the current shell
    Update,
}

#[derive(clap::Args)]
pub struct CompletionsPrintArgs {
    /// The shell to print completions for. If empty the program will try to infer the user shell
    /// by reading the "$SHELL" environment variable.
    #[arg(short, long)]
    pub shell: Option<Shell>,
}

#[derive(Subcommand)]
pub enum ImportCmd {
    /// CSV file
    ///
    /// Unless manually specified, all columns are inferred to type string or double.
    #[command(
        arg_required_else_help = true,
        override_usage = "sift-cli import csv <PATH> --asset <ASSET> [OPTIONS]",
        after_help = "Example:\n  sift-cli import csv data.csv --asset engine"
    )]
    Csv(ImportCsvArgs),

    /// Parquet file
    #[command(subcommand)]
    Parquet(ImportParquetCmd),

    /// TDMS file
    #[command(
        arg_required_else_help = true,
        override_usage = "sift-cli import tdms <PATH> --asset <ASSET> [OPTIONS]",
        after_help = "Example:\n  sift-cli import tdms data.tdms --asset engine"
    )]
    Tdms(ImportTdmsArgs),

    /// HDF5 file
    ///
    /// Supported channel types: bool, int8/16/32/64, uint8/16/32/64, float32,
    /// float64. Datasets with other types produce a client-side error.
    #[command(subcommand)]
    Hdf5(ImportHdf5Cmd),

    /// PX4 ULog file
    ///
    /// Uses the log's GPS fix, or --relative-start-time when no fix exists.
    #[command(
        arg_required_else_help = true,
        override_usage = "sift-cli import ulog <PATH> --asset <ASSET> [OPTIONS]",
        after_help = "Example:\n  sift-cli import ulog data.ulg --asset engine"
    )]
    Ulog(ImportUlogArgs),

    /// MCAP file
    ///
    /// Imports every decodable topic, one channel per flattened field, named
    /// `<topic>.<field path>`. Only ROS 2 topics (`cdr` messages with
    /// `ros2msg` schemas) are supported.
    #[command(
        arg_required_else_help = true,
        override_usage = "sift-cli import mcap <PATH> --asset <ASSET> [OPTIONS]",
        after_help = "Example:\n  sift-cli import mcap recording.mcap --asset rover"
    )]
    Mcap(ImportMcapArgs),

    /// IRIG 106 Chapter 10 file
    ///
    /// Uploads the file as is; Sift decodes it during import.
    #[command(
        arg_required_else_help = true,
        override_usage = "sift-cli import ch10 <PATH> --asset <ASSET> [OPTIONS]",
        after_help = "Example:\n  sift-cli import ch10 flight.ch10 --asset aircraft",
        mut_arg("run_id", |a| a.hide(true))
    )]
    Ch10(ImportCh10Args),

    /// Backup files from sift_stream
    ///
    /// Run without a subcommand to import; use `ls` to list files without importing.
    #[command(name = "backups")]
    Backup(BackupArgs),
}

#[derive(Subcommand)]
pub enum GetCmd {
    /// Get assets
    Asset(GetAssetArgs),

    /// Download the declarative chart JSON Schema
    ChartSchema(GetChartSchemaArgs),
}

#[derive(clap::Args)]
pub struct GetChartSchemaArgs {
    /// The file to write the schema to
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

#[derive(Subcommand)]
pub enum ConfigCmd {
    /// Display the contents of the current config file
    Show,

    /// Show the path to the current config file
    Where,

    /// Create the config file or a new profile, then prompt for its values.
    ///
    /// Without --profile, sets up the default profile, or asks for a new
    /// profile name when the default is already set up. Outside a terminal,
    /// only creates an empty config file.
    Create,

    /// Update fields of an existing profile.
    ///
    /// With field flags, sets those fields without prompting. A new --profile
    /// name is created. Without field flags in a terminal, prompts for each
    /// value and shows the current one. Without field flags outside a
    /// terminal, exits with status 2.
    Update(ConfigUpdateArgs),
}

#[derive(clap::Args)]
pub struct ConfigUpdateArgs {
    /// Prompt for each value even when field flags are given (ignores them)
    #[arg(short, long)]
    pub interactive: bool,

    /// Base gRPC endpoint for Sift
    #[arg(short, long)]
    pub grpc_uri: Option<String>,

    /// Base REST endpoint for Sift
    #[arg(short, long)]
    pub rest_uri: Option<String>,

    /// API key used for authentication
    #[arg(short = 'k', long)]
    pub api_key: Option<String>,

    /// Sift web app origin from your browser (e.g. https://sift.example.net).
    /// PubCloud and GovCloud profiles can infer this value from rest_uri.
    #[arg(long)]
    pub app_uri: Option<String>,
}

#[derive(clap::Args)]
pub struct ImportCsvArgs {
    /// Path to the CSV file to import
    pub path: PathBuf,

    /// Name of the asset this data belongs to
    #[arg(short, long)]
    pub asset: String,

    /// Optional run name to associate with this import
    #[arg(short, long)]
    pub run: Option<String>,

    /// The id of an existing run to add this data to. Mutually exclusive with --run.
    ///
    /// `--run` creates a new run each time, because run names are not unique.
    /// Use this to add a file to a run left open with `--leave-run-open`.
    #[arg(long, conflicts_with = "run")]
    pub run_id: Option<String>,

    /// Row number containing column headers (1-based)
    #[arg(long, default_value_t = 1, help_heading = "Layout")]
    pub header_row: usize,

    /// Row number where data starts (1-based)
    #[arg(long, default_value_t = 2, help_heading = "Layout")]
    pub first_data_row: usize,

    /// 1-based index of the time column
    #[arg(short, long, default_value_t = 1, help_heading = "Layout")]
    pub time_column: usize,

    /// 1-based column indices to override; can appear multiple times
    #[arg(short, long, help_heading = "Channels")]
    pub channel_column: Vec<usize>,

    /// Data type for each channel in `--channel-column`. Use `"infer"` to auto-detect as double
    /// or string based on the first non-empty value (useful when you only want to set `--unit`
    /// or `--description`)
    #[arg(short, long, help_heading = "Channels")]
    pub data_type: Vec<DataType>,

    /// Unit for each channel in `--channel-column` (can be empty)
    #[arg(short, long, help_heading = "Channels")]
    pub unit: Vec<String>,

    /// Description for each channel in `--channel-column` (can be empty)
    #[arg(short = 'n', long, help_heading = "Channels")]
    pub description: Vec<String>,

    /// Enum configuration pairs `<key,name>` (e.g. `"0,start|1,stop"`) for enum-type channels
    #[arg(short, long, help_heading = "Channels")]
    pub enum_config: Vec<String>,

    /// Bit-field configuration triplets `<name,index,length>` (e.g. `"12v,0,4|led,4,4"`)
    #[arg(short, long, help_heading = "Channels")]
    pub bit_field_config: Vec<String>,

    /// Time format used in the file
    #[arg(short = 'f', long, default_value_t = TimeFormat::default(), hide_possible_values = true, help_heading = "Time")]
    pub time_format: TimeFormat,

    /// Unix date format, e.g. "%m-%d-%Y %H:%M:%S", used with `--time-format custom`
    #[arg(long, default_value_t = String::default(), hide_possible_values = true, help_heading = "Time")]
    pub time_format_str: String,

    /// Start time (RFC3339) to use if time format is relative
    #[arg(short = 's', long, help_heading = "Time")]
    pub relative_start_time: Option<String>,

    /// Wait until the import finishes processing
    #[arg(short, long)]
    pub wait: bool,

    /// Preview the parsed schema without uploading
    #[arg(short, long)]
    pub preview: bool,

    /// Leave the run open when the import finishes.
    ///
    /// By default a finished import marks its run stopped, which fires
    /// run-stop automations. Set this when more files are coming to the run,
    /// then stop the run after the last import. Ignored when the import has
    /// no run.
    #[arg(long)]
    pub leave_run_open: bool,
}

#[derive(clap::Args)]
pub struct BackupArgs {
    #[command(subcommand)]
    pub cmd: Option<BackupCmd>,

    #[command(flatten)]
    pub import_args: ImportBackupArgs,
}

#[derive(Subcommand)]
pub enum BackupCmd {
    /// List backup files in a directory
    Ls(BackupLsArgs),
}

#[derive(clap::Args)]
pub struct BackupLsArgs {
    /// Path to the directory containing backup files (defaults to your OS data directory if not provided)
    pub path: Option<PathBuf>,
}

#[derive(clap::Args)]
pub struct ImportBackupArgs {
    /// Path to the directory containing backup files to import (defaults to your OS data directory if not provided)
    #[arg(short, long)]
    pub path: Option<PathBuf>,

    /// Delete backup files after successful upload
    #[arg(short, long)]
    pub cleanup: bool,
}

#[derive(clap::Args)]
pub struct CommonImportArgs {
    /// Path to the file to import
    pub path: PathBuf,

    /// Name of the asset this data belongs to
    #[arg(short, long)]
    pub asset: String,

    /// Optional run name to associate with this import
    #[arg(short, long)]
    pub run: Option<String>,

    /// The id of an existing run to add this data to. Mutually exclusive with --run
    #[arg(long, conflicts_with = "run")]
    pub run_id: Option<String>,

    /// Wait until the import finishes processing
    #[arg(short, long)]
    pub wait: bool,

    /// Preview the parsed schema without uploading
    #[arg(short, long)]
    pub preview: bool,

    /// Leave the run open when the import finishes.
    ///
    /// By default a finished import marks its run stopped, which fires
    /// run-stop automations. Set this when more files are coming to the run,
    /// then stop the run after the last import. Ignored when the import has
    /// no run.
    #[arg(long)]
    pub leave_run_open: bool,
}

#[derive(Subcommand)]
pub enum ImportParquetCmd {
    /// Flat dataset (each column is a channel; one time column)
    ///
    /// A parquet file where every column is exclusive to a single channel except for the time
    /// column.
    #[command(
        arg_required_else_help = true,
        override_usage = "sift-cli import parquet flat-dataset <PATH> --asset <ASSET> [OPTIONS]",
        after_help = "Example:\n  sift-cli import parquet flat-dataset data.parquet --asset engine"
    )]
    FlatDataset(FlatDatasetArgs),

    /// Channel-per-row layout
    ///
    /// One channel for the whole file (single) or a name column identifying the channel per row (multi).
    #[command(name = "cpr", subcommand)]
    ChannelPerRow(ImportParquetCprCmd),
}

#[derive(clap::Args)]
pub struct FlatDatasetArgs {
    #[command(flatten)]
    pub common: CommonImportArgs,

    /// Paths of data columns to import; can be specified multiple times
    #[arg(short, long, help_heading = "Channels")]
    pub channel_path: Vec<String>,

    /// Data type for each channel in `--channel-path`. Use `"infer"` to derive the type from the
    /// Parquet/Arrow schema (useful when you only want to set `--unit` or `--description`)
    #[arg(short, long, help_heading = "Channels")]
    pub data_type: Vec<DataType>,

    /// Unit for each channel in `--channel-path` (can be empty)
    #[arg(short, long, help_heading = "Channels")]
    pub unit: Vec<String>,

    /// Description for each channel in `--channel-path` (can be empty)
    #[arg(short = 'n', long, help_heading = "Channels")]
    pub description: Vec<String>,

    /// Enum configuration pairs `<key,name>` (e.g. `"0,start|1,stop"`) for enum-type channels
    #[arg(short, long, help_heading = "Channels")]
    pub enum_config: Vec<String>,

    /// Bit-field configuration triplets `<name,index,length>` (e.g. `"12v,0,4|led,4,4"`) for bit-field channels
    #[arg(short, long, help_heading = "Channels")]
    pub bit_field_config: Vec<String>,

    /// Path to the time column. Auto-detected from common names (time, timestamp, timestamps, ts) if omitted
    #[arg(short, long, help_heading = "Time")]
    pub time_path: Option<String>,

    /// Time format used in the file. Inferred from the time column's Arrow type if omitted
    #[arg(short = 'f', long, hide_possible_values = true, help_heading = "Time")]
    pub time_format: Option<TimeFormat>,

    /// Unix date format, e.g. "%m-%d-%Y %H:%M:%S", used with `--time-format custom`
    #[arg(long, default_value_t = String::default(), help_heading = "Time")]
    pub time_format_str: String,

    /// Start time (RFC3339) to use if time format is relative
    #[arg(short = 's', long, help_heading = "Time")]
    pub relative_start_time: Option<String>,

    /// Strategy for handling complex types (maps, lists, structs)
    #[arg(short = 'm', long, default_value_t = ComplexTypesMode::default(), help_heading = "Advanced")]
    pub complex_types_mode: ComplexTypesMode,
}

#[derive(Subcommand)]
pub enum ImportParquetCprCmd {
    /// One channel for the whole file
    #[command(
        arg_required_else_help = true,
        override_usage = "sift-cli import parquet cpr single <PATH> --asset <ASSET> --data-path <DATA_PATH> --channel-name <CHANNEL_NAME> [OPTIONS]",
        after_help = "Example:\n  sift-cli import parquet cpr single data.parquet --asset engine \\\n    --data-path value --channel-name temp"
    )]
    Single(ChannelPerRowSingleArgs),

    /// Name column identifies the channel per row
    #[command(
        arg_required_else_help = true,
        override_usage = "sift-cli import parquet cpr multi <PATH> --asset <ASSET> --data-path <DATA_PATH> --name-path <NAME_PATH> [OPTIONS]",
        after_help = "Example:\n  sift-cli import parquet cpr multi data.parquet --asset engine \\\n    --data-path value --name-path channel"
    )]
    Multi(ChannelPerRowMultiArgs),
}

#[derive(clap::Args)]
pub struct ChannelPerRowCommonArgs {
    #[command(flatten)]
    pub common: CommonImportArgs,

    /// Path to the time column. Auto-detected from common names (time, timestamp, timestamps, ts) if omitted
    #[arg(short, long, help_heading = "Time")]
    pub time_path: Option<String>,

    /// Time format used in the time column. Inferred from the time column's Arrow type if omitted
    #[arg(short = 'f', long, hide_possible_values = true, help_heading = "Time")]
    pub time_format: Option<TimeFormat>,

    /// Unix date format, e.g. "%m-%d-%Y %H:%M:%S", used with `--time-format custom`
    #[arg(long, default_value_t = String::default(), help_heading = "Time")]
    pub time_format_str: String,

    /// Start time (RFC3339) to use if time format is relative
    #[arg(short = 's', long, help_heading = "Time")]
    pub relative_start_time: Option<String>,

    /// Path to the column holding values
    #[arg(long)]
    pub data_path: String,

    /// Strategy for handling complex types (maps, lists, structs)
    #[arg(short = 'm', long, default_value_t = ComplexTypesMode::default(), help_heading = "Advanced")]
    pub complex_types_mode: ComplexTypesMode,
}

#[derive(clap::Args)]
pub struct ChannelPerRowSingleArgs {
    #[command(flatten)]
    pub common: ChannelPerRowCommonArgs,

    /// Channel name for every row in the file
    #[arg(long)]
    pub channel_name: String,

    /// Data type for the channel. Use `"infer"` to derive the type from the Parquet/Arrow schema
    #[arg(long, help_heading = "Channels")]
    pub data_type: Option<DataType>,

    /// Channel units
    #[arg(long, help_heading = "Channels")]
    pub unit: Option<String>,

    /// Channel description
    #[arg(short = 'n', long, help_heading = "Channels")]
    pub description: Option<String>,
}

#[derive(clap::Args)]
pub struct ChannelPerRowMultiArgs {
    #[command(flatten)]
    pub common: ChannelPerRowCommonArgs,

    /// Path to the column holding channel names
    #[arg(long)]
    pub name_path: String,
}

pub struct ChannelPerRowArgs {
    pub common: CommonImportArgs,
    pub mode: ChannelMode,
    pub time_path: Option<String>,
    pub time_format: Option<TimeFormat>,
    pub time_format_str: String,
    pub relative_start_time: Option<String>,
    pub data_path: String,
    pub channel_name: Option<String>,
    pub data_type: Option<DataType>,
    pub unit: Option<String>,
    pub description: Option<String>,
    pub name_path: Option<String>,
    pub complex_types_mode: ComplexTypesMode,
}

impl From<ChannelPerRowSingleArgs> for ChannelPerRowArgs {
    fn from(args: ChannelPerRowSingleArgs) -> Self {
        Self {
            common: args.common.common,
            mode: ChannelMode::Single,
            time_path: args.common.time_path,
            time_format: args.common.time_format,
            time_format_str: args.common.time_format_str,
            relative_start_time: args.common.relative_start_time,
            data_path: args.common.data_path,
            channel_name: Some(args.channel_name),
            data_type: args.data_type,
            unit: args.unit,
            description: args.description,
            name_path: None,
            complex_types_mode: args.common.complex_types_mode,
        }
    }
}

impl From<ChannelPerRowMultiArgs> for ChannelPerRowArgs {
    fn from(args: ChannelPerRowMultiArgs) -> Self {
        Self {
            common: args.common.common,
            mode: ChannelMode::Multi,
            time_path: args.common.time_path,
            time_format: args.common.time_format,
            time_format_str: args.common.time_format_str,
            relative_start_time: args.common.relative_start_time,
            data_path: args.common.data_path,
            channel_name: None,
            data_type: None,
            unit: None,
            description: None,
            name_path: Some(args.name_path),
            complex_types_mode: args.common.complex_types_mode,
        }
    }
}

#[derive(clap::Args)]
pub struct ImportTdmsArgs {
    #[command(flatten)]
    pub common: CommonImportArgs,

    /// Override the start time (RFC3339)
    #[arg(long, help_heading = "Time")]
    pub start_time_override: Option<String>,

    /// Fallback method for channels with missing timing information
    #[arg(
        short,
        long,
        default_value = "fail-on-error",
        help_heading = "Advanced"
    )]
    pub fallback_method: TdmsFallbackMethod,

    /// Time format for the channels not using the TDMS timestamp type
    #[arg(long, hide_possible_values = true, help_heading = "Time")]
    pub time_format: Option<TimeFormat>,

    /// Start time (RFC3339) to use if --time-format is relative
    #[arg(short = 's', long, help_heading = "Time")]
    pub relative_start_time: Option<String>,

    /// Import TDMS file properties to the run as metadata
    #[arg(long, help_heading = "Advanced")]
    pub import_file_properties: bool,
}

#[derive(Subcommand)]
pub enum ImportHdf5Cmd {
    /// One channel per dataset
    #[command(
        name = "one-d",
        arg_required_else_help = true,
        override_usage = "sift-cli import hdf5 one-d <PATH> --asset <ASSET> --time-format <TIME_FORMAT> [OPTIONS]",
        after_help = "Example:\n  sift-cli import hdf5 one-d data.h5 --asset engine --time-format absolute-rfc3339"
    )]
    OneD(ImportHdf5OneDArgs),

    /// Channels are columns of a 2-D dataset
    #[command(
        name = "two-d",
        arg_required_else_help = true,
        override_usage = "sift-cli import hdf5 two-d <PATH> --asset <ASSET> --time-format <TIME_FORMAT> [OPTIONS]",
        after_help = "Example:\n  sift-cli import hdf5 two-d data.h5 --asset engine --time-format absolute-rfc3339"
    )]
    TwoD(ImportHdf5TwoDArgs),

    /// Channels are named fields of a compound dataset
    #[command(
        arg_required_else_help = true,
        override_usage = "sift-cli import hdf5 compound <PATH> --asset <ASSET> --time-format <TIME_FORMAT> [OPTIONS]",
        after_help = "Example:\n  sift-cli import hdf5 compound data.h5 --asset engine \\\n    --time-format absolute-rfc3339 --time-field ts"
    )]
    Compound(ImportHdf5CompoundArgs),
}

#[derive(clap::Args)]
pub struct ImportHdf5CommonArgs {
    #[command(flatten)]
    pub common: CommonImportArgs,

    /// Time format used in the time dataset/column
    #[arg(
        long,
        required = true,
        hide_possible_values = true,
        help_heading = "Time"
    )]
    pub time_format: Option<TimeFormat>,

    /// Start time (RFC3339) if the time format is relative
    #[arg(short = 's', long, help_heading = "Time")]
    pub relative_start_time: Option<String>,
}

#[derive(clap::Args)]
pub struct ImportHdf5OneDArgs {
    #[command(flatten)]
    pub common: ImportHdf5CommonArgs,

    /// Name of the time dataset. Overrides auto-detection (time, timestamp, timestamps, ts)
    #[arg(long, help_heading = "Time")]
    pub time_name: Option<String>,
}

#[derive(clap::Args)]
pub struct ImportHdf5TwoDArgs {
    #[command(flatten)]
    pub common: ImportHdf5CommonArgs,

    /// Index of the time column. Defaults to 0
    #[arg(long, help_heading = "Time")]
    pub time_index: Option<u64>,
}

#[derive(clap::Args)]
pub struct ImportHdf5CompoundArgs {
    #[command(flatten)]
    pub common: ImportHdf5CommonArgs,

    /// Name of the time field. Mutually exclusive with --time-index
    #[arg(long, conflicts_with = "time_index", help_heading = "Time")]
    pub time_field: Option<String>,

    /// Index of the time field. Defaults to 0. Mutually exclusive with --time-field
    #[arg(long, help_heading = "Time")]
    pub time_index: Option<u64>,
}

pub struct ImportHdf5Args {
    pub common: CommonImportArgs,
    pub schema: Hdf5Schema,
    pub time_format: Option<TimeFormat>,
    pub relative_start_time: Option<String>,
    pub time_index: Option<u64>,
    pub time_field: Option<String>,
    pub time_name: Option<String>,
}

impl From<ImportHdf5OneDArgs> for ImportHdf5Args {
    fn from(args: ImportHdf5OneDArgs) -> Self {
        Self {
            common: args.common.common,
            schema: Hdf5Schema::OneD,
            time_format: args.common.time_format,
            relative_start_time: args.common.relative_start_time,
            time_index: None,
            time_field: None,
            time_name: args.time_name,
        }
    }
}

impl From<ImportHdf5TwoDArgs> for ImportHdf5Args {
    fn from(args: ImportHdf5TwoDArgs) -> Self {
        Self {
            common: args.common.common,
            schema: Hdf5Schema::TwoD,
            time_format: args.common.time_format,
            relative_start_time: args.common.relative_start_time,
            time_index: args.time_index,
            time_field: None,
            time_name: None,
        }
    }
}

impl From<ImportHdf5CompoundArgs> for ImportHdf5Args {
    fn from(args: ImportHdf5CompoundArgs) -> Self {
        Self {
            common: args.common.common,
            schema: Hdf5Schema::Compound,
            time_format: args.common.time_format,
            relative_start_time: args.common.relative_start_time,
            time_index: args.time_index,
            time_field: args.time_field,
            time_name: None,
        }
    }
}

#[derive(clap::Args)]
pub struct ImportUlogArgs {
    #[command(flatten)]
    pub common: CommonImportArgs,

    /// Log start time (RFC3339) for boot-relative timestamps. Overrides the
    /// log's GPS fix; required when no fix exists.
    #[arg(short = 's', long, help_heading = "Time")]
    pub relative_start_time: Option<String>,

    /// Info key to import as run metadata (`info.<key>`); repeatable. Requires
    /// --run or --run-id.
    #[arg(long, help_heading = "Metadata")]
    pub info_key: Vec<String>,

    /// Parameter to import as run metadata (`param.<name>`); repeatable.
    /// Requires --run or --run-id.
    #[arg(long, help_heading = "Metadata")]
    pub param_key: Vec<String>,

    /// Handling for recoverable parse errors, such as truncated records.
    #[arg(long, default_value = "fail-on-error", help_heading = "Advanced")]
    pub parse_error_policy: UlogParseErrorPolicy,
}

#[derive(clap::Args)]
pub struct ImportMcapArgs {
    #[command(flatten)]
    pub common: CommonImportArgs,

    /// Log start time (RFC3339), only for logs on a non-Unix epoch. When set,
    /// each message's log time is read as nanoseconds elapsed from this start.
    #[arg(short = 's', long, help_heading = "Time")]
    pub relative_start_time: Option<String>,

    /// Metadata record to import as run metadata; every key of the record is
    /// stored as `<record>.<key>`. Repeatable. Requires --run or --run-id.
    #[arg(long, help_heading = "Metadata")]
    pub metadata_record: Vec<String>,

    /// Handling for recoverable parse errors, such as undecodable topics.
    #[arg(long, default_value = "fail-on-error", help_heading = "Advanced")]
    pub parse_error_policy: McapParseErrorPolicy,

    /// Handling for variable-cardinality fields i.e. dynamic and bounded
    /// arrays. JSON strings are imported as a `<channel>.json` channel.
    #[arg(long, default_value = "both", help_heading = "Advanced")]
    pub complex_types_import_mode: McapComplexTypesMode,
}

#[derive(clap::Args)]
pub struct ImportCh10Args {
    #[command(flatten)]
    pub common: CommonImportArgs,

    /// Convert raw values to engineering units with the file's TMATS data conversions
    #[arg(long, help_heading = "Advanced")]
    pub scale_values: bool,

    /// Handling for analog channels that cannot be decoded
    #[arg(long, default_value = "fail-on-error", help_heading = "Advanced")]
    pub parse_error_policy: Ch10ParseErrorPolicy,
}

impl DocArgs {
    fn default_addr() -> SocketAddr {
        "0.0.0.0:3000".parse().unwrap()
    }
}

#[derive(Clone, Copy, ValueEnum, Debug, PartialEq, Eq)]
#[value(rename_all = "lowercase")]
pub enum OutputFormats {
    Text,
    Json,
}

#[derive(clap::Args)]
pub struct GetArgs {
    /// Filter option for filtering search with CEL expression
    #[arg(long)]
    pub filter: Option<String>,

    /// Caps returned results to set number
    #[arg(long, default_value_t = 50)]
    pub limit: u32,

    /// Orders results as a comma-separated list of "FIELD_NAME[ desc]"
    #[arg(long, default_value = "modified_date desc")]
    pub order_by: String,

    /// Determines the output format
    #[arg(long, value_enum)]
    pub output_format: Option<OutputFormats>,
}

#[derive(clap::Args)]
pub struct GetAssetArgs {
    #[command(flatten)]
    pub common: GetArgs,
}
