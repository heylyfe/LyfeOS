mod common;

use notifications_core::{
    FakeBackend, FixedActivity, FixedPresence, NotificationConfig, Now, PolicyState, Severity,
    SystemPresence, Thumbnail,
};
use screenshot::{
    load_settings_from, parse_setting_value, set_setting_from_str, write_setting, ClipboardPayload,
    CopiedImage, Feedback, Frame, ScreenshotConfig,
};
use settings::{
    SettingValue, SCREENSHOT_AUTO_SAVE, SCREENSHOT_DEFAULT_MODE, SCREENSHOT_HOTKEY,
    SCREENSHOT_NOTEPAD_VAULT, SCREENSHOT_NOTIFICATION, SCREENSHOT_SOUND,
};

const NOW: Now = Now {
    unix_secs: 1_000_000,
    local_minute: 720,
};

fn copied(save_error: Option<String>) -> CopiedImage {
    let frame = Frame::packed_bgra(2, 3, vec![255; 2 * 3 * 4]).unwrap();
    CopiedImage {
        payload: ClipboardPayload::new(frame).unwrap(),
        clipboard_attempts: 1,
        saved_path: None,
        save_error,
        history_error: None,
    }
}

fn feedback(config: &ScreenshotConfig) -> Feedback<FakeBackend> {
    Feedback::new(
        config,
        NotificationConfig::default(),
        FakeBackend::default(),
        Box::new(FixedActivity(PolicyState::Normal)),
        Box::new(FixedPresence(SystemPresence::Available)),
    )
}

#[test]
fn copied_toast_has_thumbnail_dimensions_and_sound_preference() {
    let config = ScreenshotConfig {
        sound: false,
        ..Default::default()
    };
    let mut feedback = feedback(&config);
    let thumbnail = Thumbnail::new("/tmp/screenshot-thumbnail.png", "Copied region").unwrap();
    feedback
        .copied(&copied(None), Some(&thumbnail), NOW)
        .unwrap();
    let backend = feedback.notifier().backend();
    assert_eq!(backend.shown.len(), 1);
    assert_eq!(backend.shown[0].1.title, "Copied");
    assert!(backend.shown[0].1.body.contains("2 × 3"));
    assert_eq!(backend.silent, vec![(1, true)]);
    assert_eq!(backend.thumbnails.len(), 1);
}

#[test]
fn notifications_can_be_disabled_without_affecting_copy() {
    let config = ScreenshotConfig {
        notification: false,
        ..Default::default()
    };
    let mut feedback = feedback(&config);
    let receipt = feedback.copied(&copied(None), None, NOW).unwrap();
    assert!(receipt.is_none());
    assert!(feedback.notifier().backend().shown.is_empty());
}

#[test]
fn auto_save_failure_is_visible_but_copy_still_succeeds() {
    let mut feedback = feedback(&ScreenshotConfig::default());
    feedback
        .copied(&copied(Some("disk full".to_owned())), None, NOW)
        .unwrap();
    let backend = feedback.notifier().backend();
    assert_eq!(backend.shown[0].1.severity, Severity::Warning);
    assert_eq!(backend.shown[0].1.title, "Copied; auto-save failed");
    assert!(backend.shown[0].1.body.contains("disk full"));
}

#[test]
fn text_toast_reports_characters_and_history_warnings() {
    let mut feedback = feedback(&ScreenshotConfig::default());
    feedback
        .text_copied(11, Some("history was not updated"), NOW)
        .unwrap();
    let backend = feedback.notifier().backend();
    assert_eq!(backend.shown.len(), 1);
    assert_eq!(backend.shown[0].1.title, "Text copied; warning");
    assert_eq!(backend.shown[0].1.severity, Severity::Warning);
    assert!(backend.shown[0].1.body.contains("11 characters"));
    assert!(backend.shown[0].1.body.contains("history was not updated"));
}

#[test]
fn colour_toast_contains_the_exact_hex_value() {
    let mut feedback = feedback(&ScreenshotConfig::default());
    feedback.color_copied("#00ABFF", NOW).unwrap();
    let backend = feedback.notifier().backend();
    assert_eq!(backend.shown[0].1.title, "Colour copied");
    assert!(backend.shown[0].1.body.contains("#00ABFF"));
}

#[test]
fn vault_toast_contains_the_markdown_link_and_history_warning() {
    let mut feedback = feedback(&ScreenshotConfig::default());
    feedback
        .vault_link_copied(
            "![](/Attachments/screenshot.png)",
            Some("history was not updated"),
            NOW,
        )
        .unwrap();
    let backend = feedback.notifier().backend();
    assert_eq!(backend.shown[0].1.title, "Notepad link copied; warning");
    assert_eq!(backend.shown[0].1.severity, Severity::Warning);
    assert!(backend.shown[0]
        .1
        .body
        .contains("![](/Attachments/screenshot.png)"));
    assert!(backend.shown[0].1.body.contains("history was not updated"));
}

