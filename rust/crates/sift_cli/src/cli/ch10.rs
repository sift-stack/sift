use clap::ValueEnum;
use sift_rs::data_imports::v2::Ch10ParseErrorPolicy as ProtoCh10ParseErrorPolicy;

#[derive(Debug, Copy, Clone, ValueEnum)]
pub enum Ch10ParseErrorPolicy {
    /// Fail the import when a channel cannot be decoded
    FailOnError,
    /// Import what decoded and skip channels that cannot be decoded
    IgnoreError,
}

impl From<Ch10ParseErrorPolicy> for ProtoCh10ParseErrorPolicy {
    fn from(policy: Ch10ParseErrorPolicy) -> Self {
        match policy {
            Ch10ParseErrorPolicy::FailOnError => Self::FailOnError,
            Ch10ParseErrorPolicy::IgnoreError => Self::IgnoreError,
        }
    }
}
