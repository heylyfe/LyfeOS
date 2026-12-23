mod common;

use common::{FakeBackend, TestFolder};
use media::{
    parse_lyrics, parse_subtitles, FileSubtitles, MediaError, MediaSession, Result,
    SubtitleBackend, SubtitleTrack, MAX_SUBTITLE_DELAY_MS, MAX_SUBTITLE_SIZE, MIN_SUBTITLE_SIZE,
};
use std::path::Path;
use std::time::Duration;

#[test]
fn srt_and_vtt_parse_permissively_with_bounded_text() {
    let srt = parse_subtitles(
        b"\xef\xbb\xbf1\r\n00:00:01,000 --> 00:00:02,500\r\nHello\r\nworld\r\n\r\n2\r\nnot a time\r\n\r\n3\r\n00:00:03,000 --> 00:00:04,000\r\nLater\r\n",
    )
    .unwrap();
    assert_eq!(srt.cues().len(), 2);
    assert_eq!(srt.cues()[0].text, "Hello\nworld");
    assert_eq!(srt.cues()[0].end, Duration::from_millis(2500));

    let vtt = parse_subtitles(
        b"WEBVTT\n\nNOTE generated test\n\nSTYLE\n::cue { color: red }\n\nintro\n00:01.000 --> 00:02.000 align:start position:10%\nVTT text\n",
    )
    .unwrap();
    assert_eq!(vtt.cues().len(), 1);
    assert_eq!(vtt.cues()[0].start, Duration::from_secs(1));
    assert_eq!(vtt.cues()[0].text, "VTT text");
    assert!(parse_subtitles(b"not subtitles").is_err());
}

#[test]
fn positive_delay_delays_text_and_negative_delay_advances_it() {
    let track = parse_subtitles(b"1\n00:00:01,000 --> 00:00:02,000\nHello\n").unwrap();
    assert_eq!(track.text_at(Duration::from_millis(1000), 0), Some("Hello"));
    assert_eq!(track.text_at(Duration::from_millis(1000), 500), None);
    assert_eq!(
        track.text_at(Duration::from_millis(1500), 500),
        Some("Hello")
    );
    assert_eq!(
        track.text_at(Duration::from_millis(500), -500),
        Some("Hello")
    );
}

#[test]
fn file_backend_loads_same_name_srt_before_vtt() {
    let folder = TestFolder::new();
    let video = folder.write("movie.mp4", b"fake video");
    folder.write("movie.vtt", b"WEBVTT\n\n00:01.000 --> 00:02.000\nVTT\n");
    folder.write("movie.srt", b"1\n00:00:01,000 --> 00:00:02,000\nSRT\n");
    let backend = FileSubtitles;
    let track = backend.load_next_to(&video).unwrap().unwrap();
    assert_eq!(track.cues()[0].text, "SRT");
    let manual = folder.write("other.vtt", b"WEBVTT\n\n00:03.000 --> 00:04.000\nOther\n");
    assert_eq!(backend.load_file(&manual).unwrap().cues()[0].text, "Other");
}

struct FakeSubtitles {
    track: Option<SubtitleTrack>,
    fail: bool,
}

impl FakeSubtitles {
    fn new(track: SubtitleTrack) -> Self {
        Self {
            track: Some(track),
            fail: false,
        }
    }
}

impl SubtitleBackend for FakeSubtitles {
    fn load_next_to(&self, video: &Path) -> Result<Option<SubtitleTrack>> {
        let _ = video;
        if self.fail {
            return Err(MediaError::new("injected subtitle failure"));
        }
        Ok(self.track.clone())
    }

    fn load_file(&self, _path: &Path) -> Result<SubtitleTrack> {
        if self.fail {
            return Err(MediaError::new("injected subtitle failure"));
        }
        self.track
            .clone()
            .ok_or_else(|| MediaError::new("no fake track"))
    }
}

