use crate::PillConfig;
use ::settings::{
    ProviderError, SettingValue, SettingsBackend, JARVIS_PILL_ENABLED,
    JARVIS_PILL_REDUCED_MOTION, JARVIS_PILL_SHOW_OVER_FULLSCREEN, REDUCED_MOTION_SETTING,
};
use std::collections::BTreeMap;

pub fn config_from_values(
    values: &BTreeMap<String, SettingValue>,
) -> Result<PillConfig, ProviderError> {
    let defaults = PillConfig::default();
    Ok(PillConfig {
        enabled: flag(values, JARVIS_PILL_ENABLED, defaults.enabled)?,
        show_over_fullscreen: flag(
            values,
            JARVIS_PILL_SHOW_OVER_FULLSCREEN,
            defaults.show_over_fullscreen,
        )?,
        reduced_motion: flag(
            values,
            JARVIS_PILL_REDUCED_MOTION,
            defaults.reduced_motion,
        )? || flag(values, REDUCED_MOTION_SETTING, false)?,
        ..defaults
    })
}

pub fn config_from_backend(
    backend: &mut dyn SettingsBackend,
) -> Result<PillConfig, ProviderError> {
    let mut values = BTreeMap::new();
    for key in [
        JARVIS_PILL_ENABLED,
        JARVIS_PILL_SHOW_OVER_FULLSCREEN,
        JARVIS_PILL_REDUCED_MOTION,
        REDUCED_MOTION_SETTING,
    ] {
        if let Some(value) = backend
            .read(key)
            .map_err(|error| ProviderError::new(error.to_string()))?
        {
            values.insert(key.to_string(), value);
        }
    }
    config_from_values(&values)
}

fn flag(
    values: &BTreeMap<String, SettingValue>,
    key: &str,
    default: bool,
) -> Result<bool, ProviderError> {
    values.get(key).map_or(Ok(default), |value| {
        value
            .as_bool()
            .ok_or_else(|| ProviderError::new(format!("{key} must be a boolean")))
    })
}
