use lyfe_voice::core_contract::Language;
use settings::{
    schema_for_key, PerUserConfigBackend, PushToTalkHotkey, SettingValue, SettingsBackend,
    CLIPBOARD_HOTKEY, JARVIS_HOST_PUSH_TO_TALK_HOTKEY, SCREENSHOT_HOTKEY,
};
use std::path::{Path, PathBuf};

pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+D";
pub const RESERVED_HOTKEYS: &[(&str, &str)] = &[
    ("Ctrl+Alt+A", "Control Centre"),
    ("Ctrl+Alt+B", "Clipboard paste next"),
    ("Ctrl+Alt+C", "Calculator copy"),
    ("Ctrl+Alt+J", "JARVIS push-to-talk"),
    ("Ctrl+Alt+K", "Screenshot colour picker"),
    ("Ctrl+Alt+M", "Notes quick capture"),
    ("Ctrl+Alt+N", "Screenshot Notepad export"),
    ("Ctrl+Alt+P", "Screenshot pin"),
    ("Ctrl+Alt+R", "Screenshot history"),
    ("Ctrl+Alt+T", "Screenshot OCR"),
    ("Ctrl+Alt+V", "Clipboard"),
    ("Ctrl+Space", "Launcher"),
    ("Alt+Space", "Search"),
    ("Ctrl+Alt+Space", "Search fallback"),
];

pub fn parse_language(value: &str) -> Result<Language, String> {
    match value {
        "en" => Ok(Language::English),
        "fr" => Ok(Language::French),
        _ => Err("language must be en or fr".to_string()),
    }
}

pub fn select_model<'a>(
    language: Language,
    english: &'a Path,
    french: &'a Path,
) -> Result<&'a Path, String> {
    match language {
        Language::English => Ok(english),
        Language::French => Ok(french),
        Language::Unknown => Err("dictation language must be en or fr".into()),
    }
}

pub fn parse_hotkey(value: &str) -> Result<PushToTalkHotkey, String> {
    let hotkey = PushToTalkHotkey::parse(value).map_err(|error| error.to_string())?;
    let key = hotkey.virtual_key();
    if hotkey.windows {
        return Err("the Win modifier is reserved; choose Ctrl, Alt, or Shift combinations".into());
    }
    if !matches!(key, 0x30..=0x5A | 0x70..=0x87) {
        return Err("dictation hotkeys must use a letter, number, or F1-F24 key".into());
    }
    ensure_no_conflicts(hotkey, RESERVED_HOTKEYS.iter().copied())?;
    Ok(hotkey)
}

pub fn ensure_no_conflicts<'a>(
    hotkey: PushToTalkHotkey,
    others: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<(), String> {
    let selected = HotkeyId::from_label(&hotkey.label())
        .ok_or_else(|| "could not normalize the dictation hotkey".to_string())?;
    for (label, owner) in others {
        if HotkeyId::from_label(label).as_ref() == Some(&selected) {
            return Err(format!(
                "dictation hotkey {} conflicts with {owner} ({label}); choose another hotkey",
                hotkey.label()
            ));
        }
    }
    Ok(())
}

