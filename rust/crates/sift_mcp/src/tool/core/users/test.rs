use crate::test_util::{
    grpc::memory_grpc_channel,
    mock::{me::v2::MockMeServiceImpl, users::v2::MockUserServiceImpl},
};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::ErrorCode;
use sift_rs::{
    common::r#type::v1::{Organization, User},
    me::v2::{GetMeResponse, me_service_server::MeServiceServer},
    users::v2::{
        ListActiveUsersResponse, ListUsersResponse, user_service_server::UserServiceServer,
    },
};
use tokio::task::JoinHandle;
use tonic::{Response, Status, transport::Server};

use crate::{
    server::SiftMcpCore,
    tool::{common::test_support::structured_field, core::users::ListUsersParams},
};

fn user(id: &str, name: &str) -> User {
    User {
        user_id: id.into(),
        user_name: name.into(),
        ..Default::default()
    }
}

fn params(filter: &str) -> Parameters<ListUsersParams> {
    Parameters(ListUsersParams {
        filter: filter.into(),
        order_by: None,
        limit: None,
        include_inactive: None,
        me: None,
    })
}

fn me_params() -> Parameters<ListUsersParams> {
    Parameters(ListUsersParams {
        filter: String::new(),
        order_by: None,
        limit: None,
        include_inactive: None,
        me: Some(true),
    })
}

async fn server_with_mocks(
    user_mock: MockUserServiceImpl,
    me_mock: MockMeServiceImpl,
) -> (SiftMcpCore, JoinHandle<()>) {
    let (client, server) = tokio::io::duplex(1024);
    let channel = memory_grpc_channel(client).await;

    let handle = tokio::spawn(async move {
        Server::builder()
            .add_service(UserServiceServer::new(user_mock))
            .add_service(MeServiceServer::new(me_mock))
            .serve_with_incoming(tokio_stream::once(Ok::<_, std::io::Error>(server)))
            .await
            .unwrap();
    });

    (
        SiftMcpCore::new(
            crate::SimpleGrpcChannelProvider::shared(channel),
            String::from("https://app.test.local"),
            false,
            false,
        ),
        handle,
    )
}

