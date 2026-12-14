use super::*;

fn parse(value: serde_json::Value) -> Result<ExportDataRequest, String> {
    serde_json::from_value::<ExportParams>(value)
        .map_err(|error| error.to_string())?
        .into_request()
        .map_err(|error| error.message.to_string())
}
#[test]
fn validates_scope_and_time_before_backend_calls() {
    for value in [
        serde_json::json!({"run_ids":["run"],"asset_ids":["asset"]}),
        serde_json::json!({"asset_ids":["asset"]}),
        serde_json::json!({"channel_ids":["channel"],"start_time_unix_nanos":2,"end_time_unix_nanos":1}),
        serde_json::json!({"run_ids":[""]}),
        serde_json::json!({"run_ids":["run"],"start_time_unix_nanos":1}),
        serde_json::json!({"run_ids":["run"],"end_time_unix_nanos":2}),
        serde_json::json!({}),
    ] {
        assert!(parse(value).is_err());
    }
}
#[test]
fn preserves_nanoseconds_including_pre_epoch_times() {
    let request = parse(serde_json::json!({"channel_ids":["channel"],"start_time_unix_nanos":-1,"end_time_unix_nanos":1})).unwrap();
    let Some(TimeSelection::TimeRange(range)) = request.time_selection else {
        panic!("expected time range")
    };
    assert_eq!(
        range.start_time.unwrap(),
        Timestamp {
            seconds: -1,
            nanos: 999_999_999
        }
    );
    assert_eq!(
        range.stop_time.unwrap(),
        Timestamp {
            seconds: 0,
            nanos: 1
        }
    );
}

#[test]
fn adjacent_epoch_nanoseconds_survive_the_string_json_contract() {
    let wire = serde_json::to_string(&serde_json::json!({
        "channel_ids": ["channel"],
        "start_time_unix_nanos": "1794458193000000001",
        "end_time_unix_nanos": "1794458193000000002"
    }))
    .unwrap();
    let request = parse(serde_json::from_str(&wire).unwrap()).unwrap();
    let Some(TimeSelection::TimeRange(range)) = request.time_selection else {
        panic!("expected time range")
    };
    assert_eq!(
        range.start_time.unwrap(),
        Timestamp {
            seconds: 1794458193,
            nanos: 1
        }
    );
    assert_eq!(
        range.stop_time.unwrap(),
        Timestamp {
            seconds: 1794458193,
            nanos: 2
        }
    );
}

#[test]
fn preserves_the_existing_numeric_whole_second_contract() {
    let request = parse(serde_json::json!({
        "channel_ids": ["channel"],
        "start_time_unix_nanos": 1794458193000000000i64,
        "end_time_unix_nanos": 1794458194000000000i64
    }))
    .unwrap();
    let Some(TimeSelection::TimeRange(range)) = request.time_selection else {
        panic!("expected time range")
    };
    assert_eq!(
        range.start_time.unwrap(),
        Timestamp {
            seconds: 1794458193,
            nanos: 0
        }
    );
    assert_eq!(
        range.stop_time.unwrap(),
        Timestamp {
            seconds: 1794458194,
            nanos: 0
        }
    );
}

#[test]
fn rejects_invalid_or_out_of_range_decimal_bounds() {
    for value in [
        "",
        "NaN",
        "1.0",
        "1e9",
        " 1",
        "9223372036854775808",
        "-9223372036854775809",
    ] {
        assert!(parse(serde_json::json!({"channel_ids":["channel"],"start_time_unix_nanos":value,"end_time_unix_nanos":"1794458194000000000"})).is_err());
    }
}
#[test]
fn supports_optional_run_bounds_and_backend_options() {
    let request = parse(serde_json::json!({"run_ids":["run"],"options":{"split_export_by_run":true,"split_export_by_asset":true,"embed_channel_configs":true}})).unwrap();
    assert_eq!(request.output_format, ExportOutputFormat::Csv as i32);
    let options = request.export_options.unwrap();
    assert!(options.split_export_by_run);
    assert!(options.split_export_by_asset);
    assert!(options.embed_channel_configs);
    assert!(matches!(
        request.time_selection,
        Some(TimeSelection::RunsAndTimeRange(_))
    ));
}

#[test]
fn maps_parquet_to_the_backend_output_format() {
    let request = parse(serde_json::json!({"run_ids":["run"], "format":"parquet"})).unwrap();
    assert_eq!(request.output_format, ExportOutputFormat::Parquet as i32);
}

