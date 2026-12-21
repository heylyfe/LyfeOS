mod common;

use common::{FakeBackend, TestFolder};
use media::{MediaSession, Repeat};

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
