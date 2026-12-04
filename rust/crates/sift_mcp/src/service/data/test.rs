use std::{fs::File, path::Path, sync::Arc};

use crate::test_util::{grpc::memory_grpc_channel, mock::data::v2::MockDataServiceImpl};
use arrow::array::{Array, AsArray, Int64Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Float64Type, Int64Type, Schema, SchemaRef};
use bytes::Bytes;
use parquet::arrow::{ArrowWriter, arrow_reader::ParquetRecordBatchReaderBuilder};
use pbjson_types::{Any, Timestamp};
use prost::Message;
use sift_rs::{
    calculated_channels::v1::{ExpressionChannelReference, ExpressionRequest},
    channels::v3::Channel,
    data::v2::{
        DoubleValue, DoubleValues, GetDataResponse, Metadata,
        data_service_server::DataServiceServer, metadata, query::Query as QueryKind,
    },
    runs::v2::Run,
};
use tempdir::TempDir;
use tokio::task::JoinHandle;
use tonic::{Response, Status, transport::Server};

use super::{ChannelInput, DataService, GET_DATA_PAGE_SIZE, TimeRange};
use crate::service::common::unix_nanos_to_secs_and_subsec_nanos;

async fn service_with_mock(mock: MockDataServiceImpl) -> (DataService, JoinHandle<()>) {
    let (client, server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;

    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(DataServiceServer::new(mock))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(server)))
            .await
            .unwrap();
    });

    (
        DataService::new(
            crate::SimpleGrpcChannelProvider::shared(channel),
            crate::policy::RetryPolicy::default(),
        ),
        handle,
    )
}

fn raw_channel(channel_id: &str) -> ChannelInput {
    ChannelInput::Raw(Box::new(Channel {
        channel_id: channel_id.into(),
        ..Default::default()
    }))
}

fn named_raw_channel(channel_id: &str, name: &str) -> ChannelInput {
    ChannelInput::Raw(Box::new(Channel {
        channel_id: channel_id.into(),
        name: name.into(),
        ..Default::default()
    }))
}

fn saved_calculation(name: &str, expression: &str, input_channel_id: &str) -> ChannelInput {
    ChannelInput::Calculation {
        channel_key: name.into(),
        expression_request: Box::new(ExpressionRequest {
            expression: expression.into(),
            expression_channel_references: vec![ExpressionChannelReference {
                channel_reference: "$1".into(),
                channel_id: input_channel_id.into(),
                calculated_channel_reference: None,
            }],
            ..Default::default()
        }),
    }
}

fn asset_range(start_nanos: i64, end_nanos: i64) -> TimeRange {
    TimeRange::Asset {
        start_time_unix_nanos: start_nanos,
        end_time_unix_nanos: end_nanos,
    }
}

fn double_values(
    channel_id: &str,
    channel_name: &str,
    sampled_ms: u32,
    run_id: Option<&str>,
    samples: Vec<(i64, f64)>,
) -> Any {
    let values = samples
        .into_iter()
        .map(|(ts_nanos, value)| {
            let (seconds, nanos) = unix_nanos_to_secs_and_subsec_nanos(ts_nanos);
            DoubleValue {
                timestamp: Some(Timestamp { seconds, nanos }),
                value,
            }
        })
        .collect();

    let payload = DoubleValues {
        metadata: Some(Metadata {
            channel: Some(metadata::Channel {
                channel_id: channel_id.into(),
                name: channel_name.into(),
                ..Default::default()
            }),
            run: run_id.map(|run_id| metadata::Run {
                run_id: run_id.into(),
                ..Default::default()
            }),
            sampled_ms,
            ..Default::default()
        }),
        values,
        extras: vec![],
    };

    Any {
        type_url: "sift.data.v2.DoubleValues".into(),
        value: Bytes::from(payload.encode_to_vec()),
    }
}

pub(crate) fn double_page(channel_id: &str, channel_name: &str, samples: Vec<(i64, f64)>) -> Any {
    double_values(channel_id, channel_name, 0, None, samples)
}

/// Like `double_page`, but sets `Metadata.sampled_ms` — the rate the service
/// says it actually applied, which is what the caller is told about.
fn double_page_sampled(
    channel_id: &str,
    channel_name: &str,
    sampled_ms: u32,
    samples: Vec<(i64, f64)>,
) -> Any {
    double_values(channel_id, channel_name, sampled_ms, None, samples)
}

