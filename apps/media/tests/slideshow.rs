mod common;

use common::{FakeBackend, TestFolder};
use image::ImageFormat;
use media::{MediaSession, SLIDESHOW_INTERVAL};
use std::time::Duration;

#[test]
fn slideshow_advances_on_time_and_skips_non_images() {
    let folder = TestFolder::new();
    let first = folder.write_image("a.png", ImageFormat::Png, 2, 2);
    folder.write("b.mp3", b"audio");
    let third = folder.write_image("c.png", ImageFormat::Png, 3, 3);
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&first, 100.0, 100.0).expect("open image");
    session.set_slideshow(true).expect("start slideshow");

    assert!(!session.slideshow_tick(SLIDESHOW_INTERVAL - Duration::from_millis(1)));
    assert!(session.slideshow_tick(Duration::from_millis(1)));
    session.step_images(100.0, 100.0).expect("next image");
    assert_eq!(session.current_item().expect("current").path(), third);
    assert!(session.slideshow_enabled());
    assert!(session.slideshow_tick(SLIDESHOW_INTERVAL));
    session.step_images(100.0, 100.0).expect("wrap images");
    assert_eq!(session.current_item().expect("current").path(), first);
}

#[test]
fn slideshow_requires_an_image_and_can_be_stopped() {
    let folder = TestFolder::new();
    let audio = folder.write("audio.mp3", b"audio");
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&audio, 100.0, 100.0).expect("open audio");
    assert!(session.set_slideshow(true).is_err());
    assert!(!session.slideshow_tick(SLIDESHOW_INTERVAL));
    session.set_slideshow(false).expect("stop slideshow");
}
