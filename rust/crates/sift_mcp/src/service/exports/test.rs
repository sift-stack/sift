use std::sync::{Arc, Mutex};

use sift_rs::{
    exports::v1::{
        ExportDataRequest, ExportDataResponse, GetDownloadUrlRequest, GetDownloadUrlResponse,
        export_service_server::{ExportService as ExportServiceRpc, ExportServiceServer},
    },
    jobs::v1::{
        CancelJobRequest, CancelJobResponse, Job, JobStatus, JobType, ListJobsRequest,
        ListJobsResponse, RetryJobRequest, RetryJobResponse,
        job_service_server::{JobService, JobServiceServer},
    },
};
use tonic::{
    Request, Response, Status, service::interceptor::InterceptedService, transport::Server,
};

use super::ExportService;
use crate::{
    GrpcChannel, GrpcChannelProvider, grpc_channel,
    policy::RetryPolicy,
    test_util::{grpc::memory_grpc_channel, request_context},
};

struct State {
    creation: Result<ExportDataResponse, Status>,
    job: Option<Job>,
    download: Result<GetDownloadUrlResponse, Status>,
    calls: Vec<(String, String)>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            creation: Ok(ExportDataResponse {
                job_id: "job-1".into(),
                service_message: "one channel excluded".into(),
                ..Default::default()
            }),
            job: Some(Job {
                job_id: "job-1".into(),
                job_type: JobType::DataExport as i32,
                job_status: JobStatus::Running as i32,
                ..Default::default()
            }),
            download: Ok(GetDownloadUrlResponse {
                presigned_url: "https://storage.invalid/result.zip?signature=placeholder".into(),
                ..Default::default()
            }),
            calls: vec![],
        }
    }
}
#[derive(Clone)]
struct Backend(Arc<Mutex<State>>);
fn auth<T>(request: &Request<T>) -> String {
    request
        .metadata()
        .get("authorization")
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned()
}
#[tonic::async_trait]
impl ExportServiceRpc for Backend {
    async fn export_data(
        &self,
        request: Request<ExportDataRequest>,
    ) -> Result<Response<ExportDataResponse>, Status> {
        let mut state = self.0.lock().unwrap();
        state.calls.push(("create".into(), auth(&request)));
        state.creation.clone().map(Response::new)
    }
    async fn get_download_url(
        &self,
        request: Request<GetDownloadUrlRequest>,
    ) -> Result<Response<GetDownloadUrlResponse>, Status> {
        assert_eq!(request.get_ref().job_id, "job-1");
        let mut state = self.0.lock().unwrap();
        state.calls.push(("download".into(), auth(&request)));
        state.download.clone().map(Response::new)
    }
}
#[tonic::async_trait]
impl JobService for Backend {
    async fn list_jobs(
        &self,
        request: Request<ListJobsRequest>,
    ) -> Result<Response<ListJobsResponse>, Status> {
        assert_eq!(request.get_ref().page_size, 1);
        assert_eq!(request.get_ref().filter, "job_id == \"job-1\"");
        let mut state = self.0.lock().unwrap();
        state.calls.push(("status".into(), auth(&request)));
        Ok(Response::new(ListJobsResponse {
            jobs: state.job.clone().into_iter().collect(),
            ..Default::default()
        }))
    }
    async fn cancel_job(
        &self,
        _: Request<CancelJobRequest>,
    ) -> Result<Response<CancelJobResponse>, Status> {
        Err(Status::unimplemented("not part of hosted export"))
    }
    async fn retry_job(
        &self,
        _: Request<RetryJobRequest>,
    ) -> Result<Response<RetryJobResponse>, Status> {
        Err(Status::unimplemented("not part of hosted export"))
    }
}
struct CallerProvider(GrpcChannel);
impl GrpcChannelProvider for CallerProvider {
    fn get(&self, context: &rmcp::service::RequestContext<rmcp::RoleServer>) -> GrpcChannel {
        let header = context
            .extensions
            .get::<http::request::Parts>()
            .unwrap()
            .headers["authorization"]
            .to_str()
            .unwrap()
            .to_owned();
        grpc_channel(InterceptedService::new(
            self.0.clone(),
            move |mut request: Request<()>| {
                request
                    .metadata_mut()
                    .insert("authorization", header.parse().unwrap());
                Ok(request)
            },
        ))
    }
}
fn caller(key: &str) -> rmcp::service::RequestContext<rmcp::RoleServer> {
    let mut context = request_context();
    let (parts, _) = http::Request::builder()
        .header("authorization", key)
        .body(())
        .unwrap()
        .into_parts();
    context.extensions.insert(parts);
    context
}
async fn setup(
    state: State,
) -> (
    ExportService,
    Arc<Mutex<State>>,
    tokio::task::JoinHandle<()>,
) {
    let state = Arc::new(Mutex::new(state));
    let backend = Backend(Arc::clone(&state));
    let (client, server) = tokio::io::duplex(8192);
    let channel = memory_grpc_channel(client).await;
    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(ExportServiceServer::new(backend.clone()))
            .add_service(JobServiceServer::new(backend))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(server)))
            .await
            .unwrap();
    });
    let service = ExportService::new(
        Arc::new(CallerProvider(channel)),
        RetryPolicy {
            max_attempts: 3,
            base_backoff_ms: 0,
        },
    );
    (service, state, handle)
}

