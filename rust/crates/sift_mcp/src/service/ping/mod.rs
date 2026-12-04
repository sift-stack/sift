use crate::grpc::GrpcChannelProvider;
use crate::policy::{RetryPolicy, with_retry};
use anyhow::{Context, Result};
use rmcp::{RoleServer, service::RequestContext};
use sift_rs::ping::v1::{PingRequest, ping_service_client::PingServiceClient};
use std::sync::Arc;

#[derive(Clone)]
pub struct PingService {
    channel_provider: Arc<dyn GrpcChannelProvider>,
    policy: RetryPolicy,
}

impl PingService {
    pub fn new(channel_provider: Arc<dyn GrpcChannelProvider>, policy: RetryPolicy) -> Self {
        Self {
            channel_provider,
            policy,
        }
    }

    pub async fn ping(&self, context: &RequestContext<RoleServer>) -> Result<String> {
        let channel_provider = Arc::clone(&self.channel_provider);

        with_retry(&self.policy, move || {
            let channel = channel_provider.get(context);
            async move {
                let mut client = PingServiceClient::new(channel);
                client
                    .ping(PingRequest::default())
                    .await
                    .map(|resp| resp.into_inner().response)
            }
        })
        .await
        .context("failed to ping Sift")
    }
}
