use crate::test_util::{
    grpc::memory_grpc_channel,
    mock::{
        reports::v1::MockReportServiceImpl, rule_evaluation::v1::MockRuleEvaluationServiceImpl,
    },
};
use rmcp::{handler::server::wrapper::Parameters, model::ErrorCode};
use sift_rs::{
    reports::v1::{
        GetReportResponse, ListReportRuleSummariesResponse, ListReportsResponse, Report,
        ReportRuleStatus, ReportRuleSummary, UpdateReportResponse,
        report_service_server::ReportServiceServer,
    },
    rule_evaluation::v1::{
        EvaluateRulesResponse, rule_evaluation_service_server::RuleEvaluationServiceServer,
    },
};
use tokio::task::JoinHandle;
use tonic::{Response, Status, transport::Server};

use super::{CreateReportItem, ReportListParams, ReportRuleSummaryListParams};

mod bulk {
    use super::*;
    use serde_json::{Value, json};

    async fn call(server: &SiftMcpCore, value: Value) -> crate::error::McpResult {
        server
            .update_report(
                crate::test_util::request_context(),
                Parameters(serde_json::from_value(value).unwrap()),
            )
            .await
    }
    fn item(id: &str) -> Value {
        json!({"report_id": id, "metadata": []})
    }
    fn body(result: rmcp::model::CallToolResult) -> Value {
        result.structured_content.unwrap()
    }

    #[tokio::test]
    async fn selected_subset_writes_only_selected_items() {
        let mut mock = MockReportServiceImpl::new();
        mock.expect_update_report()
            .times(1)
            .withf(|req| req.get_ref().report.as_ref().unwrap().report_id == "selected")
            .returning(|_| Ok(Response::new(UpdateReportResponse {})));
        mock.expect_get_report().times(1).returning(|_| {
            Ok(Response::new(GetReportResponse {
                report: Some(Report {
                    report_id: "selected".into(),
                    ..Default::default()
                }),
            }))
        });
        let (server, handle) = server_with_mock(mock).await;
        let body = body(
            call(
                &server,
                json!({"items": [item("skip"), item("selected")], "selected_indices": [1]}),
            )
            .await
            .unwrap(),
        );
        assert_eq!(body["successes"][0]["index"], 1);
        assert_eq!(body["not_selected"], json!([0]));
        handle.abort();
    }

    #[tokio::test]
    async fn a_failed_read_after_a_committed_update_is_an_unknown_outcome() {
        let mut mock = MockReportServiceImpl::new();
        mock.expect_update_report()
            .times(1)
            .returning(|_| Ok(Response::new(UpdateReportResponse {})));
        mock.expect_get_report()
            .times(1)
            .returning(|_| Err(Status::not_found("deleted after the update")));
        let (server, handle) = server_with_mock(mock).await;
        let body = body(call(&server, json!({"items": [item("r1")]})).await.unwrap());
        assert_eq!(body["failures"][0]["error"]["code"], -32002);
        assert_eq!(body["failures"][0]["outcome_unknown"], true);
        handle.abort();
    }

    #[tokio::test]
    async fn invalid_duplicate_and_missing_chat_mask_fail_before_rpc() {
        let (server, handle) = server_with_mock(MockReportServiceImpl::new()).await;
        let server = server.with_require_selection(true);
        for items in [
            json!([item("a"), item("a")]),
            json!([item("a"), item(" ")]),
            json!([{"report_id": "a", "metadata": [], "unknown": true}]),
        ] {
            let error = call(&server, json!({"items": items, "selected_indices": [0]}))
                .await
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::INVALID_PARAMS);
        }
        let error = call(&server, json!({"items": [item("a")]}))
            .await
            .unwrap_err();
        assert!(error.message.contains("nothing was written"));
        handle.abort();
    }
}

use crate::{
    server::SiftMcpCore,
    tool::common::test_support::{content_texts, structured_field},
};

