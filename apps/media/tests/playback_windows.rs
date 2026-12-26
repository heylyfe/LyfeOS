//! Opens a real song and a real video with Media Foundation, in a window that is never shown.
#![cfg(windows)]
#![allow(unsafe_code)]

mod common;

use common::TestFolder;
use media::platform::WindowsMediaBackend;
use media::{MediaBackend, MediaKind, PlaybackSnapshot, PlaybackStatus, Theme};
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, MSG, PM_REMOVE,
    WINDOW_EX_STYLE, WM_APP, WS_POPUP,
};

const WM_MEDIA_EVENT: u32 = WM_APP + 1;
const WIDTH: u32 = 128;
const HEIGHT: u32 = 128;

#[test]
fn a_song_and_a_video_open_and_play() {
    let folder = TestFolder::new();
    // Characters a URL reader could trip over.
    let song = folder.path().join("song #1 100% 音.wav");
    let video = folder.path().join("video #1 100% 音.mp4");
    std::fs::write(&song, silent_wav()).expect("write the test song");

    // SAFETY: a hidden top-level window of a system class, destroyed at the end of the test.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            WIDTH as i32,
            HEIGHT as i32,
            None,
            None,
            None,
            None,
        )
    }
    .expect("create a hidden window");
    let mut backend =
        WindowsMediaBackend::new(window, window, Theme::light()).expect("start Media Foundation");
    write_mp4(&video).expect("write the test video");

    // Long paths reach the backend with the `\\?\` prefix.
    let deep = std::fs::canonicalize(folder.path())
        .expect("find the test folder")
        .join("d".repeat(150))
        .join("e".repeat(150));
    std::fs::create_dir_all(&deep).expect("make a long path");
    let long_song = deep.join("deep song.wav");
    std::fs::copy(&song, &long_song).expect("copy the test song");
    let long_video = std::fs::canonicalize(&video).expect("find the test video");

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveOutGetNumDevs() -> u32;
    }
    // SAFETY: takes nothing and only counts devices.
    let has_sound = unsafe { waveOutGetNumDevs() } > 0;

    for (path, kind) in [
        (&song, MediaKind::Audio),
        (&video, MediaKind::Video),
        (&long_song, MediaKind::Audio),
        // Twice, as one video straight after another.
        (&long_video, MediaKind::Video),
        (&long_video, MediaKind::Video),
    ] {
        // Media Foundation refuses a song (error 4) on a PC without a sound output,
        // such as GitHub's. The videos still cover the byte stream and its URL there.
        if kind == MediaKind::Audio && !has_sound {
            eprintln!("no sound output: did not open {}", path.display());
            continue;
        }
        // No sound on the owner's speakers.
        backend
            .open_with_settings(path, kind, 0.0, 1.0)
            .unwrap_or_else(|error| panic!("{kind:?}: {error}"));
        let loaded = wait(&mut backend, |s| {
            s.status != PlaybackStatus::Loading && s.duration.is_some()
        });
        assert_eq!(loaded.status, PlaybackStatus::Paused, "{kind:?}");
        backend.play().expect("play");
        wait(&mut backend, |s| s.position > Duration::from_millis(200));
    }

    drop(backend);
    // SAFETY: the window created above.
    unsafe { DestroyWindow(window) }.expect("destroy the hidden window");
}

/// Hands the engine's events to the backend, as the app's window does, until `done`.
fn wait(
    backend: &mut WindowsMediaBackend,
    done: impl Fn(&PlaybackSnapshot) -> bool,
) -> PlaybackSnapshot {
    let start = Instant::now();
    loop {
        let mut message = MSG::default();
        // SAFETY: this thread's own message queue.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_MEDIA_EVENT {
                backend.handle_event(message.wParam.0 as u32, message.lParam.0 as usize);
            } else {
                // SAFETY: a message just taken from the queue.
                unsafe { DispatchMessageW(&message) };
            }
        }
        let snapshot = backend.snapshot();
        assert_ne!(
            snapshot.status,
            PlaybackStatus::Error,
            "{:?}",
            snapshot.message
        );
        if done(&snapshot) {
            return snapshot;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "timed out: {snapshot:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// One second of silence: 8 kHz, mono, 16-bit PCM.
fn silent_wav() -> Vec<u8> {
    const DATA: u32 = 16_000;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + DATA).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8_000u32.to_le_bytes());
    wav.extend_from_slice(&16_000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&DATA.to_le_bytes());
    wav.resize(wav.len() + DATA as usize, 0);
    wav
}

/// One second of grey H.264, encoded here so that no media file is committed.
fn write_mp4(path: &Path) -> windows::core::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: Media Foundation is started, and every pointer outlives its call.
    unsafe {
        let writer = MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, None)?;
        let video_type = |format| -> windows::core::Result<IMFMediaType> {
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &format)?;
            kind.SetUINT64(
                &MF_MT_FRAME_SIZE,
                u64::from(WIDTH) << 32 | u64::from(HEIGHT),
            )?;
            kind.SetUINT64(&MF_MT_FRAME_RATE, 30 << 32 | 1)?;
            kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            Ok(kind)
        };
        let output = video_type(MFVideoFormat_H264)?;
        output.SetUINT32(&MF_MT_AVG_BITRATE, 200_000)?;
        let stream = writer.AddStream(&output)?;
        writer.SetInputMediaType(stream, &video_type(MFVideoFormat_NV12)?, None)?;
        writer.BeginWriting()?;
        let length = WIDTH * HEIGHT * 3 / 2;
        for frame in 0..30i64 {
            let buffer = MFCreateMemoryBuffer(length)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            std::ptr::write_bytes(data, 128, length as usize);
            buffer.Unlock()?;
            buffer.SetCurrentLength(length)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(frame * 333_333)?;
            sample.SetSampleDuration(333_333)?;
            writer.WriteSample(stream, &sample)?;
        }
        writer.Finalize()
    }
}
