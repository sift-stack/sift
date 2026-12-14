use std::collections::HashSet;

use pbjson_types::Timestamp;
use rmcp::{
    ErrorData, RoleServer,
    handler::server::wrapper::Parameters,
    model::CallToolResult,
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool, tool_router,
};
use serde::Deserialize;
use sift_rs::calculated_channels::v2::CalculatedChannelAbstractChannelReference;
use sift_rs::exports::v1::{
    AssetsAndTimeRange, CalculatedChannelConfig, ExportDataRequest, ExportOptions,
    ExportOutputFormat, RunsAndTimeRange, TimeRange, export_data_request::TimeSelection,
};

use crate::{
    error::{self, from_anyhow},
    server::SiftMcpHttpServer,
    service::common::unix_nanos_to_secs_and_subsec_nanos,
    tool::common::{
        bulk::write_outcome_unknown,
        expressions::{ExpressionEntry, ExpressionError},
    },
};

#[cfg(test)]
mod test;

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    #[default]
    Csv,
    Parquet,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    /// Split files by asset. The current backend requires run_ids or asset_ids.
    pub split_export_by_asset: bool,
    /// Split files by run. Requires run_ids.
    pub split_export_by_run: bool,
    pub embed_channel_configs: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalculatedChannel {
    /// Output column name; must be unique among calculated_channel_configs.
    pub name: String,
    /// Backend calculated-channel expression, using the supplied reference names.
    pub expression: String,
    /// At least one direct channel reference. Saved/nested calculations are outside this initial contract.
    #[schemars(length(min = 1))]
    pub channel_references: Vec<ChannelReference>,
    pub units: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChannelReference {
    /// Variable name used in the expression.
    pub channel_reference: String,
    /// Direct channel ID, resolved with list_channels. channel_id is accepted as a legacy alias.
    #[serde(alias = "channel_id")]
    pub channel_identifier: String,
}

impl CalculatedChannel {
    fn into_config(
        self,
        output_names: &mut HashSet<String>,
    ) -> Result<CalculatedChannelConfig, ErrorData> {
        if self.expression.trim().is_empty() {
            return Err(ErrorData::invalid_params(
                "calculated-channel expression must not be empty",
                None,
            ));
        }
        if self.channel_references.is_empty() {
            return Err(ErrorData::invalid_params(
                "calculated-channel channel_references must not be empty",
                None,
            ));
        }
        let mut names = HashSet::new();
        let mut channel_references = Vec::with_capacity(self.channel_references.len());
        for reference in self.channel_references {
            if reference.channel_reference.trim().is_empty() {
                return Err(ErrorData::invalid_params(
                    "calculated-channel reference names must not be empty",
                    None,
                ));
            }
            if !names.insert(reference.channel_reference.clone()) {
                return Err(ErrorData::invalid_params(
                    "calculated-channel reference names must be unique",
                    None,
                ));
            }
            channel_references.push(CalculatedChannelAbstractChannelReference {
                channel_reference: reference.channel_reference,
                channel_identifier: reference.channel_identifier,
                calculated_channel_reference: None,
            });
        }
        let entry = ExpressionEntry {
            name: self.name,
            expression: self.expression,
            channel_references,
        };
        entry.validate(output_names).map_err(|problem| {
            ErrorData::invalid_params(
                match problem {
                    ExpressionError::Invalid(message) => message,
                    ExpressionError::MissingReferenceTarget => {
                        "calculated-channel channel_identifier must not be blank".to_string()
                    }
                },
                None,
            )
        })?;
        Ok(CalculatedChannelConfig {
            name: entry.name,
            expression: entry.expression,
            channel_references: entry.channel_references,
            units: self.units,
        })
    }
}

/// Prefer a decimal string: JavaScript Number-based JSON clients can round current-epoch
/// nanoseconds before sending them. JSON integers remain accepted for existing clients that
/// preserve i64 values (including the existing whole-second numeric workflow).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum UnixNanos {
    /// Lossless signed 64-bit decimal integer string. Preferred for all clients.
    Decimal(String),
    /// Compatibility form. Use only when the client preserves this exact integer.
    Integer(i64),
}

