use crate::{SettingRule, SettingSchema, SettingValue, SettingsProvider};

pub const JARVIS_PILL_ENABLED: &str = "jarvis.pill.enabled";
pub const JARVIS_PILL_SHOW_OVER_FULLSCREEN: &str = "jarvis.pill.show_over_fullscreen";
pub const JARVIS_PILL_REDUCED_MOTION: &str = "jarvis.pill.reduced_motion";

pub struct PillSettingsProvider;

impl SettingsProvider for PillSettingsProvider {
    fn settings(&self) -> Vec<SettingSchema> {
        [
            (JARVIS_PILL_ENABLED, true),
            (JARVIS_PILL_SHOW_OVER_FULLSCREEN, false),
            (JARVIS_PILL_REDUCED_MOTION, false),
        ]
        .into_iter()
        .map(|(key, default)| {
            SettingSchema::new(key, SettingValue::Bool(default), SettingRule::Boolean)
                .expect("pill setting schema is valid")
        })
        .collect()
    }
}
