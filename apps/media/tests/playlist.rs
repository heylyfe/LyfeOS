mod common;

use common::{FakeBackend, TestFolder};
use media::{MediaSession, PlaybackStatus, Repeat};

#[test]
fn queue_is_fifo_and_failed_load_does_not_consume_it() {
    let folder = TestFolder::new();
    let first = folder.write("a.mp3", b"a");
    let second = folder.write("b.mp3", b"b");
    let third = folder.write("c.mp3", b"c");
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&first, 100.0, 100.0).expect("open first");
    session.add_path(&third, true).expect("queue third");
    session.add_path(&second, true).expect("queue second");
    assert_eq!(session.library().expect("library").queue_len(), 2);

    session.backend_mut().fail_open = true;
    session.step(1, 100.0, 100.0).expect_err("injected failure");
    assert_eq!(session.current_item().expect("current").path(), first);
    assert_eq!(session.library().expect("library").queue_len(), 2);

    session.backend_mut().fail_open = false;
    session.step(1, 100.0, 100.0).expect("play queued third");
    assert_eq!(session.current_item().expect("current").path(), third);
    assert_eq!(session.library().expect("library").queue_len(), 1);
    session.step(1, 100.0, 100.0).expect("play queued second");
    assert_eq!(session.current_item().expect("current").path(), second);
    assert_eq!(session.library().expect("library").queue_len(), 0);
}

#[test]
fn repeat_one_reopens_the_current_item_and_off_stops_at_the_end() {
    let folder = TestFolder::new();
    let first = folder.write("a.mp3", b"a");
    let second = folder.write("b.mp3", b"b");
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&second, 100.0, 100.0).expect("open second");
    assert_eq!(session.cycle_repeat().expect("repeat one"), Repeat::One);
    session.step(1, 100.0, 100.0).expect("repeat current");
    assert_eq!(session.current_item().expect("current").path(), second);
    assert_eq!(session.backend().opens.len(), 2);
    assert_eq!(session.cycle_repeat().expect("repeat off"), Repeat::Off);
    assert!(session.step(1, 100.0, 100.0).is_err());
    assert_eq!(session.current_item().expect("current").path(), second);

    session.open(&first, 100.0, 100.0).expect("open first");
    session.cycle_repeat().expect("repeat one");
    session.cycle_repeat().expect("repeat off");
    assert!(session.step(-1, 100.0, 100.0).is_err());
}

#[test]
fn a_track_that_ends_plays_the_queue_then_the_next_track() {
    let folder = TestFolder::new();
    let first = folder.write("track1.mp3", b"a");
    folder.write("track2.mp3", b"b");
    let tenth = folder.write("track10.mp3", b"c");
    folder.write("cover.txt", b"no media");
    let mut session = MediaSession::new(FakeBackend::default());
    let end = |session: &mut MediaSession<FakeBackend>| {
        session.backend_mut().snapshot.status = PlaybackStatus::Ended;
        session.refresh_playback().expect("refresh");
        session.advance_after_end(100.0, 100.0).expect("advance")
    };
    session.open(&first, 100.0, 100.0).expect("open first");
    assert!(!session.advance_after_end(100.0, 100.0).expect("paused"));
    session.add_path(&tenth, true).expect("queue tenth");
    assert!(end(&mut session));
    assert_eq!(session.current_item().expect("current").path(), tenth);
    assert_eq!(
        session.playback().expect("playback").status,
        PlaybackStatus::Playing
    );
    // Track 10 is the last one: repeat all starts over, repeat one stays, off stops.
    assert!(end(&mut session));
    assert_eq!(session.current_item().expect("current").path(), first);
    assert!(end(&mut session));
    assert_eq!(session.current_item().expect("item").name(), "track2.mp3");
    session.cycle_repeat().expect("repeat one");
    assert!(end(&mut session));
    assert_eq!(session.current_item().expect("item").name(), "track2.mp3");
    session.cycle_repeat().expect("repeat off");
    assert!(end(&mut session));
    assert!(!end(&mut session));
    assert!(!end(&mut session));
    assert_eq!(session.current_item().expect("current").path(), tenth);
}

#[test]
fn next_keeps_playing_and_a_video_that_ends_stays() {
    let folder = TestFolder::new();
    let first = folder.write("a.mp4", b"a");
    folder.write("b.mp4", b"b");
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&first, 100.0, 100.0).expect("open");
    session.step(1, 100.0, 100.0).expect("next while paused");
    assert_eq!(session.backend().plays, 0);
    session.toggle_playback().expect("play");
    session.step(1, 100.0, 100.0).expect("next while playing");
    assert_eq!(session.backend().plays, 2);
    session.backend_mut().snapshot.status = PlaybackStatus::Ended;
    session.refresh_playback().expect("refresh");
    assert!(!session.advance_after_end(100.0, 100.0).expect("ended"));
    assert_eq!(session.current_item().expect("current").path(), first);
}