#[test]
fn rejects_options_ignored_by_the_csv_and_parquet_backend() {
    for option in [
        "combine_runs",
        "simplify_channel_names",
        "use_legacy_format",
    ] {
        for format in ["csv", "parquet"] {
            let error = parse(serde_json::json!({
                "run_ids": ["run"], "format": format, "options": {option: true}
            }))
            .unwrap_err();
            assert!(error.contains(option));
        }
    }
}
#[test]
fn rejects_pod_file_paths_sql_and_unknown_options() {
    assert!(parse(serde_json::json!({"run_ids":["run"],"output":"/tmp/file"})).is_err());
    assert!(parse(serde_json::json!({"run_ids":["run"],"sample_ms":100})).is_err());
}

#[test]
fn maps_typed_calculations_to_backend_references() {
    let request = parse(serde_json::json!({
        "channel_ids": ["channel"], "start_time_unix_nanos": 1, "end_time_unix_nanos": 2,
        "calculated_channel_configs": [{
            "name": "twice", "expression": "$x * 2", "units": "m",
            "channel_references": [{"channel_reference": "$x", "channel_id": "channel"}]
        }]
    }))
    .unwrap();
    let config = &request.calculated_channel_configs[0];
    assert_eq!(config.name, "twice");
    assert_eq!(config.units.as_deref(), Some("m"));
    assert_eq!(config.channel_references[0].channel_identifier, "channel");
    assert!(
        config.channel_references[0]
            .calculated_channel_reference
            .is_none()
    );
}

#[test]
fn rejects_ambiguous_and_unsupported_calculated_inputs() {
    for config in [
        serde_json::json!({"name":"", "expression":"$x", "channel_references":[]}),
        serde_json::json!({"name":"n", "expression":"", "channel_references":[]}),
        serde_json::json!({"name":"n", "expression":"$x", "channel_references":[{"channel_reference":"$x", "channel_id":""}]}),
        serde_json::json!({"name":"n", "expression":"$x", "channel_references":[{"channel_reference":"$x", "channel_id":"a"}, {"channel_reference":"$x", "channel_id":"b"}]}),
        serde_json::json!({"name":"n", "expression":"$x", "channel_references":[{"channel_reference":"$x", "calculated_channel_version_id":"saved"}]}),
    ] {
        assert!(
            parse(serde_json::json!({"run_ids":["run"], "calculated_channel_configs":[config]}))
                .is_err()
        );
    }
}

#[test]
fn uncertain_creation_errors_keep_check_before_retry_guidance() {
    for status in [
        tonic::Status::unavailable("connection lost"),
        tonic::Status::deadline_exceeded("timed out"),
        tonic::Status::cancelled("cancelled"),
        tonic::Status::unknown("lost response"),
        tonic::Status::internal("unknown write outcome"),
    ] {
        let error =
            creation_error(anyhow::Error::from(status).context(
                "failed to create export; do not automatically repeat an ambiguous creation",
            ));
        assert!(
            error
                .message
                .contains("Do not automatically repeat export creation")
        );
        let data = error.data.unwrap();
        assert_eq!(data["retry_safe"], false);
        assert!(
            data["guidance"]
                .as_str()
                .unwrap()
                .contains("Do not automatically repeat export creation")
        );
        assert!(
            !data["guidance"]
                .as_str()
                .unwrap()
                .contains("before trying again")
        );
        assert!(!error.message.contains("before trying again"));
    }
}

#[tokio::test]
async fn registers_export_tools_only_on_the_http_router() {
    use rmcp::ServerHandler;
    let (client, _server) = tokio::io::duplex(1024);
    let channel = crate::test_util::grpc::memory_grpc_channel(client).await;
    let server = SiftMcpHttpServer::new(
        crate::SimpleGrpcChannelProvider::new(channel),
        "https://app.invalid".into(),
        None,
        crate::FeatureFlags::default(),
    );
    for tool in ["export_data", "get_export_status"] {
        assert!(server.get_tool(tool).is_some());
        assert!(!server.core.tool_router.has_route(tool));
    }
    let tool = server.get_tool("export_data").unwrap();
    let schema = serde_json::to_value(tool.input_schema).unwrap();
    for option in [
        "combine_runs",
        "simplify_channel_names",
        "use_legacy_format",
    ] {
        assert!(
            schema["$defs"]["Options"]["properties"]
                .get(option)
                .is_none()
        );
    }
    let reference = &schema["$defs"]["ChannelReference"];
    assert_eq!(
        reference["properties"]["channel_identifier"]["type"],
        "string"
    );
    assert!(reference["properties"].get("channel_id").is_none());
    assert_eq!(reference["additionalProperties"], false);
    assert!(schema["$defs"]["CalculatedChannel"]["properties"]["expression"].is_object());
    assert_eq!(
        schema["$defs"]["CalculatedChannel"]["properties"]["channel_references"]["minItems"],
        1
    );
    let nanos_schema = &schema["$defs"]["UnixNanos"]["anyOf"];
    assert!(
        nanos_schema
            .as_array()
            .unwrap()
            .iter()
            .any(|schema| schema["type"] == "string")
    );
    assert!(
        nanos_schema
            .as_array()
            .unwrap()
            .iter()
            .any(|schema| schema["type"] == "integer")
    );
    for local in ["get_data", "sql", "upload_dataset", "check_for_updates"] {
        assert!(server.get_tool(local).is_none());
    }
}