#[tokio::test]
async fn list_users_returns_single_page() {
    let mut user_mock = MockUserServiceImpl::new();
    user_mock
        .expect_list_active_users()
        .withf(|req| req.get_ref().filter == "name == \"jane@siftstack.com\"")
        .returning(|_| {
            Ok(Response::new(ListActiveUsersResponse {
                users: vec![user("u1", "jane@siftstack.com")],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mocks(user_mock, MockMeServiceImpl::new()).await;

    let resp = server
        .list_users(
            crate::test_util::request_context(),
            params("name == \"jane@siftstack.com\""),
        )
        .await
        .expect("list_users failed");

    let users = structured_field(resp, "users");
    assert_eq!(users.as_array().unwrap().len(), 1);
    assert_eq!(users[0]["userId"], "u1");
    assert_eq!(users[0]["userName"], "jane@siftstack.com");
}

/// The description steers callers toward `contains` and `matches` over `==`,
/// which is the shape a partial name arrives in. Each expression must go out
/// untouched — rewriting one would silently change what the caller asked for.
#[tokio::test]
async fn list_users_forwards_substring_filter_verbatim() {
    let mut user_mock = MockUserServiceImpl::new();
    user_mock
        .expect_list_active_users()
        .times(1)
        .withf(|req| req.get_ref().filter == "name.contains(\"jane\")")
        .returning(|_| {
            Ok(Response::new(ListActiveUsersResponse {
                users: vec![user("u1", "jane@siftstack.com")],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mocks(user_mock, MockMeServiceImpl::new()).await;

    let resp = server
        .list_users(
            crate::test_util::request_context(),
            params("name.contains(\"jane\")"),
        )
        .await
        .expect("list_users failed");

    let users = structured_field(resp, "users");
    assert_eq!(users.as_array().unwrap().len(), 1);
    assert_eq!(users[0]["userName"], "jane@siftstack.com");
}

/// A case-insensitive regex spanning two people, backslashes and all. This is
/// the recommended default filter shape, so it stays covered end to end.
#[tokio::test]
async fn list_users_forwards_regex_filter_verbatim() {
    let filter = "name.matches(\"(?i)^(jane|john)@siftstack\\\\.com$\")";

    let mut user_mock = MockUserServiceImpl::new();
    user_mock
        .expect_list_active_users()
        .times(1)
        .withf(move |req| req.get_ref().filter == filter)
        .returning(|_| {
            Ok(Response::new(ListActiveUsersResponse {
                users: vec![
                    user("u1", "jane@siftstack.com"),
                    user("u2", "john@siftstack.com"),
                ],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mocks(user_mock, MockMeServiceImpl::new()).await;

    let resp = server
        .list_users(crate::test_util::request_context(), params(filter))
        .await
        .expect("list_users failed");

    let users = structured_field(resp, "users");
    assert_eq!(users.as_array().unwrap().len(), 2);
    assert_eq!(users[0]["userName"], "jane@siftstack.com");
    assert_eq!(users[1]["userName"], "john@siftstack.com");
}

/// `contains` is case-sensitive, which is why the description points at
/// `matches("(?i)...")` when the casing is unknown. A mismatched-casing
/// substring filter is a legitimate empty result, not an error.
#[tokio::test]
async fn list_users_returns_empty_for_case_mismatched_substring() {
    let mut user_mock = MockUserServiceImpl::new();
    user_mock
        .expect_list_active_users()
        .times(1)
        .withf(|req| req.get_ref().filter == "name.contains(\"JANE\")")
        .returning(|_| {
            Ok(Response::new(ListActiveUsersResponse {
                users: vec![],
                next_page_token: String::new(),
            }))
        });

    let (server, _h) = server_with_mocks(user_mock, MockMeServiceImpl::new()).await;

    let resp = server
        .list_users(
            crate::test_util::request_context(),
            params("name.contains(\"JANE\")"),
        )
        .await
        .expect("list_users failed");

    let users = structured_field(resp, "users");
    assert!(users.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn list_users_include_inactive_uses_all_users_rpc() {
    let mut user_mock = MockUserServiceImpl::new();
    user_mock.expect_list_users().times(1).returning(|_| {
        Ok(Response::new(ListUsersResponse {
            users: vec![user("u2", "former@siftstack.com")],
            next_page_token: String::new(),
        }))
    });

    let (server, _h) = server_with_mocks(user_mock, MockMeServiceImpl::new()).await;

    let resp = server
        .list_users(
            crate::test_util::request_context(),
            Parameters(ListUsersParams {
                filter: String::new(),
                order_by: None,
                limit: None,
                include_inactive: Some(true),
                me: None,
            }),
        )
        .await
        .expect("list_users failed");

    let users = structured_field(resp, "users");
    assert_eq!(users[0]["userId"], "u2");
}

#[tokio::test]
async fn list_users_propagates_grpc_error() {
    let mut user_mock = MockUserServiceImpl::new();
    user_mock
        .expect_list_active_users()
        .returning(|_| Err(Status::invalid_argument("bad filter")));

    let (server, _h) = server_with_mocks(user_mock, MockMeServiceImpl::new()).await;

    let err = server
        .list_users(crate::test_util::request_context(), params("nope"))
        .await
        .expect_err("expected error");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("bad filter"));
}

#[tokio::test]
async fn list_users_me_resolves_caller_via_get_me() {
    let mut me_mock = MockMeServiceImpl::new();
    me_mock.expect_get_me().times(1).returning(|_| {
        Ok(Response::new(GetMeResponse {
            user_id: "u7".into(),
            user_email: "jane@siftstack.com".into(),
            organizations: vec![Organization {
                organization_id: "org1".into(),
                organization_name: "Sift".into(),
                ..Default::default()
            }],
            is_admin: false,
            ..Default::default()
        }))
    });

    let (server, _h) = server_with_mocks(MockUserServiceImpl::new(), me_mock).await;

    let resp = server
        .list_users(crate::test_util::request_context(), me_params())
        .await
        .expect("list_users failed");

    let users = structured_field(resp, "users");
    assert_eq!(users.as_array().unwrap().len(), 1);
    assert_eq!(users[0]["userId"], "u7");
    assert_eq!(users[0]["userName"], "jane@siftstack.com");
    assert_eq!(users[0]["organizations"][0]["organizationId"], "org1");
}

#[tokio::test]
async fn list_users_me_ignores_paging_params() {
    let mut me_mock = MockMeServiceImpl::new();
    me_mock.expect_get_me().times(1).returning(|_| {
        Ok(Response::new(GetMeResponse {
            user_id: "u7".into(),
            user_email: "jane@siftstack.com".into(),
            ..Default::default()
        }))
    });

    let (server, _h) = server_with_mocks(MockUserServiceImpl::new(), me_mock).await;

    let resp = server
        .list_users(
            crate::test_util::request_context(),
            Parameters(ListUsersParams {
                filter: String::new(),
                order_by: Some("created_date desc".into()),
                limit: Some(50),
                include_inactive: Some(true),
                me: Some(true),
            }),
        )
        .await
        .expect("list_users failed");

    let users = structured_field(resp, "users");
    assert_eq!(users.as_array().unwrap().len(), 1);
    assert_eq!(users[0]["userId"], "u7");
}

#[tokio::test]
async fn list_users_me_with_filter_is_invalid_params() {
    let (server, _h) =
        server_with_mocks(MockUserServiceImpl::new(), MockMeServiceImpl::new()).await;

    let err = server
        .list_users(
            crate::test_util::request_context(),
            Parameters(ListUsersParams {
                filter: "name == \"john@siftstack.com\"".into(),
                order_by: None,
                limit: None,
                include_inactive: None,
                me: Some(true),
            }),
        )
        .await
        .expect_err("expected error");

    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("mutually exclusive"));
}

#[tokio::test]
async fn list_users_me_propagates_grpc_error() {
    let mut me_mock = MockMeServiceImpl::new();
    me_mock
        .expect_get_me()
        .returning(|_| Err(Status::unauthenticated("bad api key")));

    let (server, _h) = server_with_mocks(MockUserServiceImpl::new(), me_mock).await;

    let err = server
        .list_users(crate::test_util::request_context(), me_params())
        .await
        .expect_err("expected error");

    assert_eq!(
        err.data
            .as_ref()
            .and_then(|v| v.get("reason"))
            .and_then(|v| v.as_str()),
        Some("Unauthenticated")
    );
}
