use std::{fs::File, process::ExitCode};

use anyhow::{Context as AnyhowContext, Result};
use crossterm::style::Stylize;
use sift_rs::data_imports::v2::{
    Ch10Config, Ch10ParseErrorPolicy as ProtoCh10ParseErrorPolicy,
    CreateDataImportFromUploadRequest, CreateDataImportFromUploadResponse,
    data_import_service_client::DataImportServiceClient,
};

use crate::{
    cli::ImportCh10Args,
    cmd::{
        Context,
        import::{finish_import, utils::upload_gzipped_file},
    },
    util::{api::create_grpc_channel, tty::Output},
};

#[cfg(test)]
mod tests;

pub async fn run(ctx: Context, args: ImportCh10Args) -> Result<ExitCode> {
    let request = build_request(&args)?;
    let common = &args.common;

    if common.preview {
        let mut out = Output::new();
        out.line(format!("{}: {}", "Asset".green(), common.asset));
        if let Some(run) = &common.run {
            out.line(format!("{}: {run}", "Run".green()));
        }
        out.tip("Sift finds the channels during import, so there is nothing to preview")
            .print();
        return Ok(ExitCode::SUCCESS);
    }

    let file = File::open(&common.path).context("failed to open Chapter 10 file")?;
    let grpc_channel =
        create_grpc_channel(&ctx).context("failed to create grpc channel for Chapter 10 import")?;

    let CreateDataImportFromUploadResponse { upload_url, .. } =
        DataImportServiceClient::new(grpc_channel.clone())
            .create_data_import_from_upload(request)
            .await
            .context("error creating data import for Chapter 10")?
            .into_inner();

    let job_id = upload_gzipped_file(
        &ctx,
        &upload_url,
        file,
        &common.path,
        "application/octet-stream",
    )
    .await
    .context("failed to upload Chapter 10 file")?;

    finish_import(
        &ctx,
        grpc_channel,
        job_id,
        &common.asset,
        common.run.as_deref(),
        None,
        common.wait,
    )
    .await
}

fn build_request(args: &ImportCh10Args) -> Result<CreateDataImportFromUploadRequest> {
    if args.common.run_id.is_some() {
        anyhow::bail!("--run-id is not supported for Chapter 10 imports; use --run");
    }

    Ok(CreateDataImportFromUploadRequest {
        ch10_config: Some(Ch10Config {
            asset_name: args.common.asset.clone(),
            run_name: args.common.run.clone().unwrap_or_default(),
            scale_values: args.scale_values,
            parse_error_policy: ProtoCh10ParseErrorPolicy::from(args.parse_error_policy).into(),
        }),
        leave_run_open: args.common.leave_run_open,
        ..Default::default()
    })
}
