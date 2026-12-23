use crate::SettingValue;
use std::error::Error;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendKind {
    AppPreferences,
    SupportedSystemApi,
    Registry,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Consent {
    #[default]
    NotGranted,
    Granted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackendError {
    pub message: String,
}

impl BackendError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for BackendError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for BackendError {}

pub trait SettingsBackend {
    fn kind(&self) -> BackendKind;
    /// Forget what was read before. Other apps may have saved since.
    fn refresh(&mut self) {}

    fn read(&mut self, key: &str) -> Result<Option<SettingValue>, BackendError>;
    fn write(
        &mut self,
        key: &str,
        value: &SettingValue,
        privileged: bool,
    ) -> Result<(), BackendError>;
}
