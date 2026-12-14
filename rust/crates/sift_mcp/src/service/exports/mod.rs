use std::sync::Arc;

use anyhow::{Context, Result, bail};
use rmcp::{RoleServer, service::RequestContext};
use serde_json::{Value, json};
use sift_rs::{
    exports::v1::{
        ExportDataRequest, GetDownloadUrlRequest, export_service_client::ExportServiceClient,
    },
    jobs::v1::{
        JobStatus, JobType, ListJobsRequest, job_service_client::JobServiceClient,
        job_status_details,
    },
};
use tonic::Status;

use crate::{
    grpc::GrpcChannelProvider,
    policy::{RetryPolicy, once, with_retry},
};

#[cfg(test)]
mod test;

/// Suggested client delay between status lookups, not an estimate of job completion time.
const RETRY_AFTER_SECONDS: u64 = 5;

#[derive(Clone)]
pub struct ExportService {
    channel_provider: Arc<dyn GrpcChannelProvider>,
    policy: RetryPolicy,
}

impl ExportService {
    pub fn new(channel_provider: Arc<dyn GrpcChannelProvider>, policy: RetryPolicy) -> Self {
        Self {
            channel_provider,
            policy,
        }
    }

    /// Creating an export may create a durable job, so an ambiguous failure is not retried.
    pub async fn export(
        &self,
        context: &RequestContext<RoleServer>,
        request: ExportDataRequest,
    ) -> Result<Value> {
        let mut client = ExportServiceClient::new(self.channel_provider.get(context));
        let response = once(|| client.export_data(request))
            .await
            .context("failed to create export; do not automatically repeat an ambiguous creation")?
            .into_inner();
        if response.presigned_url.is_empty() && response.job_id.is_empty() {
            bail!(
                "backend returned neither an export job ID nor a download URL; do not repeat creation automatically"
            );
        }
        let mut result = if response.presigned_url.is_empty() {
            json!({"status": "pending", "job_id": response.job_id, "next_tool": "get_export_status", "retry_after_seconds": RETRY_AFTER_SECONDS})
        } else {
            json!({"status": "ready", "download": {"url": response.presigned_url, "method": "GET"}})
        };
        if !response.job_id.is_empty() {
            result["job_id"] = json!(response.job_id);
        }
        if !response.service_message.is_empty() {
            result["service_message"] = json!(response.service_message);
        }
        Ok(result)
    }

    pub async fn status(
        &self,
        context: &RequestContext<RoleServer>,
        job_id: &str,
    ) -> Result<Value> {
        if job_id.trim().is_empty() {
            bail!("job_id must not be empty");
        }
        // The unique ID filter makes this a bounded lookup, not a walk over the job catalog.
        let request = ListJobsRequest {
            page_size: 1,
            filter: format!("job_id == {}", serde_json::to_string(job_id)?),
            ..Default::default()
        };
        let response = with_retry(&self.policy, || {
            let mut client = JobServiceClient::new(self.channel_provider.get(context));
            let request = request.clone();
            async move { client.list_jobs(request).await }
        })
        .await
        .context("failed to retrieve export status")?
        .into_inner();
        let job = response
            .jobs
            .into_iter()
            .find(|job| job.job_id == job_id)
            .ok_or_else(|| Status::not_found("export job not found or not accessible"))?;
        if job.job_type != JobType::DataExport as i32 {
            return Err(Status::invalid_argument("job_id does not identify an export job").into());
        }
        let status = JobStatus::try_from(job.job_status).unwrap_or(JobStatus::Unspecified);
        let state = match status {
            JobStatus::Created | JobStatus::Running => "pending",
            JobStatus::Finished => "finished",
            JobStatus::Failed => "failed",
            JobStatus::Cancelled => "cancelled",
            JobStatus::CancelRequested => "cancel_requested",
            JobStatus::Unspecified => "unknown",
        };
        let mut result = json!({"job_id": job_id, "status": state});
        if matches!(
            status,
            JobStatus::Created | JobStatus::Running | JobStatus::CancelRequested
        ) {
            result["retry_after_seconds"] = json!(RETRY_AFTER_SECONDS);
        }
        if let Some(job_status_details::Status::DataExport(details)) =
            job.job_status_details.and_then(|details| details.status)
            && !details.error_message.is_empty()
        {
            result["error_message"] = json!(details.error_message);
        }
        if status != JobStatus::Finished {
            return Ok(result);
        }
        let download = with_retry(&self.policy, || {
            let mut client = ExportServiceClient::new(self.channel_provider.get(context));
            let request = GetDownloadUrlRequest {
                job_id: job_id.to_owned(),
            };
            async move { client.get_download_url(request).await }
        })
        .await;
        match download {
            Ok(response) if !response.get_ref().presigned_url.is_empty() => {
                let response = response.into_inner();
                result["status"] = json!("ready");
                result["download"] = json!({"url": response.presigned_url, "method": "GET"});
                if !response.service_message.is_empty() {
                    result["service_message"] = json!(response.service_message);
                }
            }
            Ok(_) => {
                result["download_error"] =
                    json!({"message": "backend returned an empty download URL"});
                result["guidance"] = json!(
                    "Keep job_id. Resolve the download error before checking again; do not create a replacement export."
                );
            }
            Err(error) => {
                // The job already exists. Keep its handle even when link retrieval fails.
                tracing::warn!(
                    job_id,
                    grpc_code = ?error.code(),
                    error = %error.message(),
                    "export download URL lookup failed"
                );
                result["download_error"] = json!({"code": format!("{:?}", error.code()), "message": error.message(), "retry_automatically": false});
                result["guidance"] = json!(
                    "Keep job_id. Do not retry in this prompt or create a replacement export; resolve the download error first."
                );
            }
        }
        Ok(result)
    }
}