#[tokio::test]
async fn preserves_pending_job_and_backend_exclusion_message() {
    let (service, _, handle) = setup(State::default()).await;
    let result = service
        .export(&caller("Bearer A"), ExportDataRequest::default())
        .await
        .unwrap();
    assert_eq!(result["status"], "pending");
    assert_eq!(result["job_id"], "job-1");
    assert_eq!(result["retry_after_seconds"], 5);
    assert_eq!(result["service_message"], "one channel excluded");
    handle.abort();
}
#[tokio::test]
async fn does_not_retry_creation_after_unavailable() {
    let (service, state, handle) = setup(State {
        creation: Err(Status::unavailable("ambiguous")),
        ..State::default()
    })
    .await;
    assert!(
        service
            .export(&caller("Bearer A"), ExportDataRequest::default())
            .await
            .is_err()
    );
    assert_eq!(state.lock().unwrap().calls.len(), 1);
    handle.abort();
}
#[tokio::test]
async fn rejects_a_backend_success_with_no_recoverable_handle_without_repeating_creation() {
    let (service, state, handle) = setup(State {
        creation: Ok(ExportDataResponse::default()),
        ..State::default()
    })
    .await;
    let error = service
        .export(&caller("Bearer A"), ExportDataRequest::default())
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("neither an export job ID nor a download URL")
    );
    assert_eq!(state.lock().unwrap().calls.len(), 1);
    handle.abort();
}
#[tokio::test]
async fn synchronous_export_returns_download_without_local_file() {
    let (service, _, handle) = setup(State {
        creation: Ok(ExportDataResponse {
            presigned_url: "https://storage.invalid/ready.zip".into(),
            ..Default::default()
        }),
        ..State::default()
    })
    .await;
    let result = service
        .export(&caller("Bearer A"), ExportDataRequest::default())
        .await
        .unwrap();
    assert_eq!(result["status"], "ready");
    assert_eq!(result["download"]["method"], "GET");
    assert!(result.get("job_id").is_none());
    assert!(result.get("retry_after_seconds").is_none());
    handle.abort();
}
#[tokio::test]
async fn ready_job_keeps_id_when_download_lookup_is_denied() {
    let mut state = State::default();
    state.job.as_mut().unwrap().job_status = JobStatus::Finished as i32;
    state.download = Err(Status::permission_denied("download denied"));
    let (service, _, handle) = setup(state).await;
    let result = service.status(&caller("Bearer A"), "job-1").await.unwrap();
    assert_eq!(result["status"], "finished");
    assert_eq!(result["job_id"], "job-1");
    assert!(result.get("download_error").is_some());
    assert_eq!(result["download_error"]["code"], "PermissionDenied");
    assert_eq!(result["download_error"]["retry_automatically"], false);
    assert!(result["guidance"].as_str().unwrap().contains("Keep job_id"));
    assert!(
        result["guidance"]
            .as_str()
            .unwrap()
            .contains("Do not retry")
    );
    assert!(result.get("download").is_none());
    handle.abort();
}
#[tokio::test]
async fn callers_are_resolved_for_each_rpc_on_the_shared_transport() {
    let mut state = State::default();
    state.job.as_mut().unwrap().job_status = JobStatus::Finished as i32;
    let (service, state, handle) = setup(state).await;
    let a = caller("Bearer A");
    let b = caller("Bearer B");
    let (a, b) = tokio::join!(service.status(&a, "job-1"), service.status(&b, "job-1"));
    assert_eq!(a.unwrap()["status"], "ready");
    assert_eq!(b.unwrap()["status"], "ready");
    let calls = &state.lock().unwrap().calls;
    for key in ["Bearer A", "Bearer B"] {
        assert!(calls.contains(&("status".into(), key.into())));
        assert!(calls.contains(&("download".into(), key.into())));
    }
    handle.abort();
}
#[tokio::test]
async fn pending_and_failed_jobs_never_fetch_downloads() {
    for (status, expected) in [
        (JobStatus::Created, "pending"),
        (JobStatus::Running, "pending"),
        (JobStatus::CancelRequested, "cancel_requested"),
        (JobStatus::Failed, "failed"),
        (JobStatus::Cancelled, "cancelled"),
        (JobStatus::Unspecified, "unknown"),
    ] {
        let mut state = State::default();
        state.job.as_mut().unwrap().job_status = status as i32;
        let (service, state, handle) = setup(state).await;
        let result = service.status(&caller("Bearer A"), "job-1").await.unwrap();
        assert_eq!(result["status"], expected);
        if matches!(
            status,
            JobStatus::Created | JobStatus::Running | JobStatus::CancelRequested
        ) {
            assert_eq!(result["retry_after_seconds"], 5);
        } else {
            assert!(result.get("retry_after_seconds").is_none());
        }
        assert_eq!(state.lock().unwrap().calls.len(), 1);
        handle.abort();
    }
}

#[tokio::test]
async fn failed_job_preserves_the_backend_failure_message() {
    let mut state = State::default();
    let job = state.job.as_mut().unwrap();
    job.job_status = JobStatus::Failed as i32;
    job.job_status_details = Some(sift_rs::jobs::v1::JobStatusDetails {
        status: Some(sift_rs::jobs::v1::job_status_details::Status::DataExport(
            sift_rs::jobs::v1::DataExportStatusDetails {
                error_message: "export exceeded backend limit".into(),
            },
        )),
    });
    let (service, _, handle) = setup(state).await;
    let result = service.status(&caller("Bearer A"), "job-1").await.unwrap();
    assert_eq!(result["error_message"], "export exceeded backend limit");
    handle.abort();
}

#[tokio::test]
async fn refuses_missing_or_non_export_jobs_without_requesting_a_link() {
    let mut wrong_type = State::default();
    wrong_type.job.as_mut().unwrap().job_type = JobType::RuleEvaluation as i32;
    for state in [
        State {
            job: None,
            ..State::default()
        },
        wrong_type,
    ] {
        let (service, state, handle) = setup(state).await;
        assert!(service.status(&caller("Bearer A"), "job-1").await.is_err());
        assert_eq!(state.lock().unwrap().calls.len(), 1);
        handle.abort();
    }
}