fn invalid_preflight_requests() -> Vec<(serde_json::Value, &'static str)> {
    vec![
        (
            serde_json::json!({
                "run_ids":["run"], "channel_ids":["channel"],
                "calculated_channel_configs":[{"name":"constant", "expression":"1", "channel_references":[]}]
            }),
            "channel_references must not be empty",
        ),
        (
            serde_json::json!({
                "run_ids":["run"], "calculated_channel_configs":[
                    {"name":"same", "expression":"$x", "channel_references":[{"channel_reference":"$x","channel_identifier":"channel"}]},
                    {"name":"same", "expression":"$x * 2", "channel_references":[{"channel_reference":"$x","channel_identifier":"channel"}]}
                ]
            }),
            "give each expression a unique name",
        ),
        (
            serde_json::json!({
                "asset_ids":["asset"], "start_time_unix_nanos":1, "end_time_unix_nanos":2,
                "options":{"split_export_by_run":true}
            }),
            "split_export_by_run requires run_ids",
        ),
        (
            serde_json::json!({
                "channel_ids":["channel"], "start_time_unix_nanos":1, "end_time_unix_nanos":2,
                "options":{"split_export_by_asset":true}
            }),
            "split_export_by_asset currently requires run_ids or asset_ids",
        ),
    ]
}

#[test]
fn rejects_duplicate_output_names_and_impossible_split_scopes() {
    for (value, expected) in invalid_preflight_requests() {
        let error = serde_json::from_value::<ExportParams>(value)
            .unwrap()
            .into_request()
            .unwrap_err();
        assert_eq!(error.code, rmcp::model::ErrorCode::INVALID_PARAMS);
        assert!(error.message.contains(expected));
    }
}

#[test]
fn supports_asset_split_and_keeps_distinct_output_names() {
    let request = parse(serde_json::json!({
        "asset_ids":["asset"], "start_time_unix_nanos":1, "end_time_unix_nanos":2,
        "options":{"split_export_by_asset":true},
        "calculated_channel_configs":[
            {"name":"Name", "expression":"$x", "channel_references":[{"channel_reference":"$x","channel_identifier":"channel"}]},
            {"name":"name", "expression":"$x * 2", "channel_references":[{"channel_reference":"$x","channel_identifier":"channel"}]},
            {"name":" name ", "expression":"$x * 3", "channel_references":[{"channel_reference":"$x","channel_identifier":"channel"}]},
            {"name":"name,with{characters}", "expression":"$x * 4", "channel_references":[{"channel_reference":"$x","channel_identifier":"channel"}]}
        ]
    }))
    .unwrap();
    assert!(request.export_options.unwrap().split_export_by_asset);
    assert_eq!(
        request
            .calculated_channel_configs
            .iter()
            .map(|config| config.name.as_str())
            .collect::<Vec<_>>(),
        ["Name", "name", " name ", "name,with{characters}"]
    );
    assert!(
        request
            .calculated_channel_configs
            .iter()
            .all(|config| config.channel_references.len() == 1)
    );
}

