use std::collections::HashSet;

use serde::Deserialize;
use sift_rs::calculated_channels::v2::CalculatedChannelAbstractChannelReference;

/// A calculation shared by local data queries and hosted exports. Each tool keeps its
/// wire adapter and format-specific rules; this representation carries backend references.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExpressionEntry {
    pub name: String,
    pub expression: String,
    pub channel_references: Vec<CalculatedChannelAbstractChannelReference>,
}

pub(crate) enum ExpressionError {
    Invalid(String),
    MissingReferenceTarget,
}

impl ExpressionEntry {
    /// Rules common to both tools. Names are compared exactly, without normalization.
    pub(crate) fn validate(&self, names: &mut HashSet<String>) -> Result<(), ExpressionError> {
        if self.name.trim().is_empty() {
            return Err(ExpressionError::Invalid(
                "`name` must not be blank".to_string(),
            ));
        }
        if !names.insert(self.name.clone()) {
            return Err(ExpressionError::Invalid(format!(
                "`name` '{}' is used by an earlier expression; give each expression a unique name",
                self.name
            )));
        }
        if self.channel_references.iter().any(|reference| {
            reference.channel_identifier.trim().is_empty()
                && reference.calculated_channel_reference.is_none()
        }) {
            return Err(ExpressionError::MissingReferenceTarget);
        }
        Ok(())
    }
}
