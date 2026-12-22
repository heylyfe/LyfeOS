mod common;

use common::{FakeBackend, TestFolder};
use image::codecs::gif::GifEncoder;
use image::{Delay, Frame, Rgba, RgbaImage};
use media::{MediaSession, PlaybackStatus, PureRustImageOps};
use std::time::Duration;

const SHADES: [u8; 4] = [0, 80, 160, 240];

fn gif(folder: &TestFolder, shades: &[u8]) -> std::path::PathBuf {
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        for (index, shade) in shades.iter().enumerate() {
            let pixels = RgbaImage::from_pixel(4, 3, Rgba([*shade, *shade, *shade, 255]));
            // The first frame asks for no delay at all.
            let delay = Delay::from_numer_denom_ms(if index == 0 { 0 } else { 50 }, 1);
            encoder
                .encode_frame(Frame::from_parts(pixels, 0, 0, delay))
                .expect("encode frame");
        }
    }
    folder.write("moving.gif", &bytes)
}

/// Which of `SHADES` is on screen.
fn shown(session: &MediaSession<FakeBackend>) -> usize {
    let red = session.image().expect("image").pixels().get_pixel(0, 0)[0];
    SHADES
        .iter()
        .position(|shade| shade.abs_diff(red) < 20)
        .expect("known shade")
}

fn open(folder: &TestFolder) -> MediaSession<FakeBackend> {
    let mut session = MediaSession::new(FakeBackend::default());
    session
        .open(&gif(folder, &SHADES), 100.0, 100.0)
        .expect("open GIF");
    session
}

#[test]
fn a_gif_plays_round_and_round_with_its_own_delays() {
    let folder = TestFolder::new();
    let mut session = open(&folder);
    assert_eq!(session.frame_due(), Some(Duration::from_millis(100)));
    let mut seen = vec![shown(&session)];
    for _ in 0..5 {
        assert!(session.frame_tick().expect("tick"));
        seen.push(shown(&session));
    }
    assert_eq!(seen, [0, 1, 2, 3, 0, 1]);
    assert_eq!(session.frame_due(), Some(Duration::from_millis(50)));
    session.toggle_playback().expect("pause");
    assert_eq!(session.frame_due(), None);
    assert!(!session.frame_tick().expect("paused tick"));
}

#[test]
fn stepping_pauses_a_gif_and_wraps_both_ways() {
    let folder = TestFolder::new();
    let mut session = open(&folder);
    session.step_frame(false).expect("back from the first");
    assert_eq!(shown(&session), 3);
    assert_eq!(session.frame_due(), None);
    session.step_frame(false).expect("back");
    assert_eq!(shown(&session), 2);
    session.step_frame(true).expect("forward");
    session.step_frame(true).expect("wrap");
    assert_eq!(shown(&session), 0);
}

#[test]
fn a_gif_section_repeats_until_cleared() {
    let folder = TestFolder::new();
    let mut session = open(&folder);
    session.frame_tick().expect("to frame 2");
    session.toggle_section().expect("start");
    assert!(session.toggle_section().is_err(), "end equals start");
    session.frame_tick().expect("to frame 3");
    session.toggle_section().expect("end");
    assert_eq!(
        session.section_text().as_deref(),
        Some("Looping frame 2 to frame 3")
    );
    let mut seen = Vec::new();
    for _ in 0..3 {
        session.frame_tick().expect("tick");
        seen.push(shown(&session));
    }
    assert_eq!(seen, [1, 2, 1]);
    session.toggle_section().expect("off");
    assert_eq!(session.section_text(), None);
}

#[test]
fn edits_keep_the_frame_on_screen_and_stop_the_animation() {
    let folder = TestFolder::new();
    let mut session = open(&folder);
    session.step_frame(true).expect("frame 2");
    session
        .resize_current(8, 6, &PureRustImageOps)
        .expect("resize");
    assert_eq!(shown(&session), 1);
    assert!(session.toggle_playback().is_err());
}

#[test]
fn stills_and_reduced_motion_do_not_move() {
    let folder = TestFolder::new();
    let still = gif(&folder, &SHADES[..1]);
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&still, 100.0, 100.0).expect("open still");
    assert_eq!(session.frame_due(), None);
    assert!(session.step_frame(true).is_err());
    assert!(session.toggle_section().is_err());

    session.set_autoplay_animations(false);
    session
        .open(&gif(&folder, &SHADES), 100.0, 100.0)
        .expect("open");
    assert_eq!(session.frame_due(), None);
    session.toggle_playback().expect("play on request");
    assert!(session.frame_due().is_some());
}

#[test]
fn a_cut_off_gif_plays_the_frames_it_has() {
    let folder = TestFolder::new();
    let path = gif(&folder, &SHADES);
    let bytes = std::fs::read(&path).expect("read");
    let cut = folder.write("cut.gif", &bytes[..bytes.len() - 12]);
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&cut, 100.0, 100.0).expect("open cut GIF");
    for _ in 0..6 {
        session.frame_tick().expect("tick");
    }
}

#[test]
fn a_video_section_jumps_back_and_frames_step_while_paused() {
    let folder = TestFolder::new();
    let video = folder.write("clip.mp4", b"fake");
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&video, 100.0, 100.0).expect("open");
    session.toggle_playback().expect("play");
    session.seek_by(10.0).expect("seek");
    session.toggle_section().expect("start");
    assert_eq!(session.frame_due(), None);
    session.seek_by(5.0).expect("seek");
    session.toggle_section().expect("end");
    assert!(session.frame_due().is_some());
    assert!(!session.frame_tick().expect("tick"));
    assert_eq!(session.backend().seeks.last(), Some(&10.0));

    session.step_frame(true).expect("step");
    assert_eq!(session.backend().steps, vec![true]);
    assert_eq!(
        session.playback().expect("playback").status,
        PlaybackStatus::Paused
    );
}

#[test]
fn a_section_that_reaches_the_end_of_the_file_still_repeats() {
    let folder = TestFolder::new();
    let mut session = MediaSession::new(FakeBackend::default());
    session
        .open(&folder.write("song.mp3", b"x"), 100.0, 100.0)
        .expect("open");
    session.backend_mut().snapshot.position = Duration::from_secs(60);
    session.toggle_section().expect("start");
    session.backend_mut().snapshot.position = Duration::from_secs(120);
    session.toggle_section().expect("end");
    session.backend_mut().snapshot.status = PlaybackStatus::Ended;
    session
        .refresh_playback()
        .expect("the slower timer came first");
    assert!(session.frame_due().is_some());
    session.frame_tick().expect("tick");
    let playing = &session.backend().snapshot;
    assert_eq!(playing.status, PlaybackStatus::Playing);
    assert_eq!(playing.position, Duration::from_secs(60));
}
