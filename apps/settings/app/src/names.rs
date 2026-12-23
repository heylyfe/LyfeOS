use notifications_core::settings as notifications;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    None,
    Bytes,
    Seconds,
    /// Minutes after midnight.
    ClockMinutes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    /// Other words that find it.
    pub words: &'static str,
    pub unit: Unit,
}

const NAMES: &[(&str, &str, &str, Unit)] = &[
    (
        "accessibility.reduced_motion",
        "Less motion in LyfeOS apps",
        "animation accessibility mouvement",
        Unit::None,
    ),
    (
        "appearance.theme",
        "Theme of LyfeOS apps",
        "dark light mode colour color contrast sombre clair",
        Unit::None,
    ),
    (
        "clipboard.excluded_apps",
        "Clipboard: apps it never records",
        "password privacy history",
        Unit::None,
    ),
    (
        "clipboard.hotkey",
        "Clipboard: shortcut",
        "hotkey keyboard key raccourci",
        Unit::None,
    ),
    (
        "clipboard.retention.max_age_seconds",
        "Clipboard: forget items after (0 is never)",
        "history retention days",
        Unit::Seconds,
    ),
    (
        "clipboard.retention.max_entries",
        "Clipboard: how many items to keep",
        "history retention",
        Unit::None,
    ),
    (
        "clipboard.retention.max_entry_bytes",
        "Clipboard: largest item to keep",
        "history size",
        Unit::Bytes,
    ),
    (
        "clipboard.retention.max_total_bytes",
        "Clipboard: space for all items",
        "history size storage",
        Unit::Bytes,
    ),
    (
        "clipboard.sensitive_filter",
        "Clipboard: skip passwords and other secrets",
        "privacy sensitive",
        Unit::None,
    ),
    (
        "echo.big_engine",
        "Echo: what runs the bigger model, for long requests",
        "agent ai model llm engine llama unsloth strata radiance claude codex chatgpt openai mistral api cloud",
        Unit::None,
    ),
    (
        "echo.big_model",
        "Echo: name of the bigger model",
        "agent ai model llm loyal haiku sonnet opus fable luna terra sol astra mistral",
        Unit::None,
    ),
    (
        "echo.big_url",
        "Echo: address of the bigger model, if not the usual one",
        "agent ai model llm engine url port",
        Unit::None,
    ),
    (
        "echo.cloud_sees_screen",
        "Echo: a cloud model may see my screen (names, text and a picture)",
        "agent ai model claude codex chatgpt openai mistral api privacy",
        Unit::None,
    ),
    (
        "echo.drive_enabled",
        "Echo: may use mouse and keyboard, after asking each time",
        "agent drive control ai",
        Unit::None,
    ),
    (
        "echo.engine",
        "Echo: what runs the quick model, on this PC or in the cloud",
        "agent ai model llm engine llama unsloth strata radiance claude codex chatgpt openai mistral api cloud",
        Unit::None,
    ),
    (
        "echo.engine_url",
        "Echo: address of the quick model, if not the usual one",
        "agent ai model llm engine url port",
        Unit::None,
    ),
    (
        "echo.model",
        "Echo: name of the quick model",
        "agent ai model llm lfm haiku sonnet opus fable luna terra sol astra mistral",
        Unit::None,
    ),
    (
        "echo.show_outline",
        "Echo: outline around the screen while it acts",
        "agent ai",
        Unit::None,
    ),
    (
        "echo.show_pill",
        "Echo: status pill while it acts",
        "agent ai",
        Unit::None,
    ),
    (
        "echo.voice_drive",
        "Echo: do what I say, asking only before risky steps",
        "agent voice drive control ai skydive jarvis",
        Unit::None,
    ),
    (
        "echo.words",
        "Echo: names and words I often say",
        "agent ai voice misheard vocabulary",
        Unit::None,
    ),
    (
        "gaming.mode",
        "Game mode",
        "game gaming quiet jeu fps",
        Unit::None,
    ),
    (
        "helper.record_clipboard",
        "Save everything I copy",
        "helper clipboard history record",
        Unit::None,
    ),
    (
        "jarvis.host.push_to_talk_hotkey",
        "JARVIS: talk shortcut",
        "hotkey keyboard voice raccourci",
        Unit::None,
    ),
    (
        "jarvis.pill.companion",
        "JARVIS: your companion",
        "pet cat sprite pixel animal compagnon chat",
        Unit::None,
    ),
    (
        "jarvis.pill.enabled",
        "JARVIS: status pill",
        "voice ai",
        Unit::None,
    ),
    (
        "jarvis.pill.my_pets",
        "JARVIS: pets you added",
        "companion code sprite pixel compagnon",
        Unit::None,
    ),
    (
        "jarvis.pill.reduced_motion",
        "JARVIS: less motion in the pill",
        "animation",
        Unit::None,
    ),
    (
        "jarvis.pill.show_over_fullscreen",
        "JARVIS: pill over full-screen apps",
        "game",
        Unit::None,
    ),
    (
        "screenshot.annotate",
        "Screenshot: draw on it before saving",
        "annotate edit",
        Unit::None,
    ),
    (
        "screenshot.auto_save",
        "Screenshot: save to a file by itself",
        "capture",
        Unit::None,
    ),
    (
        "screenshot.default_mode",
        "Screenshot: what it captures",
        "region window monitor desktop",
        Unit::None,
    ),
    (
        "screenshot.hotkey",
        "Screenshot: shortcut",
        "hotkey keyboard print screen raccourci",
        Unit::None,
    ),
    (
        "screenshot.notepad_vault",
        "Screenshot: notes folder it can add to",
        "vault notepad",
        Unit::None,
    ),
    (
        "screenshot.notification",
        "Screenshot: notification after a capture",
        "",
        Unit::None,
    ),
    (
        "screenshot.save_folder",
        "Screenshot: folder to save in",
        "path pictures dossier",
        Unit::None,
    ),
    (
        "screenshot.sound",
        "Screenshot: shutter sound",
        "audio",
        Unit::None,
    ),
    (
        "updates.automatic",
        "LyfeOS updates: install by themselves",
        "automatic update",
        Unit::None,
    ),
    (
        "updates.channel",
        "LyfeOS updates: channel",
        "beta stable pinned",
        Unit::None,
    ),
    (
        "updates.pinned_version",
        "LyfeOS updates: version to stay on",
        "pinned",
        Unit::None,
    ),
    (
        "vault_mcp.exclude",
        "AI and your notes: folders it never reads",
        "vault mcp privacy",
        Unit::None,
    ),
    (
        "vault_mcp.root",
        "AI and your notes: notes folder",
        "vault mcp path",
        Unit::None,
    ),
    (
        "vault_mcp.writes.enabled",
        "AI and your notes: may change notes",
        "vault mcp write",
        Unit::None,
    ),
    (
        notifications::ENABLED,
        "Notifications from LyfeOS apps",
        "alerts toast",
        Unit::None,
    ),
    (
        notifications::QUIET_HOURS_ENABLED,
        "Notifications: quiet hours",
        "night do not disturb silence",
        Unit::None,
    ),
    (
        notifications::QUIET_HOURS_START,
        "Notifications: quiet hours start",
        "night",
        Unit::ClockMinutes,
    ),
    (
        notifications::QUIET_HOURS_END,
        "Notifications: quiet hours end",
        "morning",
        Unit::ClockMinutes,
    ),
    (
        notifications::SILENCE_WHILE_GAMING,
        "Notifications: silent while you play a game",
        "gaming",
        Unit::None,
    ),
    (
        notifications::CRITICAL_BREAKS_THROUGH,
        "Notifications: critical ones always show",
        "important",
        Unit::None,
    ),
    (
        notifications::RATE_LIMIT_PER_MINUTE,
        "Notifications: most per minute",
        "limit",
        Unit::None,
    ),
    (
        notifications::DEDUP_WINDOW_SECONDS,
        "Notifications: hide repeats for",
        "duplicate",
        Unit::Seconds,
    ),
    (
        notifications::HISTORY_MAX_ENTRIES,
        "Notifications: how many to keep in history",
        "",
        Unit::None,
    ),
    (
        notifications::HISTORY_MAX_AGE_DAYS,
        "Notifications: days to keep in history",
        "",
        Unit::None,
    ),
];

pub fn describe(key: &str) -> Named {
    if let Some((_, name, words, unit)) = NAMES.iter().find(|entry| entry.0 == key) {
        return Named {
            name: (*name).to_owned(),
            words,
            unit: *unit,
        };
    }
    for (source, _) in notifications::KNOWN_SOURCES {
        let app = source.replace(['-', '_'], " ");
        let name = if key == notifications::source_enabled_key(source) {
            format!("Notifications from {app}")
        } else if key == notifications::source_min_severity_key(source) {
            format!("Notifications from {app}: least important to show")
        } else {
            continue;
        };
        return Named {
            name,
            words: "alerts severity",
            unit: Unit::None,
        };
    }
    // A setting added later still shows, under its key.
    Named {
        name: key.to_owned(),
        words: "",
        unit: Unit::None,
    }
}
