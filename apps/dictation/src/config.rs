use hotkeys::{Keys, Saved, Shortcut};
use lyfe_voice::core_contract::Language;
use settings::{PerUserConfigBackend, PushToTalkHotkey};
use std::path::PathBuf;

pub fn parse_language(value: &str) -> Result<Language, String> {
    match value {
        "en" => Ok(Language::English),
        "fr" => Ok(Language::French),
        _ => Err("language must be en or fr".to_string()),
    }
}

/// The keys from the command line, else the ones chosen in Settings. The file
/// `settings` is the shared one unless another is given.
pub fn chosen_hotkey(
    typed: Option<&str>,
    settings: Option<PathBuf>,
) -> Result<PushToTalkHotkey, String> {
    let path = match settings {
        Some(path) => path,
        None => PerUserConfigBackend::default_path().map_err(|error| error.to_string())?,
    };
    let saved = Saved::from_file(&path);
    let keys = match typed {
        Some(typed) => Keys::parse(typed)?,
        None => saved.keys(Shortcut::Dictation),
    };
    Shortcut::Dictation.check(keys)?;
    if let Some(other) = saved.clash(Shortcut::Dictation, keys) {
        return Err(format!(
            "{keys} already belongs to {}; choose another hotkey",
            other.about().name
        ));
    }
    PushToTalkHotkey::parse(&keys.to_string()).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_come_from_settings_and_may_not_belong_to_another_shortcut() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.json");
        let chosen = |typed| chosen_hotkey(typed, Some(path.clone()));
        assert_eq!(chosen(None).unwrap().label(), "Ctrl+Alt+D");
        for bad in [
            "Ctrl+Alt+Enter",
            "Ctrl+Alt+Space",
            "Ctrl+Win+D",
            "Ctrl+D",
            "D",
            "Ctrl+Alt+J",
        ] {
            assert!(chosen(Some(bad)).is_err(), "accepted {bad}");
        }
        std::fs::write(
            &path,
            r#"{"version":2,"values":{
                "hotkeys.dictation":{"type":"string","value":"Ctrl+Alt+F7"},
                "jarvis.host.push_to_talk_hotkey":{"type":"string","value":"Ctrl+Alt+D"}}}"#,
        )
        .unwrap();
        assert_eq!(chosen(None).unwrap().label(), "Ctrl+Alt+F7");
        assert!(chosen(Some("alt+control+d")).is_err());
        assert!(chosen(Some("Ctrl+Alt+J")).is_ok());
    }

    #[test]
    fn language_is_explicit() {
        assert_eq!(parse_language("en").unwrap(), Language::English);
        assert_eq!(parse_language("fr").unwrap(), Language::French);
        assert!(parse_language("auto").is_err());
        assert!(parse_language("EN").is_err());
    }
}