#[test]
fn image_toast_reports_a_history_warning_without_changing_the_copy() {
    let mut image = copied(None);
    image.history_error = Some("history was not updated".to_owned());
    let mut feedback = feedback(&ScreenshotConfig::default());
    feedback.copied(&image, None, NOW).unwrap();
    let backend = feedback.notifier().backend();
    assert_eq!(backend.shown[0].1.title, "Copied; history not updated");
    assert_eq!(backend.shown[0].1.severity, Severity::Warning);
}

#[test]
fn long_errors_are_clipped_to_the_notification_limit() {
    let mut feedback = feedback(&ScreenshotConfig::default());
    feedback.error(&"x".repeat(2000), NOW).unwrap();
    assert_eq!(
        feedback.notifier().backend().shown[0]
            .1
            .body
            .chars()
            .count(),
        notifications_core::MAX_BODY_CHARS
    );
}

#[test]
fn repeated_copies_are_not_deduplicated() {
    let mut feedback = feedback(&ScreenshotConfig::default());
    feedback.copied(&copied(None), None, NOW).unwrap();
    feedback.copied(&copied(None), None, NOW).unwrap();
    assert_eq!(feedback.notifier().backend().shown.len(), 2);
}

#[test]
fn settings_load_defaults_and_persist_through_the_shared_store() {
    let directory = common::TempDir::new();
    let path = directory.path().join("config.json");
    let loaded = load_settings_from(&path).unwrap();
    assert_eq!(loaded.screenshot, ScreenshotConfig::default());

    write_setting(&path, SCREENSHOT_HOTKEY, SettingValue::from("Ctrl+Alt+S")).unwrap();
    write_setting(
        &path,
        SCREENSHOT_DEFAULT_MODE,
        SettingValue::from("monitor"),
    )
    .unwrap();
    write_setting(&path, SCREENSHOT_AUTO_SAVE, SettingValue::Bool(true)).unwrap();
    write_setting(&path, SCREENSHOT_SOUND, SettingValue::Bool(false)).unwrap();
    write_setting(&path, SCREENSHOT_NOTIFICATION, SettingValue::Bool(false)).unwrap();
    let vault = directory.path().join("vault");
    write_setting(
        &path,
        SCREENSHOT_NOTEPAD_VAULT,
        SettingValue::from(vault.to_string_lossy().to_string()),
    )
    .unwrap();
    let loaded = load_settings_from(&path).unwrap();
    assert_eq!(loaded.screenshot.hotkey.to_string(), "Ctrl+Alt+S");
    assert_eq!(loaded.screenshot.default_mode.as_str(), "monitor");
    assert!(loaded.screenshot.auto_save);
    assert!(!loaded.screenshot.sound);
    assert!(!loaded.screenshot.notification);
    assert_eq!(
        loaded.screenshot.notepad_vault,
        vault.to_string_lossy().to_string()
    );
}

#[test]
fn notification_settings_share_the_same_per_user_file() {
    let directory = common::TempDir::new();
    let path = directory.path().join("config.json");
    write_setting(
        &path,
        notifications_core::settings::ENABLED,
        SettingValue::Bool(false),
    )
    .unwrap();
    write_setting(&path, SCREENSHOT_SOUND, SettingValue::Bool(false)).unwrap();
    let loaded = load_settings_from(&path).unwrap();
    assert!(!loaded.notifications.enabled);
    assert!(!loaded.screenshot.sound);
}

#[test]
fn config_command_values_are_validated_and_read_back() {
    assert_eq!(
        parse_setting_value(SCREENSHOT_HOTKEY, "control+alt+print screen").unwrap(),
        SettingValue::from("Ctrl+Alt+PrintScreen")
    );
    assert!(parse_setting_value(SCREENSHOT_HOTKEY, "Alt+F4").is_err());
    assert!(parse_setting_value(SCREENSHOT_HOTKEY, "Ctrl+Alt+P").is_err());
    assert!(parse_setting_value(SCREENSHOT_HOTKEY, "Ctrl+Alt+K").is_err());
    assert!(parse_setting_value(SCREENSHOT_AUTO_SAVE, "yes").is_err());
    assert!(parse_setting_value(SCREENSHOT_NOTEPAD_VAULT, "relative/vault").is_err());
    assert!(parse_setting_value("screenshot.unknown", "true").is_err());

    let directory = common::TempDir::new();
    let path = directory.path().join("config.json");
    let loaded = set_setting_from_str(&path, SCREENSHOT_AUTO_SAVE, "true").unwrap();
    assert!(loaded.screenshot.auto_save);
    let loaded = set_setting_from_str(&path, SCREENSHOT_SOUND, "false").unwrap();
    assert!(loaded.screenshot.auto_save);
    assert!(!loaded.screenshot.sound);
}

#[test]
fn invalid_persisted_hotkey_fails_closed() {
    let directory = common::TempDir::new();
    let path = directory.path().join("config.json");
    std::fs::write(
        &path,
        r#"{"version":2,"values":{"screenshot.hotkey":{"type":"string","value":"Win+L"}}}"#,
    )
    .unwrap();
    assert!(load_settings_from(&path).is_err());
    assert!(write_setting(&path, SCREENSHOT_HOTKEY, SettingValue::from("Win+L")).is_err());
}
