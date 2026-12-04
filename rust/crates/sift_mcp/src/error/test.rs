use rmcp::model::ErrorCode;
use tonic::Status;

use super::{MAX_BACKEND_MESSAGE_CHARS, from_anyhow};

fn reason_from_data(data: &rmcp::ErrorData) -> &str {
    data.data
        .as_ref()
        .and_then(|v| v.get("reason"))
        .and_then(|v| v.as_str())
        .expect("missing reason field in error data")
}

fn backend_message_from_data(data: &rmcp::ErrorData) -> Option<&str> {
    data.data
        .as_ref()
        .and_then(|v| v.get("backend_message"))
        .and_then(|v| v.as_str())
}

#[test]
fn soft_signal_for_resource_exhausted() {
    let err = anyhow::Error::from(Status::resource_exhausted("slow down"))
        .context("failed to query assets");

    let data = from_anyhow(err);
    assert_eq!(reason_from_data(&data), "RateLimited");
    assert!(data.message.contains("rate-limiting"));
}

#[test]
fn soft_signal_for_unavailable() {
    let err =
        anyhow::Error::from(Status::unavailable("backend gone")).context("failed to query runs");

    let data = from_anyhow(err);
    assert_eq!(reason_from_data(&data), "BackendUnreachable");
}

#[test]
fn soft_signal_for_deadline_exceeded() {
    let err =
        anyhow::Error::from(Status::deadline_exceeded("too slow")).context("failed to get data");

    let data = from_anyhow(err);
    assert_eq!(reason_from_data(&data), "QueryTooExpensive");
}

#[test]
fn soft_signal_for_internal() {
    let err =
        anyhow::Error::from(Status::internal("backend bug")).context("failed to query channels");

    let data = from_anyhow(err);
    assert_eq!(reason_from_data(&data), "BackendError");
    assert!(data.message.contains("Backend message: backend bug"));
    assert!(
        data.message
            .contains("Do not retry this tool in this prompt")
    );
    assert_eq!(backend_message_from_data(&data), Some("backend bug"));
}

#[test]
fn soft_signal_without_backend_message() {
    let err = anyhow::Error::from(Status::internal("  ")).context("failed to query channels");

    let data = from_anyhow(err);
    assert!(!data.message.contains("Backend message"));
    assert_eq!(backend_message_from_data(&data), None);
}

#[test]
fn soft_signal_truncates_long_backend_message() {
    let long = "é".repeat(MAX_BACKEND_MESSAGE_CHARS + 10);
    let err = anyhow::Error::from(Status::internal(long)).context("failed to query channels");

    let data = from_anyhow(err);
    let backend_message = backend_message_from_data(&data).expect("missing backend_message");
    assert_eq!(
        backend_message.chars().count(),
        MAX_BACKEND_MESSAGE_CHARS + 1
    );
    assert!(backend_message.ends_with('…'));
}

#[test]
fn invalid_argument_keeps_existing_mapping() {
    let err = anyhow::Error::from(Status::invalid_argument("bad filter"))
        .context("failed to query assets");

    let data = from_anyhow(err);
    assert_eq!(data.code, ErrorCode::INVALID_PARAMS);
    assert!(data.data.is_none());
}

#[test]
fn not_found_keeps_existing_mapping() {
    let err = anyhow::Error::from(Status::not_found("missing")).context("lookup failed");

    let data = from_anyhow(err);
    assert_eq!(data.code, ErrorCode::RESOURCE_NOT_FOUND);
}

#[test]
fn soft_signal_for_aborted() {
    let err = anyhow::Error::from(Status::aborted("conflict")).context("failed to update run");

    let data = from_anyhow(err);
    assert_eq!(reason_from_data(&data), "Conflict");
}

#[test]
fn soft_signal_for_already_exists() {
    let err =
        anyhow::Error::from(Status::already_exists("duplicate")).context("failed to create run");

    let data = from_anyhow(err);
    assert_eq!(reason_from_data(&data), "AlreadyExists");
}

#[test]
fn soft_signal_for_permission_denied() {
    let err =
        anyhow::Error::from(Status::permission_denied("nope")).context("failed to query assets");

    let data = from_anyhow(err);
    assert_eq!(reason_from_data(&data), "PermissionDenied");
}

#[test]
fn soft_signal_for_unauthenticated() {
    let err = anyhow::Error::from(Status::unauthenticated("no token")).context("failed to query");

    let data = from_anyhow(err);
    assert_eq!(reason_from_data(&data), "Unauthenticated");
}

#[test]
fn soft_signal_for_cancelled() {
    let err =
        anyhow::Error::from(Status::cancelled("cancelled by server")).context("failed to get data");

    let data = from_anyhow(err);
    assert_eq!(reason_from_data(&data), "Cancelled");
}
