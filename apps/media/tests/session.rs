mod common;

use common::{FakeBackend, TestFolder};
use image::ImageFormat;
use media::{MediaKind, MediaSession, PlaybackStatus, UnsupportedBackend};

#[test]
fn image_navigation_copy_and_failed_decode_preserve_state() {
    let folder = TestFolder::new();
    let first = folder.write_image("a.png", ImageFormat::Png, 3, 2);
    folder.write_image("b.png", ImageFormat::Png, 5, 4);
    folder.write("c.mp3", b"fake audio for backend");
    let mut session = MediaSession::new(FakeBackend::default());
    session
        .open(&first, 100.0, 100.0)
        .expect("open first image");
    session.step(1, 100.0, 100.0).expect("open second image");
    assert_eq!(
        session.current_item().expect("current item").name(),
        "b.png"
    );
    session.rotate_clockwise().expect("rotate image");
    session.copy_current().expect("copy image");
    assert_eq!(session.backend().copies, vec![(4, 5)]);
    session
        .step(1, 100.0, 100.0)
        .expect("open audio in playlist");
    assert_eq!(
        session.current_item().expect("current item").name(),
        "c.mp3"
    );
    session.step(1, 100.0, 100.0).expect("wrap to first item");
    assert_eq!(
        session.current_item().expect("current item").name(),
        "a.png"
    );

    folder.write("0-broken.png", b"broken");
    let broken = folder.path().join("0-broken.png");
    let mut other = MediaSession::new(FakeBackend::default());
    other
        .open(&broken, 100.0, 100.0)
        .expect_err("broken image must fail");
    assert!(other.current_item().is_none());
    other.open(&first, 100.0, 100.0).expect("open valid image");
    other
        .step(-1, 100.0, 100.0)
        .expect("a broken neighbor is passed over");
    assert_eq!(other.current_item().expect("item behind").name(), "c.mp3");
    assert!(other.status().contains("skipped 1"), "{}", other.status());
}

#[test]
fn failed_playback_replacement_preserves_the_current_item() {
    let folder = TestFolder::new();
    let first = folder.write("a.mp3", b"first");
    folder.write("b.mp3", b"second");
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&first, 100.0, 100.0).expect("open first");
    session.toggle_playback().expect("play first");
    session.backend_mut().fail_open = true;

    session.step(1, 100.0, 100.0).expect_err("injected failure");

    assert_eq!(session.current_item().expect("current item").path(), first);
    assert_eq!(
        session.playback().expect("playback").status,
        PlaybackStatus::Playing
    );
    assert_eq!(session.backend().opens.len(), 1);
}

#[test]
fn playback_commands_are_clamped_and_refreshed_from_the_backend() {
    let folder = TestFolder::new();
    let audio = folder.write("audio.mp3", b"fake audio for backend");
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&audio, 100.0, 100.0).expect("open fake audio");
    assert_eq!(session.backend().opens[0].1, MediaKind::Audio);
    session.toggle_playback().expect("play");
    assert_eq!(
        session.playback().expect("playback").status,
        PlaybackStatus::Playing
    );
    session.toggle_playback().expect("pause");
    assert_eq!(
        session.playback().expect("playback").status,
        PlaybackStatus::Paused
    );
    session.seek_by(30.0).expect("seek forward");
    session.seek_by(-100.0).expect("clamp to start");
    session.seek_by(1000.0).expect("clamp to duration");
    assert_eq!(session.backend().seeks, vec![30.0, 0.0, 120.0]);
    session.set_volume(2.0).expect("clamp volume");
    session.set_volume(-1.0).expect("clamp volume");
    assert_eq!(session.backend().volumes, vec![1.0, 0.0]);
    session.toggle_mute().expect("mute");
    assert!(session.playback().expect("playback").muted);
    assert_eq!(session.backend().plays, 1);
    assert_eq!(session.backend().pauses, 1);
}

#[test]
fn image_commands_reject_playback_and_playback_rejects_image_commands() {
    let folder = TestFolder::new();
    let image = folder.write_image("image.png", ImageFormat::Png, 2, 2);
    let audio = folder.write("audio.mp3", b"fake");
    let mut images = MediaSession::new(FakeBackend::default());
    images.open(&image, 100.0, 100.0).expect("open image");
    assert!(images.toggle_playback().is_err());
    let mut playback = MediaSession::new(FakeBackend::default());
    playback.open(&audio, 100.0, 100.0).expect("open audio");
    assert!(playback.rotate_clockwise().is_err());
    assert!(playback.copy_current().is_err());
}

#[test]
fn unsupported_backend_reports_audio_without_panicking() {
    let folder = TestFolder::new();
    let audio = folder.write("audio.mp3", b"fake");
    let mut session = MediaSession::new(UnsupportedBackend);
    assert!(session.open(&audio, 100.0, 100.0).is_err());
    assert!(session.current_item().is_none());
}
