mod common;

use common::{FakeBackend, TestFolder};
use media::{MediaSession, MediaSettings, SubtitleSettings};

#[test]
fn volume_speed_and_subtitle_settings_round_trip() {
    let folder = TestFolder::new();
    let path = folder.path().join("settings.json");
    let mut settings = MediaSettings::load(path.clone()).unwrap();
    settings.set_volume(0.4);
    settings.set_rate(1.5);
    settings
        .set_subtitles(SubtitleSettings {
            enabled: true,
            lyrics: true,
            size_px: 24,
            delay_ms: 750,
        })
        .unwrap();
    settings.flush().unwrap();

    let loaded = MediaSettings::load(path).unwrap();
    assert_eq!(loaded.volume(), 0.4);
    assert_eq!(loaded.rate(), 1.5);
    assert_eq!(
        loaded.subtitles(),
        SubtitleSettings {
            enabled: true,
            lyrics: true,
            size_px: 24,
            delay_ms: 750,
        }
    );
}

#[test]
fn corrupt_settings_are_rejected_and_not_rewritten() {
    let folder = TestFolder::new();
    let path = folder.write("settings.json", b"not json");
    assert!(MediaSettings::load(path.clone()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"not json");
    folder.write(
        "settings.json",
        br#"{"version":1,"volume":1.0,"rate":9.0,"subtitles":{"enabled":false,"size_px":20,"delay_ms":0}}"#,
    );
    assert!(MediaSettings::load(path.clone()).is_err());
    folder.write(
        "settings.json",
        br#"{"version":1,"volume":1.0,"rate":1.0,"subtitles":{"enabled":false,"size_px":20,"delay_ms":-9223372036854775808}}"#,
    );
    assert!(MediaSettings::load(path).is_err());
}

#[test]
fn saved_volume_and_speed_are_applied_on_open_and_change_clamps() {
    let folder = TestFolder::new();
    let audio = folder.write("audio.mp3", b"fake audio");
    let settings_path = folder.path().join("settings.json");
    let mut settings = MediaSettings::load(settings_path.clone()).unwrap();
    settings.set_volume(0.35);
    settings.set_rate(1.25);
    let mut session =
        MediaSession::with_state(FakeBackend::default(), Default::default(), settings);
    session.open(&audio, 100.0, 100.0).unwrap();
    assert_eq!(session.playback().unwrap().volume, 0.35);
    assert_eq!(session.playback().unwrap().rate, 1.25);
    session.change_rate(0.25).unwrap();
    assert_eq!(session.playback().unwrap().rate, 1.5);
    session.change_rate(10.0).unwrap();
    assert_eq!(session.playback().unwrap().rate, 2.0);
    session.change_rate(-10.0).unwrap();
    assert_eq!(session.playback().unwrap().rate, 0.5);
    session.set_volume(0.8).unwrap();
    session.flush_state().unwrap();

    let loaded = MediaSettings::load(settings_path).unwrap();
    assert_eq!(loaded.volume(), 0.8);
    assert_eq!(loaded.rate(), 0.5);
}

#[test]
fn damaged_settings_are_set_aside_and_saving_works_again() {
    let folder = TestFolder::new();
    let path = folder.write("settings.json", b"not json");
    let (mut settings, notice) = MediaSettings::load_or_set_aside(path.clone());
    assert!(notice.expect("notice").contains("settings.damaged.json"));
    settings.set_volume(0.5);
    settings.flush().unwrap();
    assert_eq!(MediaSettings::load(path).unwrap().volume(), 0.5);
    assert_eq!(
        std::fs::read(folder.path().join("settings.damaged.json")).unwrap(),
        b"not json"
    );
}
