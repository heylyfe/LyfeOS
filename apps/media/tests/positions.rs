mod common;

use common::{FakeBackend, TestFolder};
use media::{MediaSession, PlaybackStatus, PositionStore};
use std::path::PathBuf;
use std::time::Duration;

#[test]
fn video_position_waits_for_metadata_then_round_trips_and_clears_on_end() {
    let folder = TestFolder::new();
    let video =
        std::fs::canonicalize(folder.write("movie.mp4", b"video")).expect("canonical video");
    let store_path = folder.path().join("state").join("positions.json");
    let mut store = PositionStore::load(store_path.clone()).expect("new store");
    store.remember(&video, Duration::from_secs(42), false);
    store.flush().expect("save initial position");

    let loaded = PositionStore::load(store_path.clone()).expect("reload store");
    let mut session = MediaSession::with_positions(FakeBackend::default(), loaded);
    session.backend_mut().unknown_duration = true;
    session.open(&video, 100.0, 100.0).expect("open video");
    session.refresh_playback().expect("metadata still unknown");
    assert!(session.backend().seeks.is_empty());
    session.flush_positions().expect("no premature overwrite");
    assert_eq!(
        PositionStore::load(store_path.clone())
            .expect("reload pending store")
            .resume(&video),
        Some(Duration::from_secs(42))
    );

    session.backend_mut().snapshot.duration = Some(Duration::from_secs(120));
    session.refresh_playback().expect("resume after metadata");
    assert_eq!(session.backend().seeks, vec![42.0]);
    assert_eq!(
        session.playback().expect("playback").position,
        Duration::from_secs(42)
    );

    session.backend_mut().snapshot.position = Duration::from_secs(50);
    session.backend_mut().snapshot.status = PlaybackStatus::Playing;
    session.refresh_playback().expect("remember new position");
    session.flush_positions().expect("flush new position");
    assert_eq!(
        PositionStore::load(store_path.clone())
            .expect("reload updated store")
            .resume(&video),
        Some(Duration::from_secs(50))
    );

    session.backend_mut().snapshot.position = Duration::from_secs(120);
    session.backend_mut().snapshot.status = PlaybackStatus::Ended;
    session.refresh_playback().expect("remember ended");
    session.flush_positions().expect("flush ended");
    let cleared = PositionStore::load(store_path).expect("reload cleared store");
    assert_eq!(cleared.len(), 0);
    assert_eq!(cleared.resume(&video), None);
}

#[test]
fn audio_does_not_seek_to_a_saved_position() {
    let folder = TestFolder::new();
    let audio =
        std::fs::canonicalize(folder.write("audio.mp3", b"audio")).expect("canonical audio");
    let store_path = folder.path().join("positions.json");
    let mut store = PositionStore::load(store_path).expect("new store");
    store.remember(&audio, Duration::from_secs(42), false);
    let mut session = MediaSession::with_positions(FakeBackend::default(), store);
    session.open(&audio, 100.0, 100.0).expect("open audio");
    session.refresh_playback().expect("refresh audio");
    assert!(session.backend().seeks.is_empty());
}

#[test]
fn store_is_bounded_and_corrupt_input_is_not_rewritten() {
    let mut store = PositionStore::default();
    for index in 0..=256 {
        store.remember(
            &PathBuf::from(format!("video-{index}.mp4")),
            Duration::from_secs(1),
            false,
        );
    }
    assert_eq!(store.len(), 256);
    assert_eq!(store.resume(&PathBuf::from("video-0.mp4")), None);
    assert_eq!(
        store.resume(&PathBuf::from("video-256.mp4")),
        Some(Duration::from_secs(1))
    );

    let folder = TestFolder::new();
    let path = folder.write("positions.json", b"not json");
    assert!(PositionStore::load(path.clone()).is_err());
    assert_eq!(
        std::fs::read(path).expect("read corrupt store"),
        b"not json"
    );
}