#[test]
fn known_creation_rejections_keep_the_original_mapped_status() {
    let context = "failed to create export; do not automatically repeat an ambiguous creation";
    for code in [
        tonic::Code::InvalidArgument,
        tonic::Code::OutOfRange,
        tonic::Code::NotFound,
        tonic::Code::AlreadyExists,
        tonic::Code::PermissionDenied,
        tonic::Code::Unauthenticated,
        tonic::Code::FailedPrecondition,
        tonic::Code::Unimplemented,
    ] {
        let status = tonic::Status::new(code, "definite rejection");
        let expected = from_anyhow(status.clone().into());
        let actual = creation_error(anyhow::Error::from(status).context(context));
        assert_eq!(actual.code, expected.code, "{code:?}");
        assert_eq!(actual.message, expected.message, "{code:?}");
        assert_eq!(actual.data, expected.data, "{code:?}");
        assert!(!actual.message.contains("ambiguous"), "{code:?}");
    }
    let invalid = creation_error(
        anyhow::Error::from(tonic::Status::invalid_argument("bad window")).context(context),
    );
    assert_eq!(invalid.code, rmcp::model::ErrorCode::INVALID_PARAMS);
    assert!(invalid.message.contains("bad window"));
    assert!(!invalid.message.contains("ambiguous"));
    assert!(invalid.data.is_none());
    let denied = creation_error(
        anyhow::Error::from(tonic::Status::permission_denied("not allowed")).context(context),
    );
    let data = denied.data.unwrap();
    assert_eq!(data["status"], "stopped");
    assert_eq!(data["reason"], "PermissionDenied");
    assert!(
        data["guidance"]
            .as_str()
            .unwrap()
            .contains("lacks permission")
    );
    assert!(data.get("retry_safe").is_none());
    assert!(!denied.message.contains("job"));
    assert!(!data["guidance"].as_str().unwrap().contains("narrow"));
}

#[test]
fn unclassified_creation_errors_keep_unknown_outcome_guidance() {
    let error = creation_error(anyhow::anyhow!(
        "backend returned neither a job ID nor a URL"
    ));
    assert!(error.message.contains("backend returned neither"));
    let data = error.data.unwrap();
    assert_eq!(data["retry_safe"], false);
    assert!(
        data["guidance"]
            .as_str()
            .unwrap()
            .contains("verify existing jobs")
    );
}

#[tokio::test]
async fn preflight_rejections_do_not_call_the_export_backend() {
    use crate::test_util::{grpc::memory_grpc_channel, request_context};
    use sift_rs::exports::v1::{
        ExportDataResponse, GetDownloadUrlRequest, GetDownloadUrlResponse,
        export_service_server::{ExportService as ExportRpc, ExportServiceServer},
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tonic::{Request, Response, Status, transport::Server};
    struct Backend(Arc<AtomicUsize>);
    #[tonic::async_trait]
    impl ExportRpc for Backend {
        async fn export_data(
            &self,
            _: Request<ExportDataRequest>,
        ) -> Result<Response<ExportDataResponse>, Status> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Response::new(ExportDataResponse {
                job_id: "unexpected".into(),
                ..Default::default()
            }))
        }
        async fn get_download_url(
            &self,
            _: Request<GetDownloadUrlRequest>,
        ) -> Result<Response<GetDownloadUrlResponse>, Status> {
            Err(Status::unimplemented("not used by preflight"))
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let backend = Backend(calls.clone());
    let (client, server) = tokio::io::duplex(8192);
    let channel = memory_grpc_channel(client).await;
    let task = tokio::spawn(async move {
        Server::builder()
            .add_service(ExportServiceServer::new(backend))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(server)))
            .await
            .unwrap();
    });
    let server = SiftMcpHttpServer::new(
        crate::SimpleGrpcChannelProvider::new(channel),
        "https://app.invalid".into(),
        None,
        crate::FeatureFlags::default(),
    );
    for (value, expected) in invalid_preflight_requests() {
        let params = serde_json::from_value::<ExportParams>(value).unwrap();
        let error = server
            .export_data(request_context(), Parameters(params))
            .await
            .unwrap_err();
        assert_eq!(error.code, rmcp::model::ErrorCode::INVALID_PARAMS);
        assert!(error.message.contains(expected));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    task.abort();
}

#[test]
fn canonical_and_legacy_reference_fields_map_to_the_same_backend_identifier() {
    for field in ["channel_identifier", "channel_id"] {
        let request = parse(serde_json::json!({
            "run_ids":["run"], "calculated_channel_configs":[{
                "name":"twice", "expression":"$x * 2", "units":"m",
                "channel_references":[{"channel_reference":"$x", field:"channel"}]
            }]
        }))
        .unwrap();
        assert_eq!(
            request.calculated_channel_configs[0].channel_references[0].channel_identifier,
            "channel"
        );
        assert_eq!(
            request.calculated_channel_configs[0].units.as_deref(),
            Some("m")
        );
    }
    assert!(parse(serde_json::json!({
        "run_ids":["run"], "calculated_channel_configs":[{
            "name":"twice", "expression":"$x * 2",
            "channel_references":[{"channel_reference":"$x", "channel_identifier":"a", "channel_id":"b"}]
        }]
    })).is_err());

    let error = parse(serde_json::json!({
        "run_ids":["run"], "calculated_channel_configs":[{
            "name":"twice", "expression":"$x * 2",
            "channel_references":[{"channel_reference":"$x", "channel_identifier":" "}]
        }]
    }))
    .unwrap_err();
    assert!(error.contains("channel_identifier must not be blank"));
    assert!(!error.contains("calculated_channel_version_id"));
}