pub fn ensure_no_settings_conflicts(
    hotkey: PushToTalkHotkey,
    path: Option<PathBuf>,
) -> Result<(), String> {
    let path = match path {
        Some(path) => path,
        None => PerUserConfigBackend::default_path().map_err(|error| error.to_string())?,
    };
    let mut backend = PerUserConfigBackend::new(path);
    let configured = [
        (CLIPBOARD_HOTKEY, "clipboard.hotkey"),
        (SCREENSHOT_HOTKEY, "screenshot.hotkey"),
        (JARVIS_HOST_PUSH_TO_TALK_HOTKEY, "JARVIS push-to-talk"),
    ];
    for (key, owner) in configured {
        let value = match backend.read(key).map_err(|error| error.to_string())? {
            Some(value) => value,
            None => schema_for_key(key)
                .ok_or_else(|| format!("missing schema for {key}"))?
                .default_value()
                .clone(),
        };
        let SettingValue::String(label) = value else {
            return Err(format!("{key} must be a string"));
        };
        ensure_no_conflicts(hotkey, [(label.as_str(), owner)])?;
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
struct HotkeyId {
    modifiers: u8,
    key: String,
}

impl HotkeyId {
    fn from_label(label: &str) -> Option<Self> {
        let mut modifiers = 0;
        let mut key = None;
        for part in label.split('+') {
            let part = part.trim().to_ascii_lowercase();
            match part.as_str() {
                "ctrl" | "control" => modifiers |= 1,
                "alt" => modifiers |= 2,
                "shift" => modifiers |= 4,
                "win" | "windows" | "super" | "meta" => modifiers |= 8,
                _ if key.is_none() && !part.is_empty() => {
                    key = Some(match part.as_str() {
                        "arrowleft" | "left" => "left".to_string(),
                        "arrowright" | "right" => "right".to_string(),
                        "arrowup" | "up" => "up".to_string(),
                        "arrowdown" | "down" => "down".to_string(),
                        "print_screen" | "print screen" | "printscreen" => {
                            "printscreen".to_string()
                        }
                        "return" => "enter".to_string(),
                        "esc" => "escape".to_string(),
                        "del" => "delete".to_string(),
                        "ins" => "insert".to_string(),
                        other => other.to_string(),
                    });
                }
                _ => return None,
            }
        }
        Some(Self {
            modifiers,
            key: key?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_valid_and_every_reserved_shortcut_is_rejected() {
        assert_eq!(
            parse_hotkey(DEFAULT_HOTKEY).unwrap().label(),
            DEFAULT_HOTKEY
        );
        for (hotkey, _) in RESERVED_HOTKEYS {
            if PushToTalkHotkey::parse(hotkey).is_ok() {
                assert!(parse_hotkey(hotkey).is_err(), "accepted {hotkey}");
            }
        }
    }

    #[test]
    fn conflict_comparison_normalizes_order_and_key_names() {
        let selected = parse_hotkey("Ctrl+Alt+D").unwrap();
        assert!(ensure_no_conflicts(selected, [("alt+control+d", "test app")]).is_err());
        let left = PushToTalkHotkey::parse("Ctrl+Alt+Left").unwrap();
        assert!(ensure_no_conflicts(left, [("Ctrl+Alt+ArrowLeft", "test app")]).is_err());
    }

    #[test]
    fn unsafe_or_ambiguous_keys_are_rejected() {
        for value in [
            "Ctrl+Alt+Enter",
            "Ctrl+Alt+Esc",
            "Ctrl+Alt+Tab",
            "Ctrl+Alt+Space",
            "Ctrl+Win+D",
            "Ctrl+D",
            "D",
        ] {
            assert!(parse_hotkey(value).is_err(), "accepted {value}");
        }
    }

    #[test]
    fn configured_lyfeos_hotkeys_are_checked() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.json");
        std::fs::write(
            &path,
            r#"{
  "version": 2,
  "values": {
    "jarvis.host.push_to_talk_hotkey": { "type": "string", "value": "Ctrl+Alt+D" }
  }
}"#,
        )
        .unwrap();
        let hotkey = parse_hotkey(DEFAULT_HOTKEY).unwrap();
        assert!(ensure_no_settings_conflicts(hotkey, Some(path.clone())).is_err());
        std::fs::write(
            &path,
            r#"{
  "version": 2,
  "values": {
    "jarvis.host.push_to_talk_hotkey": { "type": "string", "value": "Ctrl+Alt+J" }
  }
}"#,
        )
        .unwrap();
        assert!(ensure_no_settings_conflicts(hotkey, Some(path)).is_ok());
    }

    #[test]
    fn language_is_explicit() {
        assert_eq!(parse_language("en").unwrap(), Language::English);
        assert_eq!(parse_language("fr").unwrap(), Language::French);
        assert!(parse_language("auto").is_err());
        assert!(parse_language("EN").is_err());
        let english = Path::new("en.tzf");
        let french = Path::new("fr.tzf");
        assert_eq!(
            select_model(Language::English, english, french).unwrap(),
            english
        );
        assert_eq!(
            select_model(Language::French, english, french).unwrap(),
            french
        );
        assert!(select_model(Language::Unknown, english, french).is_err());
    }
}
