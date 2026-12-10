use std::path::PathBuf;

use sift_rs::data_imports::v2::Ch10ParseErrorPolicy as ProtoCh10ParseErrorPolicy;

use super::build_request;
use crate::cli::{CommonImportArgs, ImportCh10Args, ch10::Ch10ParseErrorPolicy};

fn make_args() -> ImportCh10Args {
    ImportCh10Args {
        common: CommonImportArgs {
            path: PathBuf::from("flight.ch10"),
            asset: "test-asset".into(),
            run: None,
            run_id: None,
            wait: false,
            preview: false,
            leave_run_open: false,
        },
        scale_values: false,
        parse_error_policy: Ch10ParseErrorPolicy::FailOnError,
    }
}

#[test]
fn build_request_defaults() {
    let req = build_request(&make_args()).expect("defaults should build");
    let cfg = req.ch10_config.expect("ch10_config should be set");

    assert_eq!(cfg.asset_name, "test-asset");
    assert!(cfg.run_name.is_empty());
    assert!(!cfg.scale_values);
    assert_eq!(
        cfg.parse_error_policy,
        ProtoCh10ParseErrorPolicy::FailOnError as i32
    );
    assert!(!req.leave_run_open);
}

#[test]
fn build_request_sets_flags() {
    let mut args = make_args();
    args.common.run = Some("flight 1".into());
    args.common.leave_run_open = true;
    args.scale_values = true;
    args.parse_error_policy = Ch10ParseErrorPolicy::IgnoreError;

    let req = build_request(&args).expect("should build");
    let cfg = req.ch10_config.expect("ch10_config should be set");

    assert_eq!(cfg.run_name, "flight 1");
    assert!(cfg.scale_values);
    assert_eq!(
        cfg.parse_error_policy,
        ProtoCh10ParseErrorPolicy::IgnoreError as i32
    );
    assert!(req.leave_run_open);
}

#[test]
fn build_request_rejects_run_id() {
    let mut args = make_args();
    args.common.run_id = Some("run-123".into());

    let err = build_request(&args).expect_err("--run-id should be rejected");
    assert!(err.to_string().contains("--run-id"));
}
