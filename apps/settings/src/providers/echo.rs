use crate::{SettingRule, SettingSchema, SettingValue, SettingsProvider};

pub const ECHO_DRIVE_ENABLED: &str = "echo.drive_enabled";
pub const ECHO_SHOW_OUTLINE: &str = "echo.show_outline";
pub const ECHO_SHOW_PILL: &str = "echo.show_pill";

pub struct EchoSettingsProvider;

impl SettingsProvider for EchoSettingsProvider {
    fn settings(&self) -> Vec<SettingSchema> {
        [
            (ECHO_DRIVE_ENABLED, false),
            (ECHO_SHOW_OUTLINE, true),
            (ECHO_SHOW_PILL, true),
        ]
        .into_iter()
        .map(|(key, default)| {
            SettingSchema::new(key, SettingValue::Bool(default), SettingRule::Boolean)
                .expect("Echo setting schema is valid")
        })
        .collect()
    }
}