/// One run's slice of a channel, which is how the service returns a query that
/// spans runs.
pub(crate) fn double_run_page(
    channel_id: &str,
    channel_name: &str,
    run_id: &str,
    samples: Vec<(i64, f64)>,
) -> Any {
    double_values(channel_id, channel_name, 0, Some(run_id), samples)
}

fn read_parquet(buffer: Vec<u8>) -> Vec<arrow::array::RecordBatch> {
    let reader = ParquetRecordBatchReaderBuilder::try_new(Bytes::from(buffer))
        .expect("failed to open parquet")
        .build()
        .expect("failed to build parquet reader");
    reader
        .collect::<Result<Vec<_>, _>>()
        .expect("failed to read record batches")
}

fn timestamps(batches: &[RecordBatch]) -> Vec<i64> {
    batches
        .iter()
        .flat_map(|b| b.column(0).as_primitive::<Int64Type>().values().to_vec())
        .collect()
}

/// The values of the Float64 column whose name starts with `prefix`, with
/// `None` for null cells.
fn double_column(batches: &[RecordBatch], prefix: &str) -> Vec<Option<f64>> {
    batches
        .iter()
        .flat_map(|b| {
            let (idx, _) = b
                .schema()
                .fields()
                .iter()
                .enumerate()
                .find(|(_, f)| f.name().starts_with(prefix))
                .unwrap_or_else(|| panic!("missing column starting with {prefix:?}"));
            b.column(idx)
                .as_primitive::<Float64Type>()
                .iter()
                .collect::<Vec<_>>()
        })
        .collect()
}

