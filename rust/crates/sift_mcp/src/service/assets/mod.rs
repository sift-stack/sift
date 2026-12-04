use crate::grpc::GrpcChannelProvider;
use crate::policy::{RetryPolicy, with_retry};
use crate::service::common;
use anyhow::{Context, Result, anyhow};
use pbjson_types::FieldMask;
use rmcp::{RoleServer, service::RequestContext};
use sift_rs::{
    assets::v1::{
        Asset, ListAssetsRequest, ListAssetsResponse, UpdateAssetRequest,
        asset_service_client::AssetServiceClient,
    },
    metadata::v1::MetadataValue,
};
use std::sync::Arc;

#[cfg(test)]
mod test;

#[derive(Clone)]
pub struct AssetService {
    channel_provider: Arc<dyn GrpcChannelProvider>,
    policy: RetryPolicy,
}

impl AssetService {
    pub fn new(channel_provider: Arc<dyn GrpcChannelProvider>, policy: RetryPolicy) -> Self {
        Self {
            channel_provider,
            policy,
        }
    }

    pub async fn list_assets(
        &self,
        context: &RequestContext<RoleServer>,
        filter: String,
        order_by: Option<String>,
        limit: Option<u32>,
    ) -> Result<common::Page<Asset>> {
        let (page_size, record_limit) = common::paging(limit);

        let mut page_token = String::new();
        let mut results = Vec::new();
        let mut has_more = false;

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
                    let mut client = AssetServiceClient::new(channel);
                    client
                        .list_assets(ListAssetsRequest {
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
            .context("failed to query assets")?;

            let ListAssetsResponse {
                assets,
                next_page_token,
            } = resp;
            if assets.is_empty() {
                break;
            }
            results.extend(assets);

            if results.len() >= record_limit {
                // The cap, not the end of the data: report that more exist so the
                // caller does not read this page's size as the match total.
                has_more = results.len() > record_limit || !next_page_token.is_empty();
                break;
            }
            if next_page_token.is_empty() {
                break;
            }
            page_token = next_page_token;
        }

        results.truncate(record_limit);

        Ok(common::Page {
            items: results,
            has_more,
        })
    }

    /// Update a subset of an existing asset's fields. Per
    /// `protos/sift/assets/v1/assets.proto::UpdateAssetRequest`, the updatable
    /// fields are `tags`, `metadata`, `archived_date`, and `is_archived`. This
    /// service exposes `tags` and `metadata` only; archive flow has its own
    /// dedicated RPC and would be a separate tool.
    ///
    /// Both `tags` and `metadata` use REPLACE semantics — passing `Some(vec![])`
    /// clears the field. The caller is responsible for read-modify-write when
    /// appending.
    pub async fn update_asset(
        &self,
        context: &RequestContext<RoleServer>,
        asset_id: String,
        tags: Option<Vec<String>>,
        metadata: Option<Vec<MetadataValue>>,
    ) -> Result<Asset> {
        let mut asset = Asset {
            asset_id,
            ..Default::default()
        };
        let mut paths = Vec::new();

        if let Some(v) = tags {
            asset.tags = v;
            paths.push("tags".to_string());
        }
        if let Some(v) = metadata {
            asset.metadata = v;
            paths.push("metadata".to_string());
        }

        let channel_provider = Arc::clone(&self.channel_provider);
        let resp = with_retry(&self.policy, move || {
            let grpc_channel = channel_provider.get(context);
            let asset = asset.clone();
            let paths = paths.clone();
            async move {
                let mut client = AssetServiceClient::new(grpc_channel);
                client
                    .update_asset(UpdateAssetRequest {
                        asset: Some(asset),
                        update_mask: Some(FieldMask { paths }),
                    })
                    .await
                    .map(|resp| resp.into_inner())
            }
        })
        .await
        .context("failed to update asset")?;

        resp.asset
            .ok_or_else(|| anyhow!("update_asset response missing asset"))
    }
}
