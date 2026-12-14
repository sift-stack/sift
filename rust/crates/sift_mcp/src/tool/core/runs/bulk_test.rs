use super::*;
use crate::tool::common::bulk::BulkItems;
use crate::tool::common::test_support::bulk_params;
use serde_json::{Value, json};

fn params(
    items: Value,
    selected: Option<Vec<usize>>,
) -> Parameters<BulkItems<super::super::UpdateRunItem>> {
    Parameters(
        serde_json::from_value(json!({"items": items, "selected_indices": selected})).unwrap(),
    )
}

#[tokio::test]
async fn selected_subset_only_updates_selected_runs() {
    let mut mock = MockRunServiceImpl::new();
    mock.expect_update_run()
        .times(2)
        .withf(|req| req.get_ref().run.as_ref().unwrap().run_id != "skip")
        .returning(|req| {
            Ok(Response::new(UpdateRunResponse {
                run: req.into_inner().run,
            }))
        });
    let (server, _h) = server_with_mock(mock).await;
    let body = structured(server.update_run(crate::test_util::request_context(), params(json!([
        {"run_id":"a","name":"first"}, {"run_id":"skip","name":"second"}, {"run_id":"c","name":"third"}
    ]), Some(vec![0,2]))).await.unwrap());
    assert_eq!(body["updated_count"], 2);
    assert_eq!(body["not_selected"], json!([1]));
    assert_eq!(body["successes"][1]["index"], 2);
    assert!(
        body["successes"][0]["result"]["run_url"]
            .as_str()
            .unwrap()
            .contains("/run/a")
    );
}

#[tokio::test]
async fn invalid_calls_and_missing_chat_masks_write_nothing() {
    let (server, _h) = server_with_mock(MockRunServiceImpl::new()).await;
    for items in [
        json!([{"run_id":"a","name":"x"},{"run_id":"a","name":"y"}]),
        json!([{"run_id":"a","name":"x"},{"run_id":" " ,"name":"y"}]),
        json!([{"run_id":"a","name":"x"},{"run_id":"b"}]),
        json!([{"run_id":"a","name":"x","unknown":true}]),
    ] {
        assert_eq!(
            server
                .update_run(crate::test_util::request_context(), params(items, None))
                .await
                .unwrap_err()
                .code,
            ErrorCode::INVALID_PARAMS
        );
    }
    let error = server
        .with_require_selection(true)
        .update_run(
            crate::test_util::request_context(),
            params(json!([{"run_id":"a","name":"x"}]), None),
        )
        .await
        .unwrap_err();
    assert!(error.message.contains("approval host"));
}

#[tokio::test]
async fn selected_subset_only_archives_and_unarchives_selected_runs() {
    for archive in [true, false] {
        let mut mock = MockRunServiceImpl::new();
        mock.expect_update_run()
            .times(2)
            .withf(move |req| {
                let run = req.get_ref().run.as_ref().unwrap();
                run.run_id != "skip" && run.is_archived == archive
            })
            .returning(|req| {
                Ok(Response::new(UpdateRunResponse {
                    run: req.into_inner().run,
                }))
            });
        let (server, _h) = server_with_mock(mock).await;
        let params = bulk_params(
            json!([{"run_id":"a"}, {"run_id":"skip"}, {"run_id":"c"}]),
            Some(vec![0, 2]),
        );
        let body = structured(if archive {
            server
                .archive_run(crate::test_util::request_context(), params)
                .await
                .unwrap()
        } else {
            server
                .unarchive_run(crate::test_util::request_context(), params)
                .await
                .unwrap()
        });
        let count_key = if archive {
            "archived_count"
        } else {
            "unarchived_count"
        };
        assert_eq!(body[count_key], 2);
        assert_eq!(body["not_selected"], json!([1]));
        assert_eq!(body["successes"][1]["index"], 2);
    }
}

#[tokio::test]
async fn archive_and_unarchive_reject_duplicate_run_ids() {
    let (server, _h) = server_with_mock(MockRunServiceImpl::new()).await;
    let items = json!([{"run_id":"a"}, {"run_id":"a"}]);
    for archive in [true, false] {
        let err = if archive {
            server
                .archive_run(
                    crate::test_util::request_context(),
                    bulk_params(items.clone(), None),
                )
                .await
                .unwrap_err()
        } else {
            server
                .unarchive_run(
                    crate::test_util::request_context(),
                    bulk_params(items.clone(), None),
                )
                .await
                .unwrap_err()
        };
        assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
        assert!(
            err.message.contains("targets the same run"),
            "{}",
            err.message
        );
    }
}

#[tokio::test]
async fn archive_and_unarchive_require_a_selection_mask() {
    let server = server_with_mock(MockRunServiceImpl::new())
        .await
        .0
        .with_require_selection(true);
    let items = json!([{"run_id":"a"}]);
    for archive in [true, false] {
        let err = if archive {
            server
                .archive_run(
                    crate::test_util::request_context(),
                    bulk_params(items.clone(), None),
                )
                .await
                .unwrap_err()
        } else {
            server
                .unarchive_run(
                    crate::test_util::request_context(),
                    bulk_params(items.clone(), None),
                )
                .await
                .unwrap_err()
        };
        assert!(err.message.contains("approval host"), "{}", err.message);
    }
}