#[tokio::test]
async fn get_data_empty_inputs_errors() {
    let mock = MockDataServiceImpl::new();
    let (service, _h) = service_with_mock(mock).await;

    let mut buffer = Vec::new();
    let err = service
        .get_data(
            &crate::test_util::request_context(),
            &[],
            asset_range(0, 1_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect_err("expected error on empty channel_inputs");

    assert!(err.to_string().contains("channel inputs cannot be empty"));
}

#[tokio::test]
async fn get_data_writes_double_channel_to_parquet() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|req| {
        let req = req.into_inner();
        assert_eq!(req.queries.len(), 1);
        Ok(Response::new(GetDataResponse {
            data: vec![double_page(
                "c1",
                "temp",
                vec![(1_000_000_000, 10.0), (2_000_000_000, 11.0)],
            )],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1")],
            asset_range(0, 3_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    let batches = read_parquet(buffer);
    assert_eq!(batches.len(), 1);
    let batch = &batches[0];
    assert_eq!(batch.num_rows(), 2);
    assert_eq!(batch.num_columns(), 2);

    let schema = batch.schema();
    assert_eq!(schema.field(0).name(), "timestamp_unix_nanos");
    assert_eq!(schema.field(0).data_type(), &DataType::Int64);
    assert_eq!(schema.field(1).data_type(), &DataType::Float64);

    let timestamps = batch.column(0).as_primitive::<Int64Type>();
    assert_eq!(timestamps.values(), &[1_000_000_000, 2_000_000_000]);

    let temps = batch.column(1).as_primitive::<Float64Type>();
    assert_eq!(temps.value(0), 10.0);
    assert_eq!(temps.value(1), 11.0);
    assert!(!temps.is_null(0) && !temps.is_null(1));
}

#[tokio::test]
async fn get_data_merges_disjoint_timestamps_with_nulls() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![
                double_page("c1", "a", vec![(1_000_000_000, 1.0), (3_000_000_000, 3.0)]),
                double_page("c2", "b", vec![(2_000_000_000, 20.0)]),
            ],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1"), raw_channel("c2")],
            asset_range(0, 4_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    let batches = read_parquet(buffer);
    assert_eq!(
        timestamps(&batches),
        vec![1_000_000_000, 2_000_000_000, 3_000_000_000]
    );
    assert_eq!(
        double_column(&batches, "a "),
        vec![Some(1.0), None, Some(3.0)]
    );
    assert_eq!(double_column(&batches, "b "), vec![None, Some(20.0), None]);
}

#[tokio::test]
async fn get_data_paginates_until_token_empty() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().returning(|req| {
        let req = req.into_inner();
        let (pages, next) = match req.page_token.as_str() {
            "" => (
                vec![double_page("c1", "temp", vec![(1_000_000_000, 1.0)])],
                "page-2".to_string(),
            ),
            "page-2" => (
                vec![double_page("c1", "temp", vec![(2_000_000_000, 2.0)])],
                String::new(),
            ),
            other => return Err(Status::invalid_argument(format!("bad token: {other}"))),
        };
        Ok(Response::new(GetDataResponse {
            data: pages,
            next_page_token: next,
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1")],
            asset_range(0, 3_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    let batches = read_parquet(buffer);
    assert_eq!(timestamps(&batches), vec![1_000_000_000, 2_000_000_000]);
}

/// The slices of a query that spans runs arrive in no fixed order within a
/// page, so the later run can come first. The file must still hold one row per
/// timestamp in ascending order.
#[tokio::test]
async fn get_data_orders_rows_when_a_page_returns_the_later_run_first() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![
                double_run_page(
                    "c1",
                    "a",
                    "run-2",
                    vec![(4_000_000_000, 4.0), (5_000_000_000, 5.0)],
                ),
                double_run_page(
                    "c1",
                    "a",
                    "run-1",
                    vec![(1_000_000_000, 1.0), (2_000_000_000, 2.0)],
                ),
                double_run_page(
                    "c2",
                    "b",
                    "run-1",
                    vec![(1_000_000_000, 10.0), (3_000_000_000, 30.0)],
                ),
                double_run_page("c2", "b", "run-2", vec![(5_000_000_000, 50.0)]),
            ],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let output = service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1"), raw_channel("c2")],
            asset_range(0, 6_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    assert_eq!(output.conflicting_timestamps, 0);
    let batches = read_parquet(buffer);
    assert_eq!(
        timestamps(&batches),
        vec![
            1_000_000_000,
            2_000_000_000,
            3_000_000_000,
            4_000_000_000,
            5_000_000_000
        ],
    );
    assert_eq!(
        double_column(&batches, "a "),
        vec![Some(1.0), Some(2.0), None, Some(4.0), Some(5.0)],
    );
    assert_eq!(
        double_column(&batches, "b "),
        vec![Some(10.0), None, Some(30.0), None, Some(50.0)],
    );
}

/// Runs that overlap on an asset can each hold a sample at the same timestamp.
/// The file keeps one row for it, with the sample from the greatest run ID, so
/// repeated pulls agree whatever order the slices arrive in.
#[tokio::test]
async fn get_data_keeps_one_sample_per_timestamp_when_runs_overlap() {
    let slices = [
        double_page("c1", "a", vec![(2_000_000_000, 200.0)]),
        double_run_page(
            "c1",
            "a",
            "run-a",
            vec![(1_000_000_000, 1.0), (2_000_000_000, 20.0)],
        ),
        double_run_page(
            "c1",
            "a",
            "run-b",
            vec![(2_000_000_000, 2.0), (3_000_000_000, 3.0)],
        ),
    ];
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];

    for order in orders {
        let data = order.map(|i| slices[i].clone()).to_vec();
        let mut mock = MockDataServiceImpl::new();
        mock.expect_get_data().times(1).returning(move |_| {
            Ok(Response::new(GetDataResponse {
                data: data.clone(),
                next_page_token: String::new(),
            }))
        });

        let (service, _h) = service_with_mock(mock).await;
        let mut buffer = Vec::new();
        let output = service
            .get_data(
                &crate::test_util::request_context(),
                &[raw_channel("c1")],
                asset_range(0, 4_000_000_000),
                0,
                &mut buffer,
            )
            .await
            .expect("get_data failed");

        assert_eq!(output.conflicting_timestamps, 1, "arrival order {order:?}");
        let batches = read_parquet(buffer);
        assert_eq!(
            timestamps(&batches),
            vec![1_000_000_000, 2_000_000_000, 3_000_000_000],
            "arrival order {order:?}",
        );
        assert_eq!(
            double_column(&batches, "a "),
            vec![Some(1.0), Some(2.0), Some(3.0)],
            "arrival order {order:?}",
        );
    }
}

/// A stream can carry the same samples under a run and outside it. Exact
/// copies, NaN included, drop without being counted, and a timestamp whose
/// samples disagree counts once, even when the kept sample matches a dropped one.
#[tokio::test]
async fn get_data_counts_only_timestamps_whose_samples_disagree() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![
                double_page(
                    "c1",
                    "a",
                    vec![
                        (1_000_000_000, 1.0),
                        (2_000_000_000, f64::NAN),
                        (4_000_000_000, 4.0),
                    ],
                ),
                double_run_page(
                    "c1",
                    "a",
                    "run-a",
                    vec![
                        (1_000_000_000, 1.0),
                        (2_000_000_000, f64::NAN),
                        (3_000_000_000, 30.0),
                        (4_000_000_000, 40.0),
                    ],
                ),
                double_run_page(
                    "c1",
                    "a",
                    "run-b",
                    vec![
                        (1_000_000_000, 1.0),
                        (3_000_000_000, 3.0),
                        (4_000_000_000, 4.0),
                    ],
                ),
            ],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let output = service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1")],
            asset_range(0, 5_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    assert_eq!(output.conflicting_timestamps, 2);
    let batches = read_parquet(buffer);
    assert_eq!(
        timestamps(&batches),
        vec![1_000_000_000, 2_000_000_000, 3_000_000_000, 4_000_000_000]
    );
    let values = double_column(&batches, "a ");
    assert_eq!(values[0], Some(1.0));
    assert!(values[1].is_some_and(f64::is_nan), "{values:?}");
    assert_eq!(values[2..], [Some(3.0), Some(4.0)]);
}

/// Two samples at one timestamp within a single run also collapse to one row,
/// so a run-scoped pull keeps the one-row-per-timestamp promise. The later
/// sample wins.
#[tokio::test]
async fn get_data_keeps_one_sample_per_timestamp_within_a_run() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![double_run_page(
                "c1",
                "a",
                "run-1",
                vec![
                    (1_000_000_000, 1.0),
                    (1_000_000_000, 1.5),
                    (2_000_000_000, 2.0),
                ],
            )],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let output = service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1")],
            TimeRange::Run {
                run: Box::new(Run {
                    run_id: "run-1".into(),
                    start_time: Some(Timestamp {
                        seconds: 0,
                        nanos: 0,
                    }),
                    ..Default::default()
                }),
                start_time_unix_nanos: None,
                end_time_unix_nanos: Some(3_000_000_000),
            },
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    assert_eq!(output.conflicting_timestamps, 1);
    let batches = read_parquet(buffer);
    assert_eq!(timestamps(&batches), vec![1_000_000_000, 2_000_000_000]);
    assert_eq!(double_column(&batches, "a "), vec![Some(1.5), Some(2.0)]);
}

/// Every page costs a round trip, so `get_data` must request its own large
/// page size rather than the small limit meant for list calls.
#[tokio::test]
async fn get_data_requests_large_pages() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data()
        .times(1)
        .withf(|req| req.get_ref().page_size == GET_DATA_PAGE_SIZE)
        .returning(|_| {
            Ok(Response::new(GetDataResponse {
                data: vec![double_page("c1", "temp", vec![(1_000_000_000, 1.0)])],
                next_page_token: String::new(),
            }))
        });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1")],
            asset_range(0, 3_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");
}

#[tokio::test]
async fn get_data_propagates_grpc_error() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data()
        .returning(|_| Err(Status::internal("boom")));

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let err = service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1")],
            asset_range(0, 1_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect_err("expected error");

    assert!(err.to_string().contains("failed to get data"));
}

#[tokio::test]
async fn get_data_run_without_start_time_errors() {
    let mock = MockDataServiceImpl::new();
    let (service, _h) = service_with_mock(mock).await;

    let time_range = TimeRange::Run {
        run: Box::new(Run {
            run_id: "r1".into(),
            start_time: None,
            stop_time: None,
            ..Default::default()
        }),
        start_time_unix_nanos: None,
        end_time_unix_nanos: None,
    };

    let mut buffer = Vec::new();
    let err = service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1")],
            time_range,
            0,
            &mut buffer,
        )
        .await
        .expect_err("expected error for run with no start_time");

    assert!(err.to_string().contains("doesn't have a start time"));
}

#[tokio::test]
async fn get_data_identifies_channels_that_returned_no_samples() {
    // The server answers for one of the two requested channels. The other has no
    // column in the Parquet at all, which is indistinguishable from never having
    // been requested unless the service says so.
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![double_page("c1", "loud", vec![(1_000_000_000, 1.0)])],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let output = service
        .get_data(
            &crate::test_util::request_context(),
            &[
                named_raw_channel("c1", "loud"),
                named_raw_channel("c2", "quiet"),
            ],
            asset_range(0, 4_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    assert_eq!(output.empty_channels, vec!["c2".to_string()]);

    let batches = read_parquet(buffer);
    let schema = batches[0].schema();
    assert!(
        !schema
            .fields()
            .iter()
            .any(|f| f.name().starts_with("quiet ")),
        "an empty channel should have no column, which is why it must be reported",
    );
}

/// A calculated channel is identified in the response by the key the request
/// sent, carried in `channel_id`. `Metadata.Channel.name` is not REQUIRED and
/// comes back empty here, which is what makes matching on the name wrong.
#[tokio::test]
async fn get_data_does_not_report_a_calculated_channel_that_returned_data() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![double_page(
                "derived_thrust",
                "",
                vec![(1_000_000_000, 9.0)],
            )],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let output = service
        .get_data(
            &crate::test_util::request_context(),
            &[saved_calculation("derived_thrust", "$1 * 2", "ch-1")],
            asset_range(0, 4_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    assert!(
        output.empty_channels.is_empty(),
        "a calculated channel that returned data must not be reported empty: {:?}",
        output.empty_channels,
    );
}

#[tokio::test]
async fn get_data_reports_nothing_empty_when_every_channel_has_samples() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![
                double_page("c1", "a", vec![(1_000_000_000, 1.0)]),
                double_page("c2", "b", vec![(2_000_000_000, 2.0)]),
            ],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let output = service
        .get_data(
            &crate::test_util::request_context(),
            &[named_raw_channel("c1", "a"), named_raw_channel("c2", "b")],
            asset_range(0, 4_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    assert!(output.empty_channels.is_empty());
}

#[tokio::test]
async fn get_data_reports_empty_registration_ids_and_calculation_keys() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![],
            next_page_token: String::new(),
        }))
    });
    let (service, _h) = service_with_mock(mock).await;
    let err = service
        .get_data(
            &crate::test_util::request_context(),
            &[
                named_raw_channel("c1", "state.mode"),
                named_raw_channel("c2", "state.mode"),
                saved_calculation("derived", "$1 * 2", "c1"),
            ],
            asset_range(0, 4_000_000_000),
            0,
            &mut Vec::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(
        err.downcast_ref::<super::NoChannelData>()
            .unwrap()
            .empty_channels,
        vec!["c1", "c2", "derived"],
    );
}

#[tokio::test]
async fn get_data_no_samples_error_identifies_every_channel() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let err = service
        .get_data(
            &crate::test_util::request_context(),
            &[
                named_raw_channel("c1", "pressure"),
                named_raw_channel("c2", "temperature"),
            ],
            asset_range(0, 4_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect_err("expected an error when nothing returned samples");

    let message = err.to_string();
    assert!(message.contains("c1"), "{message}");
    assert!(message.contains("c2"), "{message}");
    assert!(!message.contains("pressure"), "{message}");
    assert!(!message.contains("temperature"), "{message}");
}

#[tokio::test]
async fn get_data_no_samples_error_caps_the_channel_list() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![],
            next_page_token: String::new(),
        }))
    });

    let inputs = (0..25)
        .map(|i| named_raw_channel(&format!("c{i}"), &format!("ch{i}")))
        .collect::<Vec<_>>();

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let err = service
        .get_data(
            &crate::test_util::request_context(),
            &inputs,
            asset_range(0, 4_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect_err("expected an error when nothing returned samples");

    let message = err.to_string();
    assert!(message.contains("c0"), "{message}");
    assert!(message.contains("and 5 more"), "{message}");
    assert!(!message.contains("c24"), "{message}");
}

// --- sql ---

fn sample_schema() -> SchemaRef {
    Arc::new(Schema::new(vec![
        Field::new("ts", DataType::Int64, false),
        Field::new("value", DataType::Float64, false),
    ]))
}

fn write_sample_parquet(path: &Path, ts: &[i64], values: &[f64]) {
    assert_eq!(ts.len(), values.len());
    let schema = sample_schema();
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(Int64Array::from(ts.to_vec())),
            Arc::new(arrow::array::Float64Array::from(values.to_vec())),
        ],
    )
    .expect("failed to build record batch");

    let file = File::create(path).expect("failed to create parquet file");
    let mut writer = ArrowWriter::try_new(file, schema, None).expect("failed to init writer");
    writer.write(&batch).expect("failed to write batch");
    writer.close().expect("failed to close writer");
}

async fn run_sql(
    inputs: Vec<std::path::PathBuf>,
    table_name: &'static str,
    query: &'static str,
) -> anyhow::Result<Vec<u8>> {
    // polars' sync API spins up its own tokio runtime, which panics when called
    // from inside a tokio test. spawn_blocking sidesteps that by running on the
    // blocking thread pool.
    tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        DataService::sql(inputs, &mut out, table_name, query).map(|_| out)
    })
    .await
    .expect("spawn_blocking panicked")
}

