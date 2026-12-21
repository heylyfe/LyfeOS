use crate::{SettingRule, SettingSchema, SettingValue, SettingsProvider};

pub const ECHO_DRIVE_ENABLED: &str = "echo.drive_enabled";

pub struct EchoSettingsProvider;

impl SettingsProvider for EchoSettingsProvider {
    fn settings(&self) -> Vec<SettingSchema> {
        vec![SettingSchema::new(
            ECHO_DRIVE_ENABLED,
            SettingValue::Bool(false),
            SettingRule::Boolean,
        )
        .expect("Echo drive setting schema is valid")]
    }
}
