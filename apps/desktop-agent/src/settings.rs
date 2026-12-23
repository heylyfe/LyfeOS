use settings::{
    PerUserConfigBackend, SettingValue, SettingsBackend, ECHO_DRIVE_ENABLED, ECHO_SHOW_PILL,
    ECHO_VOICE_DRIVE,
};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EchoSettings {
    pub drive_enabled: bool,
    /// Spoken tasks may use Drive. Only true when Drive is on and the pill is
    /// shown, because the pill is what shows the stop key.
    pub voice_drive: bool,
}

impl EchoSettings {
    pub fn load(path: Option<&Path>) -> Result<Self, String> {
        let path = match path {
            Some(path) => path.to_path_buf(),
            None => PerUserConfigBackend::default_path().map_err(|error| error.to_string())?,
        };
        let mut backend = PerUserConfigBackend::new(path);
        let drive_enabled = flag(&mut backend, ECHO_DRIVE_ENABLED, false)?;
        Ok(Self {
            drive_enabled,
            voice_drive: drive_enabled
                && flag(&mut backend, ECHO_VOICE_DRIVE, false)?
                && flag(&mut backend, ECHO_SHOW_PILL, true)?,
        })
    }
}

fn flag(backend: &mut PerUserConfigBackend, key: &str, default: bool) -> Result<bool, String> {
    match backend
        .read(key)
        .map_err(|error| format!("could not read Echo Settings: {error}"))?
    {
        None => Ok(default),
        Some(SettingValue::Bool(value)) => Ok(value),
        Some(other) => Err(format!("{key} must be a boolean, got {other}")),
    }
}