fn create_report_params() -> CreateReportItem {
    CreateReportItem {
        run_id: "run-1".into(),
        name: "nightly report".into(),
        organization_id: None,
        metadata: None,
        report_template_id: None,
        description: None,
        rule_ids: None,
        rule_client_keys: None,
        rule_version_ids: None,
    }
}

async fn server_with_mock(mock: MockReportServiceImpl) -> (SiftMcpCore, JoinHandle<()>) {
    let (client, server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;

    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(ReportServiceServer::new(mock))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(server)))
            .await
            .unwrap();
    });

    (
        SiftMcpCore::new(
            crate::SimpleGrpcChannelProvider::shared(channel),
            String::from("https://app.test.local"),
            true,
            true,
        ),
        handle,
    )
}

async fn server_with_dual_mocks(
    report_mock: MockReportServiceImpl,
    eval_mock: MockRuleEvaluationServiceImpl,
) -> (SiftMcpCore, JoinHandle<()>) {
    let (client, server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;

    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(ReportServiceServer::new(report_mock))
            .add_service(RuleEvaluationServiceServer::new(eval_mock))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(server)))
            .await
            .unwrap();
    });

    (
        SiftMcpCore::new(
            crate::SimpleGrpcChannelProvider::shared(channel),
            String::from("https://app.test.local"),
            true,
            true,
        ),
        handle,
    )
}

fn report_params(filter: &str, limit: Option<u32>) -> Parameters<ReportListParams> {
    Parameters(ReportListParams {
        filter: filter.into(),
        order_by: None,
        limit,
        organization_id: None,
    })
}