#[tokio::test(flavor = "multi_thread")]
async fn sql_empty_inputs_errors() {
    let err = run_sql(Vec::new(), "t", "SELECT 1")
        .await
        .expect_err("expected error on empty input list");

    assert!(
        err.to_string()
            .contains("input parquet files cannot be empty")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn sql_executes_filter_query_on_single_file() {
    let tmp = TempDir::new("sql_filter").expect("tempdir");
    let path = tmp.path().join("data.parquet");
    write_sample_parquet(&path, &[1, 2, 3, 4], &[10.0, 20.0, 30.0, 40.0]);

    let out = run_sql(vec![path], "t", "SELECT ts, value FROM t WHERE value > 20")
        .await
        .expect("sql failed");

    let batches = read_parquet(out);
    let total_rows: usize = batches.iter().map(|b| b.num_rows()).sum();
    assert_eq!(total_rows, 2);

    assert_eq!(timestamps(&batches), vec![3, 4]);

    let vals: Vec<f64> = batches
        .iter()
        .flat_map(|b| b.column(1).as_primitive::<Float64Type>().values().to_vec())
        .collect();
    assert_eq!(vals, vec![30.0, 40.0]);
}

#[tokio::test(flavor = "multi_thread")]
async fn sql_unions_multiple_files() {
    let tmp = TempDir::new("sql_union").expect("tempdir");
    let p1 = tmp.path().join("a.parquet");
    let p2 = tmp.path().join("b.parquet");
    write_sample_parquet(&p1, &[1, 2], &[1.0, 2.0]);
    write_sample_parquet(&p2, &[3, 4, 5], &[3.0, 4.0, 5.0]);

    let out = run_sql(vec![p1, p2], "t", "SELECT ts FROM t ORDER BY ts")
        .await
        .expect("sql failed");

    let batches = read_parquet(out);
    assert_eq!(timestamps(&batches), vec![1, 2, 3, 4, 5]);
}

#[tokio::test(flavor = "multi_thread")]
async fn sql_invalid_query_errors() {
    let tmp = TempDir::new("sql_bad_query").expect("tempdir");
    let path = tmp.path().join("data.parquet");
    write_sample_parquet(&path, &[1], &[1.0]);

    let err = run_sql(vec![path], "t", "NOT A QUERY")
        .await
        .expect_err("expected error from invalid SQL");

    assert!(err.to_string().contains("failed to apply SQL query on t"));
}

#[tokio::test(flavor = "multi_thread")]
async fn sql_missing_input_file_errors() {
    let tmp = TempDir::new("sql_missing").expect("tempdir");
    let missing = tmp.path().join("does_not_exist.parquet");

    let err = run_sql(vec![missing], "t", "SELECT * FROM t")
        .await
        .expect_err("expected error from missing input file");

    // Either path validation OR scan errors out; both are acceptable failures.
    let msg = err.to_string();
    assert!(
        msg.contains("invalid parquet file path provided")
            || msg.contains("failed to initialize data frame")
            || msg.contains("failed to apply SQL query")
            || msg.contains("failed to execute query"),
        "unexpected error: {msg}"
    );
}

/// A saved calculated channel query sends the resolved expression and keys the
/// result on the channel name.
#[tokio::test]
async fn get_data_sends_saved_calculation_query() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data()
        .times(1)
        .withf(|req| {
            let queries = &req.get_ref().queries;
            queries.len() == 1
                && match queries[0].query.as_ref() {
                    Some(QueryKind::CalculatedChannel(query)) => {
                        query.channel_key == "thrust_margin"
                            && query.combine_run_data == Some(false)
                            && query.expression.as_ref().is_some_and(|expression| {
                                expression.expression == "$1 * 2"
                                    && expression.expression_channel_references[0].channel_id
                                        == "c1"
                            })
                    }
                    _ => false,
                }
        })
        .returning(|_| {
            Ok(Response::new(GetDataResponse {
                // A calculated channel page carries the query's channel key in
                // `channel_id` and no channel name.
                data: vec![double_page(
                    "thrust_margin",
                    "",
                    vec![(1_000_000_000, 42.0)],
                )],
                next_page_token: String::new(),
            }))
        });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    service
        .get_data(
            &crate::test_util::request_context(),
            &[saved_calculation("thrust_margin", "$1 * 2", "c1")],
            asset_range(0, 3_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    let batches = read_parquet(buffer);
    let schema = batches[0].schema();
    assert!(
        schema.field(1).name().starts_with("thrust_margin {"),
        "a nameless calculated channel column must fall back to its key: {}",
        schema.field(1).name(),
    );
}

/// The service reports the rate it applied on every page. A caller that is not
/// told it holds decimated data has no way to know a mean drawn from the file is
/// wrong, so the rate has to survive out of `get_data` rather than be discarded.
#[tokio::test]
async fn get_data_reports_the_applied_sample_rate() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![double_page_sampled(
                "c1",
                "temp",
                100,
                vec![(1_000_000_000, 10.0), (2_000_000_000, 11.0)],
            )],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let output = service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1")],
            asset_range(0, 3_000_000_000),
            100,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    assert_eq!(output.applied_sample_ms.highest(), Some(100));
    assert!(output.applied_sample_ms.decimated());
    assert!(!output.applied_sample_ms.mixed());
}

/// A raw pull must report itself as raw, not merely as "no rate reported".
/// `decimated` false is the assurance a caller needs before quoting a statistic.
#[tokio::test]
async fn get_data_reports_raw_when_nothing_was_decimated() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![double_page_sampled(
                "c1",
                "temp",
                0,
                vec![(1_000_000_000, 10.0)],
            )],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let output = service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1")],
            asset_range(0, 3_000_000_000),
            0,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    assert_eq!(output.applied_sample_ms.highest(), Some(0));
    assert!(!output.applied_sample_ms.decimated());
    assert!(!output.applied_sample_ms.mixed());
}

/// The API ignores `sample_ms` for data types it cannot sample, so one request
/// can come back decimated for one channel and raw for another. Reporting a
/// single rate would describe half the file; `mixed` is what keeps the other
/// half from being quoted as if it matched.
#[tokio::test]
async fn get_data_flags_a_file_that_mixes_decimated_and_raw_channels() {
    let mut mock = MockDataServiceImpl::new();
    mock.expect_get_data().times(1).returning(|_| {
        Ok(Response::new(GetDataResponse {
            data: vec![
                double_page_sampled("c1", "sampled", 100, vec![(1_000_000_000, 10.0)]),
                double_page_sampled("c2", "untouched", 0, vec![(1_000_000_000, 20.0)]),
            ],
            next_page_token: String::new(),
        }))
    });

    let (service, _h) = service_with_mock(mock).await;
    let mut buffer = Vec::new();
    let output = service
        .get_data(
            &crate::test_util::request_context(),
            &[raw_channel("c1"), raw_channel("c2")],
            asset_range(0, 3_000_000_000),
            100,
            &mut buffer,
        )
        .await
        .expect("get_data failed");

    // The highest rate is the one that decides whether the file can be trusted,
    // so a mixed result reports the decimated half rather than the raw one.
    assert_eq!(output.applied_sample_ms.highest(), Some(100));
    assert!(output.applied_sample_ms.decimated());
    assert!(output.applied_sample_ms.mixed());
}
