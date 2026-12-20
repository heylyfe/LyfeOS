use crate::model::{ConfigChange, ConfigRead, ReleaseRef, RetainedRelease, Value};
use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceError {
    pub message: String,
}

impl SourceError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for SourceError {}

/// Whether the user granted privilege for this plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrivilegeConsent {
    #[default]
    NotGranted,
    Granted,
}

/// A component that keeps a configuration change history, such as the
/// Settings store. Results of `write` and `revert` are informational only:
/// Recovery always re-reads with `read` to decide what happened.
pub trait ConfigHistory {
    /// Stable source name used in requests and reports, for example "settings".
    fn name(&self) -> &str;
    /// Every key the source manages, for integrity checks.
    fn keys(&mut self) -> Result<Vec<String>, SourceError>;
    /// The full change history, oldest first.
    fn changes(&mut self) -> Result<Vec<ConfigChange>, SourceError>;
    /// A fresh read of the real current value.
    fn read(&mut self, key: &str) -> Result<ConfigRead, SourceError>;
    /// The value the source last recorded for the key, if it recorded one.
    fn recorded(&mut self, key: &str) -> Result<Option<Value>, SourceError>;
    fn default_value(&mut self, key: &str) -> Result<Value, SourceError>;
    fn requires_privilege(&mut self, key: &str) -> Result<bool, SourceError>;
    /// Whether the source can write over a value that fails its schema.
    fn can_overwrite_invalid(&self) -> bool {
        true
    }
    /// Whether `reset_to_default` works when the current value fails its
    /// schema. Defaults to `can_overwrite_invalid`.
    fn can_reset_invalid(&self) -> bool {
        self.can_overwrite_invalid()
    }
    fn write(
        &mut self,
        key: &str,
        value: &Value,
        privilege: PrivilegeConsent,
    ) -> Result<(), SourceError>;
    /// Reset a key to its default. The default writes `default_value`.
    fn reset_to_default(
        &mut self,
        key: &str,
        privilege: PrivilegeConsent,
    ) -> Result<(), SourceError> {
        let value = self.default_value(key)?;
        self.write(key, &value, privilege)
    }
    /// Revert one recorded change. The default writes the previous value.
    fn revert(
        &mut self,
        change: &ConfigChange,
        privilege: PrivilegeConsent,
    ) -> Result<(), SourceError> {
        self.write(&change.key, &change.previous, privilege)
    }
}

/// A component that keeps retained, signed application releases, such as
/// the Updater. `activate` results are informational only: Recovery always
/// re-reads with `active`.
pub trait ReleaseStore {
    fn application(&self) -> &str;
    /// The active release after full verification, or why it does not verify.
    fn active(&mut self) -> Result<ReleaseRef, SourceError>;
    /// Retained releases sorted by version, oldest first.
    fn retained(&mut self) -> Result<Vec<RetainedRelease>, SourceError>;
    fn activate(&mut self, release_id: &str) -> Result<(), SourceError>;
}
