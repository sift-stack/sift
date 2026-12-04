use crate::grpc::GrpcChannelProvider;
use crate::policy::{RetryPolicy, with_retry};
use crate::service::common;
use anyhow::{Context, Result};
use rmcp::{RoleServer, service::RequestContext};
use sift_rs::{
    common::r#type::v1::User,
    me::v2::{GetMeRequest, GetMeResponse, me_service_client::MeServiceClient},
    users::v2::{
        ListActiveUsersRequest, ListActiveUsersResponse, ListUsersRequest, ListUsersResponse,
        user_service_client::UserServiceClient,
    },
};
use std::sync::Arc;

#[cfg(test)]
mod test;

/// Backs the `list_users` tool: listing users in the organization and
/// resolving the caller. Both answer questions about users, so one tool serves
/// them.
#[derive(Clone)]
pub struct UserService {
    channel_provider: Arc<dyn GrpcChannelProvider>,
    policy: RetryPolicy,
}

impl UserService {
    pub fn new(channel_provider: Arc<dyn GrpcChannelProvider>, policy: RetryPolicy) -> Self {
        Self {
            channel_provider,
            policy,
        }
    }

    /// `include_inactive` is false unless the caller sets it, which lists only
    /// users active in the organization; true also returns deactivated
    /// accounts.
    ///
    /// `filter` is a CEL expression and is passed through untouched. `name`
    /// (the user's `user_name`) supports `contains`, `matches`, `startsWith`,
    /// and `endsWith` alongside `==`.
    pub async fn list_users(
        &self,
        context: &RequestContext<RoleServer>,
        filter: String,
        order_by: Option<String>,
        limit: Option<u32>,
        include_inactive: bool,
    ) -> Result<Vec<User>> {
        let (page_size, record_limit) = common::paging(limit);

        let mut page_token = String::new();
        let mut results = Vec::new();

        let order_by = order_by.unwrap_or_default();

        loop {
            let channel_provider = Arc::clone(&self.channel_provider);
            let filter = filter.clone();
            let order_by = order_by.clone();
            let token = page_token.clone();

            let (users, next_page_token) = with_retry(&self.policy, move || {
                let channel = channel_provider.get(context);
                let filter = filter.clone();
                let order_by = order_by.clone();
                let token = token.clone();
                async move {
                    let mut client = UserServiceClient::new(channel);
                    if include_inactive {
                        client
                            .list_users(ListUsersRequest {
                                filter,
                                page_size,
                                page_token: token,
                                order_by,
                            })
                            .await
                            .map(|resp| {
                                let ListUsersResponse {
                                    users,
                                    next_page_token,
                                } = resp.into_inner();
                                (users, next_page_token)
                            })
                    } else {
                        client
                            .list_active_users(ListActiveUsersRequest {
                                filter,
                                page_size,
                                page_token: token,
                                order_by,
                                organization_id: String::new(),
                            })
                            .await
                            .map(|resp| {
                                let ListActiveUsersResponse {
                                    users,
                                    next_page_token,
                                } = resp.into_inner();
                                (users, next_page_token)
                            })
                    }
                }
            })
            .await
            .context("failed to query users")?;

            if users.is_empty() {
                break;
            }
            results.extend(users);

            if results.len() >= record_limit || next_page_token.is_empty() {
                break;
            }
            page_token = next_page_token;
        }

        results.truncate(record_limit);

        Ok(results)
    }

    /// Resolve the user behind the credentials this server runs under. Takes no
    /// arguments: the caller's identity comes from the configured credentials,
    /// not from anything passed in here.
    ///
    /// Returned as a [`User`] so `list_users` emits one row shape either way.
    /// The caller's email maps onto `user_name`, the sign-in identifier used
    /// when listing; fields no tool acts on are dropped.
    pub async fn get_me(&self, context: &RequestContext<RoleServer>) -> Result<User> {
        let channel_provider = Arc::clone(&self.channel_provider);

        let resp = with_retry(&self.policy, move || {
            let channel = channel_provider.get(context);
            async move {
                let mut client = MeServiceClient::new(channel);
                client
                    .get_me(GetMeRequest {})
                    .await
                    .map(|resp| resp.into_inner())
            }
        })
        .await
        .context("failed to resolve the calling user")?;

        let GetMeResponse {
            user_id,
            user_email,
            organizations,
            ..
        } = resp;

        Ok(User {
            user_id,
            user_name: user_email,
            organizations,
        })
    }
}
