use crate::grpc::GrpcChannelProvider;
use crate::policy::{RetryPolicy, with_retry};
use crate::service::common;
use anyhow::{Context, Result};
use rmcp::{RoleServer, service::RequestContext};
use sift_rs::channels::v3::{
    Channel, ListChannelsRequest, ListChannelsResponse,
    channel_service_client::ChannelServiceClient,
};
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The server drops archived processed channels after paging, so a page can be empty while later
/// pages hold matches. Empty pages are read up to this many in a row.
const MAX_EMPTY_PAGES: usize = 10;

#[derive(Clone)]
pub struct ChannelService {
    channel_provider: Arc<dyn GrpcChannelProvider>,
    policy: RetryPolicy,
}

impl ChannelService {
    pub fn new(channel_provider: Arc<dyn GrpcChannelProvider>, policy: RetryPolicy) -> Self {
        Self {
            channel_provider,
            policy,
        }
    }

    pub async fn list_channels(
        &self,
        context: &RequestContext<RoleServer>,
        filter: String,
        order_by: Option<String>,
        limit: Option<u32>,
    ) -> Result<common::Page<Channel>> {
        let (page_size, record_limit) = common::paging(limit);

        let mut page_token = String::new();
        let mut results = Vec::new();
        let mut has_more = false;
        let mut empty_pages = 0;

        let order_by = order_by.unwrap_or_default();

        loop {
            let channel_provider = Arc::clone(&self.channel_provider);
            let filter = filter.clone();
            let order_by = order_by.clone();
            let token = page_token.clone();

            let resp = with_retry(&self.policy, move || {
                let channel = channel_provider.get(context);
                let filter = filter.clone();
                let order_by = order_by.clone();
                let token = token.clone();
                async move {
                    let mut client = ChannelServiceClient::new(channel);
                    client
                        .list_channels(ListChannelsRequest {
                            filter,
                            page_size,
                            page_token: token,
                            order_by,
                        })
                        .await
                        .map(|resp| resp.into_inner())
                }
            })
            .await
            .context("failed to query channels")?;

            let ListChannelsResponse {
                channels,
                next_page_token,
            } = resp;
            let page_was_empty = channels.is_empty();
            results.extend(channels);

            if results.len() >= record_limit {
                // The cap, not the end of the data: report that more exist so the
                // caller does not read this page's size as the match total.
                has_more = results.len() > record_limit || !next_page_token.is_empty();
                break;
            }
            if next_page_token.is_empty() || next_page_token == page_token {
                break;
            }
            if page_was_empty {
                empty_pages += 1;
                if empty_pages >= MAX_EMPTY_PAGES {
                    has_more = true;
                    break;
                }
            } else {
                empty_pages = 0;
            }
            page_token = next_page_token;
        }

        results.truncate(record_limit);

        Ok(common::Page {
            items: results,
            has_more,
        })
    }
}
