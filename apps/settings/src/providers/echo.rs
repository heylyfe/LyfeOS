use crate::{SettingRule, SettingSchema, SettingValue, SettingsProvider};

pub const ECHO_DRIVE_ENABLED: &str = "echo.drive_enabled";
pub const ECHO_SHOW_OUTLINE: &str = "echo.show_outline";
pub const ECHO_SHOW_PILL: &str = "echo.show_pill";
pub const ECHO_VOICE_DRIVE: &str = "echo.voice_drive";

/// Which program runs Echo's model, where it listens and which model it uses.
pub const ECHO_ENGINE: &str = "echo.engine";
pub const ECHO_ENGINE_URL: &str = "echo.engine_url";
pub const ECHO_MODEL: &str = "echo.model";
/// The same for a second, bigger model that only gets long requests.
pub const ECHO_BIG_ENGINE: &str = "echo.big_engine";
pub const ECHO_BIG_URL: &str = "echo.big_url";
pub const ECHO_BIG_MODEL: &str = "echo.big_model";
pub const ECHO_WORDS: &str = "echo.words";
/// Lets a cloud model see the screen: names, text and a picture.
pub const ECHO_CLOUD_SEES_SCREEN: &str = "echo.cloud_sees_screen";
/// The engine choice that leaves the model to desktop-agent.json.
pub const ECHO_ENGINE_FROM_FILE: &str = "from file";
pub const ECHO_BIG_ENGINE_OFF: &str = "off";

pub struct EchoSettingsProvider;

fn models() -> impl Iterator<Item = SettingSchema> {
    let engine = |none: &str| SettingRule::Choice {
        options: [
            none,
            "llama.cpp",
            "unsloth",
            "strata",
            "radiance",
            "other",
            "claude code",
            "codex",
            "claude api",
            "openai api",
            "mistral api",
            "other api",
        ]
        .map(String::from)
        .to_vec(),
    };
    let text = || SettingRule::String {
        max_length: Some(200),
    };
    let words = SettingRule::StringList {
        max_items: Some(50),
        max_item_length: Some(40),
    };
    [
        (
            ECHO_ENGINE,
            ECHO_ENGINE_FROM_FILE.into(),
            engine(ECHO_ENGINE_FROM_FILE),
        ),
        (ECHO_ENGINE_URL, "".into(), text()),
        (ECHO_MODEL, "".into(), text()),
        (
            ECHO_BIG_ENGINE,
            ECHO_BIG_ENGINE_OFF.into(),
            engine(ECHO_BIG_ENGINE_OFF),
        ),
        (ECHO_BIG_URL, "".into(), text()),
        (ECHO_BIG_MODEL, "".into(), text()),
        (ECHO_WORDS, SettingValue::StringList(Vec::new()), words),
    ]
    .into_iter()
    .map(|(key, default, rule)| {
        SettingSchema::new(key, default, rule).expect("Echo setting schema is valid")
    })
}

impl SettingsProvider for EchoSettingsProvider {
    fn settings(&self) -> Vec<SettingSchema> {
        [
            (ECHO_DRIVE_ENABLED, false),
            (ECHO_SHOW_OUTLINE, true),
            (ECHO_SHOW_PILL, true),
            (ECHO_VOICE_DRIVE, false),
            (ECHO_CLOUD_SEES_SCREEN, false),
        ]
        .into_iter()
        .map(|(key, default)| {
            SettingSchema::new(key, SettingValue::Bool(default), SettingRule::Boolean)
                .expect("Echo setting schema is valid")
        })
        .chain(models())
        .collect()
    }
}
