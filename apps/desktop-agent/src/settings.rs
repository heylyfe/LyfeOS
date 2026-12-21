use settings::{PerUserConfigBackend, SettingValue, SettingsBackend, ECHO_DRIVE_ENABLED};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EchoSettings {
    pub drive_enabled: bool,
}

impl EchoSettings {
    pub fn load(path: Option<&Path>) -> Result<Self, String> {
        let path = match path {
            Some(path) => path.to_path_buf(),
            None => PerUserConfigBackend::default_path().map_err(|error| error.to_string())?,
        };
        let mut backend = PerUserConfigBackend::new(path);
        let value = backend
            .read(ECHO_DRIVE_ENABLED)
            .map_err(|error| format!("could not read Echo Settings: {error}"))?;
        match value {
            None => Ok(Self::default()),
            Some(SettingValue::Bool(drive_enabled)) => Ok(Self { drive_enabled }),
            Some(other) => Err(format!(
                "{ECHO_DRIVE_ENABLED} must be a boolean, got {other}"
            )),
        }
    }
}
