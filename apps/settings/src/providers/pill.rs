use crate::{SettingRule, SettingSchema, SettingValue, SettingsProvider};
use design_tokens::pets;

pub const JARVIS_PILL_ENABLED: &str = "jarvis.pill.enabled";
pub const JARVIS_PILL_SHOW_OVER_FULLSCREEN: &str = "jarvis.pill.show_over_fullscreen";
pub const JARVIS_PILL_REDUCED_MOTION: &str = "jarvis.pill.reduced_motion";

/// The id of a pet in `design_tokens::pets`, or `none`.
pub const JARVIS_PILL_COMPANION: &str = "jarvis.pill.companion";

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
        .chain([SettingSchema::new(
            JARVIS_PILL_COMPANION,
            SettingValue::from(pets::DEFAULT),
            SettingRule::Choice {
                options: pets::all()
                    .iter()
                    .map(|pet| pet.id)
                    .chain([pets::NONE])
                    .map(str::to_owned)
                    .collect(),
            },
        )
        .expect("pet ids are valid choices")])
        .collect()
    }
}