#[tokio::test]
async fn status_tool_validates_arguments_before_looking_up_the_job() {
    use crate::test_util::{grpc::memory_grpc_channel, request_context};
    use rmcp::ServerHandler;
    use sift_rs::jobs::v1::{
        CancelJobRequest, CancelJobResponse, Job, JobStatus, JobType, ListJobsRequest,
        ListJobsResponse, RetryJobRequest, RetryJobResponse,
        job_service_server::{JobService, JobServiceServer},
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tonic::{Request, Response, Status, transport::Server};

    struct Backend(Arc<AtomicUsize>);
    #[tonic::async_trait]
    impl JobService for Backend {
        async fn list_jobs(
            &self,
            request: Request<ListJobsRequest>,
        ) -> Result<Response<ListJobsResponse>, Status> {
            assert_eq!(request.get_ref().page_size, 1);
            assert_eq!(request.get_ref().filter, "job_id == \"job-1\"");
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Response::new(ListJobsResponse {
                jobs: vec![Job {
                    job_id: "job-1".into(),
                    job_type: JobType::DataExport as i32,
                    job_status: JobStatus::Running as i32,
                    ..Default::default()
                }],
                ..Default::default()
            }))
        }
        async fn cancel_job(
            &self,
            _: Request<CancelJobRequest>,
        ) -> Result<Response<CancelJobResponse>, Status> {
            Err(Status::unimplemented("not used by status"))
        }
        async fn retry_job(
            &self,
            _: Request<RetryJobRequest>,
        ) -> Result<Response<RetryJobResponse>, Status> {
            Err(Status::unimplemented("not used by status"))
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let backend = Backend(calls.clone());
    let (client, transport) = tokio::io::duplex(8192);
    let channel = memory_grpc_channel(client).await;
    let task = tokio::spawn(async move {
        Server::builder()
            .add_service(JobServiceServer::new(backend))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(transport)))
            .await
            .unwrap();
    });
    let server = SiftMcpHttpServer::new(
        crate::SimpleGrpcChannelProvider::new(channel),
        "https://app.invalid".into(),
        None,
        crate::FeatureFlags::default(),
    );
    for arguments in [
        serde_json::json!({"job_id":""}),
        serde_json::json!({"job_id":" \t"}),
    ] {
        let mut request = rmcp::model::CallToolRequestParams::new("get_export_status");
        request.arguments = Some(arguments.as_object().unwrap().clone());
        let error = server
            .call_tool(request, request_context())
            .await
            .unwrap_err();
        assert_eq!(error.code, rmcp::model::ErrorCode::INVALID_PARAMS);
    }
    for (arguments, expected) in [
        (serde_json::json!({}), "missing field"),
        (serde_json::json!({"job_id":null}), "invalid type"),
    ] {
        let mut request = rmcp::model::CallToolRequestParams::new("get_export_status");
        request.arguments = Some(arguments.as_object().unwrap().clone());
        let response = server.call_tool(request, request_context()).await.unwrap();
        let rmcp::model::CallToolResponse::Complete(result) = response else {
            panic!("expected an immediate parameter error");
        };
        assert_eq!(result.is_error, Some(true));
        let result = serde_json::to_value(result).unwrap();
        let message = result["content"][0]["text"].as_str().unwrap();
        assert!(message.contains("failed to deserialize parameters"));
        assert!(message.contains(expected));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let mut request = rmcp::model::CallToolRequestParams::new("get_export_status");
    request.arguments = Some(
        serde_json::json!({"job_id":"job-1"})
            .as_object()
            .unwrap()
            .clone(),
    );
    let response = server.call_tool(request, request_context()).await.unwrap();
    let rmcp::model::CallToolResponse::Complete(result) = response else {
        panic!("expected an immediate status result");
    };
    let result = result.structured_content.unwrap();
    assert_eq!(result["job_id"], "job-1");
    assert_eq!(result["status"], "pending");
    assert_eq!(result["retry_after_seconds"], 5);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    task.abort();
}