#[tokio::test]
async fn list_reports_returns_single_page() {
    let mut report_mock = MockReportServiceImpl::new();
    report_mock
        .expect_list_reports()
        .withf(|req| req.get_ref().filter == "name == \"nightly\"")
        .returning(|_| {
            Ok(Response::new(ListReportsResponse {
                reports: vec![Report {
                    report_id: "rep1".into(),
                    name: "nightly".into(),
                    ..Default::default()
                }],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(report_mock).await;

    let resp = server
        .list_reports(
            crate::test_util::request_context(),
            report_params("name == \"nightly\"", None),
        )
        .await
        .expect("list_reports failed");

    let reports = structured_field(resp, "reports");
    assert_eq!(reports.as_array().unwrap().len(), 1);
    assert_eq!(reports[0]["reportId"], "rep1");
    assert_eq!(reports[0]["url"], "https://app.test.local/reports/rep1");
}

#[tokio::test]
async fn list_reports_replaces_rule_summaries_with_totals() {
    let mut report_mock = MockReportServiceImpl::new();
    report_mock.expect_list_reports().returning(|_| {
        let summary = |status: ReportRuleStatus, num_failed: u32| ReportRuleSummary {
            rule_id: "rule-1".into(),
            status: status.into(),
            num_open: 1,
            num_failed,
            num_passed: 2,
            ..Default::default()
        };
        Ok(Response::new(ListReportsResponse {
            reports: vec![Report {
                report_id: "rep1".into(),
                summaries: vec![
                    summary(ReportRuleStatus::Finished, 3),
                    summary(ReportRuleStatus::Finished, 0),
                    summary(ReportRuleStatus::Error, 0),
                ],
                ..Default::default()
            }],
            next_page_token: String::new(),
        }))
    });

    let (server, _h) = server_with_mock(report_mock).await;

    let resp = server
        .list_reports(crate::test_util::request_context(), report_params("", None))
        .await
        .expect("list_reports failed");

    let texts = content_texts(&resp);
    assert!(!texts.iter().any(|text| text.contains("rule-1")));

    let reports = structured_field(resp, "reports");
    let report = &reports[0];
    assert!(report.get("summaries").is_none());
    assert_eq!(report["rule_count"], 3);
    assert_eq!(report["num_open"], 3);
    assert_eq!(report["num_failed"], 3);
    assert_eq!(report["num_passed"], 6);
    assert_eq!(
        report["rule_status_counts"],
        serde_json::json!({
            "REPORT_RULE_STATUS_ERROR": 1,
            "REPORT_RULE_STATUS_FINISHED": 2,
        })
    );
    assert_eq!(report["url"], "https://app.test.local/reports/rep1");
}

#[tokio::test]
async fn list_reports_forwards_organization_id() {
    let mut report_mock = MockReportServiceImpl::new();
    report_mock
        .expect_list_reports()
        .withf(|req| req.get_ref().organization_id == "org-123")
        .returning(|_| {
            Ok(Response::new(ListReportsResponse {
                reports: vec![Report {
                    report_id: "rep1".into(),
                    ..Default::default()
                }],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(report_mock).await;

    let resp = server
        .list_reports(
            crate::test_util::request_context(),
            Parameters(ReportListParams {
                filter: String::new(),
                order_by: None,
                limit: None,
                organization_id: Some("org-123".into()),
            }),
        )
        .await
        .expect("list_reports failed");

    let reports = structured_field(resp, "reports");
    assert_eq!(reports.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn list_reports_paginates_until_token_empty() {
    let mut report_mock = MockReportServiceImpl::new();
    report_mock.expect_list_reports().returning(|req| {
        let token = req.into_inner().page_token;
        let (reports, next) = match token.as_str() {
            "" => (
                vec![Report {
                    report_id: "rep1".into(),
                    ..Default::default()
                }],
                "page-2".to_string(),
            ),
            "page-2" => (
                vec![Report {
                    report_id: "rep2".into(),
                    ..Default::default()
                }],
                String::new(),
            ),
            other => return Err(Status::invalid_argument(format!("bad token: {other}"))),
        };
        Ok(Response::new(ListReportsResponse {
            reports,
            next_page_token: next,
        }))
    });

    let (server, _h) = server_with_mock(report_mock).await;

    let resp = server
        .list_reports(crate::test_util::request_context(), report_params("", None))
        .await
        .expect("list_reports failed");

    let reports = structured_field(resp, "reports");
    let ids: Vec<&str> = reports
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["reportId"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["rep1", "rep2"]);
}

#[tokio::test]
async fn list_reports_truncates_to_limit_across_pages() {
    let mut report_mock = MockReportServiceImpl::new();
    report_mock.expect_list_reports().returning(|req| {
        let req = req.into_inner();
        assert_eq!(req.page_size, 3);
        let (reports, next) = match req.page_token.as_str() {
            "" => (
                vec![
                    Report {
                        report_id: "rep1".into(),
                        ..Default::default()
                    },
                    Report {
                        report_id: "rep2".into(),
                        ..Default::default()
                    },
                ],
                "page-2".to_string(),
            ),
            "page-2" => (
                vec![
                    Report {
                        report_id: "rep3".into(),
                        ..Default::default()
                    },
                    Report {
                        report_id: "rep4".into(),
                        ..Default::default()
                    },
                ],
                String::new(),
            ),
            other => return Err(Status::invalid_argument(format!("bad token: {other}"))),
        };
        Ok(Response::new(ListReportsResponse {
            reports,
            next_page_token: next,
        }))
    });

    let (server, _h) = server_with_mock(report_mock).await;

    let resp = server
        .list_reports(
            crate::test_util::request_context(),
            report_params("", Some(3)),
        )
        .await
        .expect("list_reports failed");

    let reports = structured_field(resp, "reports");
    let ids = reports
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["reportId"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["rep1", "rep2", "rep3"]);
}

#[tokio::test]
async fn list_reports_breaks_on_empty_page() {
    let mut report_mock = MockReportServiceImpl::new();
    report_mock.expect_list_reports().times(1).returning(|_| {
        Ok(Response::new(ListReportsResponse {
            reports: vec![],
            next_page_token: "ignored".into(),
        }))
    });

    let (server, _h) = server_with_mock(report_mock).await;

    let resp = server
        .list_reports(crate::test_util::request_context(), report_params("", None))
        .await
        .expect("list_reports failed");

    assert!(
        structured_field(resp, "reports")
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn list_reports_propagates_grpc_error() {
    let mut report_mock = MockReportServiceImpl::new();
    report_mock
        .expect_list_reports()
        .returning(|_| Err(Status::not_found("no such report")));

    let (server, _h) = server_with_mock(report_mock).await;

    let err = server
        .list_reports(crate::test_util::request_context(), report_params("", None))
        .await
        .expect_err("expected error");

    assert_eq!(err.code, ErrorCode::RESOURCE_NOT_FOUND);
    assert!(err.message.contains("no such report"));
}

#[tokio::test]
async fn list_report_rule_summaries_returns_single_page() {
    let mut mock = MockReportServiceImpl::new();
    mock.expect_list_report_rule_summaries()
        .withf(|req| req.get_ref().report_id == "rep1")
        .returning(|_| {
            Ok(Response::new(ListReportRuleSummariesResponse {
                report_rule_summaries: vec![ReportRuleSummary {
                    rule_id: "rule-1".into(),
                    ..Default::default()
                }],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mock(mock).await;

    let resp = server
        .list_report_rule_summaries(
            crate::test_util::request_context(),
            Parameters(ReportRuleSummaryListParams {
                report_id: "rep1".into(),
                filter: String::new(),
                order_by: None,
                limit: None,
            }),
        )
        .await
        .expect("list_report_rule_summaries failed");

    let texts = content_texts(&resp);
    assert_eq!(texts.len(), 2);
    assert!(texts[1].contains("rule-1"));

    let summaries = structured_field(resp, "report_rule_summaries");
    assert_eq!(summaries.as_array().unwrap().len(), 1);
    assert_eq!(summaries[0]["ruleId"], "rule-1");
}

#[tokio::test]
async fn list_report_rule_summaries_rejects_empty_report_id() {
    let (server, _h) = server_with_mock(MockReportServiceImpl::new()).await;

    let err = server
        .list_report_rule_summaries(
            crate::test_util::request_context(),
            Parameters(ReportRuleSummaryListParams {
                report_id: String::new(),
                filter: String::new(),
                order_by: None,
                limit: None,
            }),
        )
        .await
        .expect_err("expected error");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[tokio::test]
async fn create_report_from_rules_happy_path() {
    let mut eval_mock = MockRuleEvaluationServiceImpl::new();
    eval_mock.expect_evaluate_rules().returning(|_| {
        Ok(Response::new(EvaluateRulesResponse {
            report_id: Some("rep-new".into()),
            job_id: Some("job-1".into()),
            created_annotation_count: 0,
        }))
    });

    let mut report_mock = MockReportServiceImpl::new();
    report_mock.expect_get_report().returning(|_| {
        Ok(Response::new(GetReportResponse {
            report: Some(Report {
                report_id: "rep-new".into(),
                name: "nightly report".into(),
                ..Default::default()
            }),
        }))
    });

    let (server, _h) = server_with_dual_mocks(report_mock, eval_mock).await;

    let mut params = create_report_params();
    params.rule_ids = Some(vec!["rule-1".into()]);

    let resp = server
        .create_report_item(&crate::test_util::request_context(), Parameters(params))
        .await
        .expect("create_report failed");

    let report_url = structured_field(resp.clone(), "report_url");
    assert_eq!(report_url, "https://app.test.local/reports/rep-new");
    let job_id = structured_field(resp.clone(), "job_id");
    assert_eq!(job_id, "job-1");
    let report = structured_field(resp, "report");
    assert_eq!(report["reportId"], "rep-new");
}

#[tokio::test]
async fn create_report_applies_description() {
    let mut eval_mock = MockRuleEvaluationServiceImpl::new();
    eval_mock.expect_evaluate_rules().returning(|_| {
        Ok(Response::new(EvaluateRulesResponse {
            report_id: Some("rep-new".into()),
            job_id: None,
            created_annotation_count: 0,
        }))
    });

    let mut report_mock = MockReportServiceImpl::new();
    report_mock
        .expect_update_report()
        .withf(|req| {
            let paths = req
                .get_ref()
                .update_mask
                .as_ref()
                .map(|m| m.paths.clone())
                .unwrap_or_default();
            paths == vec!["description".to_string()]
        })
        .times(1)
        .returning(|_| Ok(Response::new(UpdateReportResponse {})));
    report_mock.expect_get_report().returning(|_| {
        Ok(Response::new(GetReportResponse {
            report: Some(Report {
                report_id: "rep-new".into(),
                description: Some("evaluates nightly runs".into()),
                ..Default::default()
            }),
        }))
    });

    let (server, _h) = server_with_dual_mocks(report_mock, eval_mock).await;

    let mut params = create_report_params();
    params.rule_ids = Some(vec!["rule-1".into()]);
    params.description = Some("evaluates nightly runs".into());

    let resp = server
        .create_report_item(&crate::test_util::request_context(), Parameters(params))
        .await
        .expect("create_report failed");

    let report = structured_field(resp, "report");
    assert_eq!(report["description"], "evaluates nightly runs");
}

#[tokio::test]
async fn create_report_rejects_no_source() {
    let (server, _h) = server_with_mock(MockReportServiceImpl::new()).await;

    let err = server
        .create_report_item(
            &crate::test_util::request_context(),
            Parameters(create_report_params()),
        )
        .await
        .expect_err("expected error");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[tokio::test]
async fn create_report_rejects_both_sources() {
    let (server, _h) = server_with_mock(MockReportServiceImpl::new()).await;

    let mut params = create_report_params();
    params.report_template_id = Some("tmpl-1".into());
    params.rule_ids = Some(vec!["rule-1".into()]);

    let err = server
        .create_report_item(&crate::test_util::request_context(), Parameters(params))
        .await
        .expect_err("expected error");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[tokio::test]
async fn create_report_rejects_multiple_rule_identifiers() {
    let (server, _h) = server_with_mock(MockReportServiceImpl::new()).await;

    let mut params = create_report_params();
    params.rule_ids = Some(vec!["rule-1".into()]);
    params.rule_client_keys = Some(vec!["ck-1".into()]);

    let err = server
        .create_report_item(&crate::test_util::request_context(), Parameters(params))
        .await
        .expect_err("expected error");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[tokio::test]
async fn update_report_happy_path() {
    let mut mock = MockReportServiceImpl::new();
    mock.expect_update_report()
        .returning(|_| Ok(Response::new(UpdateReportResponse {})));
    mock.expect_get_report().returning(|_| {
        Ok(Response::new(GetReportResponse {
            report: Some(Report {
                report_id: "rep1".into(),
                name: "after update".into(),
                ..Default::default()
            }),
        }))
    });

    let (server, _h) = server_with_mock(mock).await;

    let resp = server
        .update_report(
            crate::test_util::request_context(),
            Parameters(
                serde_json::from_value(
                    serde_json::json!({"items": [{"report_id": "rep1", "metadata": []}]}),
                )
                .unwrap(),
            ),
        )
        .await
        .expect("update_report failed");

    let report = structured_field(resp, "successes")[0]["result"]["report"].clone();
    assert_eq!(report["name"], "after update");
}

#[tokio::test]
async fn update_report_rejects_empty_id() {
    let (server, _h) = server_with_mock(MockReportServiceImpl::new()).await;

    let err = server
        .update_report(
            crate::test_util::request_context(),
            Parameters(
                serde_json::from_value(
                    serde_json::json!({"items": [{"report_id": "", "metadata": []}]}),
                )
                .unwrap(),
            ),
        )
        .await
        .expect_err("expected error");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}