impl UnixNanos {
    fn into_i64(self, field: &str) -> Result<i64, ErrorData> {
        match self {
            Self::Integer(value) => Ok(value),
            Self::Decimal(value) => value.parse().map_err(|_| {
                ErrorData::invalid_params(
                    format!(
                        "{field} must be a signed 64-bit decimal integer string or JSON integer"
                    ),
                    None,
                )
            }),
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportParams {
    /// Run scope. Mutually exclusive with asset_ids. Omit both bounds to use each run's start/stop.
    #[serde(default)]
    pub run_ids: Vec<String>,
    /// Asset scope, requiring both time bounds. Mutually exclusive with run_ids.
    #[serde(default)]
    pub asset_ids: Vec<String>,
    /// Start as Unix nanoseconds; prefer a decimal string to avoid JS rounding. Supply with end_time_unix_nanos.
    pub start_time_unix_nanos: Option<UnixNanos>,
    /// End as Unix nanoseconds; prefer a decimal string to avoid JS rounding. Supply with start_time_unix_nanos.
    pub end_time_unix_nanos: Option<UnixNanos>,
    /// Explicit channel IDs. If empty with run/asset scope and no calculations, export all authorized channels in scope.
    #[serde(default)]
    pub channel_ids: Vec<String>,
    /// Inline calculations over direct channel IDs. Backend validation and authorization apply.
    #[serde(default)]
    pub calculated_channel_configs: Vec<CalculatedChannel>,
    #[serde(default)]
    pub format: Format,
    #[serde(default)]
    pub options: Options,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatusParams {
    /// Backend job ID returned by export_data.
    pub job_id: String,
}

fn creation_error(error: anyhow::Error) -> ErrorData {
    let detail = error
        .downcast_ref::<tonic::Status>()
        .map(|status| status.message().to_owned())
        .unwrap_or_else(|| error.to_string());
    // Map the underlying status without creation's ambiguous-write context, then
    // use the same single-RPC outcome classification as artifact writes.
    let mut error = if let Some(status) = error.downcast_ref::<tonic::Status>() {
        from_anyhow(status.clone().into())
    } else {
        from_anyhow(error)
    };
    if !write_outcome_unknown(&error) {
        return error;
    }
    let guidance = "Do not automatically repeat export creation or retry it with narrower parameters. An interrupted write may already have created a backend job; report the failure and verify existing jobs before deciding to create another export.";
    error.message = format!("Export creation failed: {detail}. {guidance}").into();
    let data = error.data.get_or_insert_with(|| serde_json::json!({}));
    data["operation"] = serde_json::json!("export_data");
    data["retry_safe"] = serde_json::json!(false);
    data["guidance"] = serde_json::json!(guidance);
    error
}

fn timestamp(nanos: i64) -> Timestamp {
    let (seconds, nanos) = unix_nanos_to_secs_and_subsec_nanos(nanos);
    Timestamp { seconds, nanos }
}

impl ExportParams {
    fn into_request(self) -> Result<ExportDataRequest, ErrorData> {
        let invalid = |message: &str| ErrorData::invalid_params(message.to_owned(), None);
        if !self.run_ids.is_empty() && !self.asset_ids.is_empty() {
            return Err(invalid("run_ids and asset_ids are mutually exclusive"));
        }
        if self
            .run_ids
            .iter()
            .chain(&self.asset_ids)
            .chain(&self.channel_ids)
            .any(|id| id.trim().is_empty())
        {
            return Err(invalid("run, asset and channel IDs must not be empty"));
        }
        if self.options.split_export_by_run && self.run_ids.is_empty() {
            return Err(invalid("split_export_by_run requires run_ids"));
        }
        if self.options.split_export_by_asset
            && self.run_ids.is_empty()
            && self.asset_ids.is_empty()
        {
            return Err(invalid(
                "split_export_by_asset currently requires run_ids or asset_ids",
            ));
        }
        let start = self
            .start_time_unix_nanos
            .map(|value| value.into_i64("start_time_unix_nanos"))
            .transpose()?;
        let end = self
            .end_time_unix_nanos
            .map(|value| value.into_i64("end_time_unix_nanos"))
            .transpose()?;
        if start.is_some() != end.is_some() {
            return Err(invalid("provide both time bounds or neither"));
        }
        if let (Some(start), Some(end)) = (start, end)
            && start >= end
        {
            return Err(invalid(
                "start_time_unix_nanos must precede end_time_unix_nanos",
            ));
        }
        let start_time = start.map(timestamp);
        let stop_time = end.map(timestamp);
        let time_selection = if !self.run_ids.is_empty() {
            TimeSelection::RunsAndTimeRange(RunsAndTimeRange {
                run_ids: self.run_ids,
                start_time,
                stop_time,
            })
        } else {
            if start_time.is_none() || stop_time.is_none() {
                return Err(invalid("both time bounds are required without run_ids"));
            }
            if !self.asset_ids.is_empty() {
                TimeSelection::AssetsAndTimeRange(AssetsAndTimeRange {
                    asset_ids: self.asset_ids,
                    start_time,
                    stop_time,
                })
            } else {
                if self.channel_ids.is_empty() && self.calculated_channel_configs.is_empty() {
                    return Err(invalid(
                        "select run_ids, asset_ids, channel_ids or calculated_channel_configs",
                    ));
                }
                TimeSelection::TimeRange(TimeRange {
                    start_time,
                    stop_time,
                })
            }
        };
        let mut output_names = HashSet::new();
        Ok(ExportDataRequest {
            time_selection: Some(time_selection),
            channel_ids: self.channel_ids,
            calculated_channel_configs: self
                .calculated_channel_configs
                .into_iter()
                .map(|config| config.into_config(&mut output_names))
                .collect::<Result<_, _>>()?,
            output_format: match self.format {
                Format::Csv => ExportOutputFormat::Csv,
                Format::Parquet => ExportOutputFormat::Parquet,
            } as i32,
            export_options: Some(ExportOptions {
                split_export_by_asset: self.options.split_export_by_asset,
                split_export_by_run: self.options.split_export_by_run,
                embed_channel_configs: self.options.embed_channel_configs,
                ..Default::default()
            }),
        })
    }
}

#[tool_router(router = http_router, vis = "pub(crate)")]
impl SiftMcpHttpServer {
    #[tool(
        name = "export_data",
        description = "Export data from runs and assets for the agent to analyze locally. Select run_ids, asset_ids or channel_ids/calculated_channel_configs. Supply both time bounds or neither; omitting them is allowed only with run_ids. Prefer decimal-string Unix nanoseconds for exact time bounds. Returns a CSV (default) or Parquet download URL, or a job_id to poll with get_export_status. Wait retry_after_seconds between polls. Download the file in the client; it may be a ZIP. Preserve service_message warnings about excluded data. Do not repeat creation after an ambiguous failure.",
        annotations(
            title = "data/export_data",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false
        )
    )]
    pub async fn export_data(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<ExportParams>,
    ) -> error::McpResult {
        let request = params.0.into_request()?;
        let result = self
            .export_service
            .export(&context, request)
            .await
            .map_err(creation_error)?;
        Ok(CallToolResult::structured(result))
    }

    #[tool(
        name = "get_export_status",
        description = "Check one authorized export job by job_id and fetch a download URL when finished. Returns pending, ready, finished, failed, cancelled, cancel_requested or unknown. For active jobs, wait at least retry_after_seconds before checking again; do not poll back to back. A finished job whose URL cannot be retrieved retains its job_id and download_error; do not create a replacement export automatically. No persistent MCP job state or file bytes are retained. URL size, filename and expiry are not invented when the backend does not provide them.",
        annotations(
            title = "data/get_export_status",
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    pub async fn get_export_status(
        &self,
        context: RequestContext<RoleServer>,
        params: Parameters<StatusParams>,
    ) -> error::McpResult {
        if params.0.job_id.trim().is_empty() {
            return Err(ErrorData::invalid_params("job_id must not be empty", None));
        }
        let result = self
            .export_service
            .status(&context, &params.0.job_id)
            .await
            .map_err(from_anyhow)?;
        Ok(CallToolResult::structured(result))
    }
}