#[test]
fn session_uses_fake_subtitles_and_preserves_track_on_manual_failure() {
    let folder = TestFolder::new();
    let video = folder.write("movie.mp4", b"fake video");
    let track = parse_subtitles(b"1\n00:00:01,000 --> 00:00:03,000\nHello\n").unwrap();
    let backend = FakeSubtitles::new(track);
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&video, 100.0, 100.0).unwrap();
    session.autoload_subtitles(&backend);
    assert_eq!(session.subtitles().unwrap().cues().len(), 1);
    assert_eq!(session.subtitle_text(), None);
    session.set_subtitles_enabled(true).unwrap();
    session.seek_by(1.0).unwrap();
    assert_eq!(session.subtitle_text(), Some("Hello"));
    session.change_subtitle_delay(500).unwrap();
    assert_eq!(session.subtitle_text(), None);
    session.seek_by(0.5).unwrap();
    assert_eq!(session.subtitle_text(), Some("Hello"));
    session
        .change_subtitle_size(MAX_SUBTITLE_SIZE as i32)
        .unwrap();
    assert_eq!(session.subtitle_settings().size_px, MAX_SUBTITLE_SIZE);
    session
        .change_subtitle_size(-(MAX_SUBTITLE_SIZE as i32))
        .unwrap();
    assert_eq!(session.subtitle_settings().size_px, MIN_SUBTITLE_SIZE);
    session
        .change_subtitle_delay(MAX_SUBTITLE_DELAY_MS * 2)
        .unwrap();
    assert_eq!(session.subtitle_settings().delay_ms, MAX_SUBTITLE_DELAY_MS);

    let failing = FakeSubtitles {
        fail: true,
        ..FakeSubtitles::new(parse_subtitles(b"1\n00:00:01,000 --> 00:00:02,000\nNew\n").unwrap())
    };
    assert!(session
        .load_subtitle_file(Path::new("broken.srt"), &failing)
        .is_err());
    assert_eq!(session.subtitles().unwrap().cues()[0].text, "Hello");
}

#[test]
fn lyrics_repeat_shift_and_end() {
    let track = parse_lyrics(
        "\u{feff}[ar:Someone]\r\n[length:03:20]\r\n[offset:500]\r\n[00:12.00][00:02.50]Chorus\r\n[00:05]<00:05.00>First <00:06.10>line\r\n[00:08.00]\r\n[00:20.00]a < b\r\n"
            .as_bytes(),
    )
    .unwrap();
    let at = |ms| track.text_at(Duration::from_millis(ms), 0);
    assert_eq!(at(1_999), None);
    assert_eq!(at(2_000), Some("Chorus"));
    assert_eq!(at(4_500), Some("First line"));
    assert_eq!(at(7_500), None);
    assert_eq!(at(11_500), Some("Chorus"));
    assert_eq!(at(19_500), Some("a < b"));
    assert_eq!(at(29_500), None);
    let old = parse_lyrics(b"[00:01.00]l\x92\xe9t\xe9").unwrap();
    assert_eq!(old.cues()[0].text, "l’été");
    let utf16 = parse_lyrics(b"\xff\xfe[\x000\x001\x00:\x000\x001\x00]\x00a\x00").unwrap();
    assert_eq!(utf16.cues()[0].text, "a");
    assert!(parse_lyrics(b"[ar:Someone]\nno times").is_err());
}

#[test]
fn a_song_shows_its_lyrics_with_its_own_switch() {
    let folder = TestFolder::new();
    let song = folder.write("song.mp3", b"fake song");
    folder.write("song.lrc", b"[00:01.00]Hello\n[00:03.00]\n");
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&song, 100.0, 100.0).unwrap();
    session.autoload_subtitles(&FileSubtitles);
    session.seek_by(1.0).unwrap();
    assert_eq!(session.subtitle_text(), Some("Hello"));
    session.set_subtitles_enabled(false).unwrap();
    assert_eq!(session.subtitle_text(), None);
    // The line that was just said can still be saved as a flashcard.
    session.seek_by(5.0).unwrap();
    assert_eq!(session.last_subtitle_text(), Some("Hello"));
    assert!(!session.subtitle_settings().lyrics);
    assert!(!session.subtitle_settings().enabled);
}

#[test]
fn older_encodings_open_and_markup_is_not_shown() {
    let french = parse_subtitles(
        b"1\n00:00:01,000 --> 00:00:02,000\n{\\an8}<i>O\xf9 \xeates-vous\x85</i>\n \n2\n00:00:03,000 --> 00:00:04,000\n<font color=\"red\">1 < 2 &amp; 3</font> {ok}\n",
    )
    .unwrap();
    assert_eq!(french.cues().len(), 2);
    assert_eq!(french.cues()[0].text, "Où êtes-vous…");
    assert_eq!(french.cues()[1].text, "1 < 2 & 3 {ok}");

    let mut utf16 = vec![0xff, 0xfe];
    for unit in "1\r\n00:00:01,000 --> 00:00:02,000\r\nDéjà\r\n".encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    assert_eq!(parse_subtitles(&utf16).unwrap().cues()[0].text, "Déjà");
}
