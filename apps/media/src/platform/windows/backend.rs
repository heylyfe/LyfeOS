#![allow(unsafe_code)]

use super::clipboard;
use super::WM_MEDIA_EVENT;
use crate::{
    BackendError, DecodedImage, MediaBackend, MediaKind, PlaybackSnapshot, PlaybackStatus, Theme,
};
use std::path::Path;
use std::time::Duration;
use windows::core::{implement, Interface, BSTR, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub struct WindowsMediaBackend {
    hwnd: HWND,
    playback_hwnd: HWND,
    theme: Theme,
    engine: Option<IMFMediaEngineEx>,
    notify: Option<IMFMediaEngineNotify>,
    snapshot: PlaybackSnapshot,
    /// Tells this engine's events from late ones of the engine before it.
    generation: usize,
    com_initialized: bool,
    mf_started: bool,
}

impl WindowsMediaBackend {
    pub fn new(hwnd: HWND, playback_hwnd: HWND, theme: Theme) -> Result<Self, BackendError> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(|error| map_error("COM initialization", error))?;
        if let Err(error) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) } {
            unsafe { CoUninitialize() };
            return Err(map_error("Media Foundation startup", error));
        }
        Ok(Self {
            hwnd,
            playback_hwnd,
            theme,
            engine: None,
            notify: None,
            snapshot: PlaybackSnapshot::default(),
            generation: 0,
            com_initialized: true,
            mf_started: true,
        })
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    pub fn handle_event(&mut self, event: u32, generation: usize) {
        if generation != self.generation {
            return;
        }
        let status = if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 {
            let code = self.engine.as_ref().map(|engine| unsafe {
                engine
                    .GetError()
                    .map(|error| error.GetErrorCode())
                    .unwrap_or(0)
            });
            self.snapshot.message = Some(match code {
                Some(code) => format!(
                    "Media Foundation could not play this file (error {code}). The required Windows codec may not be installed."
                ),
                None => "Media Foundation reported a playback error.".to_string(),
            });
            PlaybackStatus::Error
        } else if event == MF_MEDIA_ENGINE_EVENT_PLAY.0 as u32
            || event == MF_MEDIA_ENGINE_EVENT_PLAYING.0 as u32
        {
            self.snapshot.message = None;
            PlaybackStatus::Playing
        } else if event == MF_MEDIA_ENGINE_EVENT_PAUSE.0 as u32 {
            PlaybackStatus::Paused
        } else if event == MF_MEDIA_ENGINE_EVENT_ENDED.0 as u32 {
            PlaybackStatus::Ended
        } else if event == MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA.0 as u32
            || event == MF_MEDIA_ENGINE_EVENT_CANPLAY.0 as u32
            || event == MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY.0 as u32
        {
            if self.snapshot.status == PlaybackStatus::Loading {
                self.snapshot.message = None;
                PlaybackStatus::Paused
            } else {
                self.snapshot.status
            }
        } else if event == MF_MEDIA_ENGINE_EVENT_ABORT.0 as u32 {
            PlaybackStatus::Idle
        } else {
            self.snapshot.status
        };
        self.snapshot.status = status;
    }

    fn create_engine(
        &self,
        path: &Path,
    ) -> Result<(IMFMediaEngineEx, IMFMediaEngineNotify, IMFByteStream, BSTR), BackendError> {
        use std::os::windows::ffi::OsStrExt;

        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let stream = unsafe {
            MFCreateFile(
                MF_ACCESSMODE_READ,
                MF_OPENMODE_FAIL_IF_NOT_EXIST,
                MF_FILEFLAGS_NONE,
                PCWSTR(wide.as_ptr()),
            )
        }
        .map_err(|error| map_error("opening the local media byte stream", error))?;
        let factory: IMFMediaEngineClassFactory = unsafe {
            CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)
        }
        .map_err(|error| map_error("creating the Media Engine class factory", error))?;
        let mut attributes = None;
        unsafe { MFCreateAttributes(&mut attributes, 2) }
            .map_err(|error| map_error("creating Media Engine attributes", error))?;
        let attributes = attributes
            .ok_or_else(|| BackendError::new("Media Foundation returned no attribute store"))?;
        let notify: IMFMediaEngineNotify = EngineNotify {
            hwnd: self.hwnd.0 as usize,
            generation: self.generation.wrapping_add(1),
        }
        .into();
        unsafe { attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify) }
            .map_err(|error| map_error("setting the Media Engine callback", error))?;
        unsafe {
            attributes.SetUINT64(
                &MF_MEDIA_ENGINE_PLAYBACK_HWND,
                self.playback_hwnd.0 as usize as u64,
            )
        }
        .map_err(|error| map_error("setting the video playback window", error))?;
        let base_engine = unsafe { factory.CreateInstance(0, &attributes) }
            .map_err(|error| map_error("creating the Media Engine", error))?;
        let engine = match base_engine.cast::<IMFMediaEngineEx>() {
            Ok(engine) => engine,
            Err(error) => {
                let _ = unsafe { base_engine.Shutdown() };
                return Err(map_error("accessing Media Engine extensions", error));
            }
        };
        if let Err(error) = unsafe { engine.SetAutoPlay(false) } {
            let _ = unsafe { engine.Shutdown() };
            return Err(map_error("disabling automatic playback", error));
        }
        Ok((
            engine,
            notify,
            stream,
            BSTR::from_wide(&wide[..wide.len() - 1]),
        ))
    }

    fn shutdown(&mut self) {
        if let Some(engine) = self.engine.take() {
            let _ = unsafe { engine.Shutdown() };
        }
        self.notify.take();
        self.snapshot = PlaybackSnapshot::default();
    }

    fn engine(&self) -> Result<&IMFMediaEngineEx, BackendError> {
        self.engine
            .as_ref()
            .ok_or_else(|| BackendError::new("no media is open"))
    }
}

impl MediaBackend for WindowsMediaBackend {
    fn open(&mut self, path: &Path, kind: MediaKind) -> Result<(), BackendError> {
        self.open_with_settings(path, kind, 1.0, 1.0)
    }

    fn open_with_settings(
        &mut self,
        path: &Path,
        kind: MediaKind,
        volume: f64,
        rate: f64,
    ) -> Result<(), BackendError> {
        if kind == MediaKind::Image {
            return Ok(());
        }
        if !volume.is_finite()
            || !(0.0..=1.0).contains(&volume)
            || !rate.is_finite()
            || !(0.5..=2.0).contains(&rate)
        {
            return Err(BackendError::new(
                "saved volume or playback speed is outside its supported range",
            ));
        }
        let (engine, notify, stream, url) = self.create_engine(path)?;
        // Before the new source starts to load: two engines cannot draw in the same window,
        // and a video opened while another still holds it fails with error 4.
        self.shutdown();
        let configuration = (|| -> Result<(), BackendError> {
            // The URL may not be null, as `BSTR::new()` is (E_POINTER). This call starts
            // the load: `Load()` afterwards would drop the stream and reopen the URL.
            unsafe { engine.SetSourceFromByteStream(&stream, &url) }
                .map_err(|error| map_error("assigning the local media source", error))?;
            unsafe { engine.SetVolume(volume) }
                .map_err(|error| map_error("applying the saved volume", error))?;
            unsafe { engine.SetPlaybackRate(rate) }
                .map_err(|error| map_error("applying the saved playback speed", error))?;
            Ok(())
        })();
        if let Err(error) = configuration {
            let _ = unsafe { engine.Shutdown() };
            return Err(error);
        }
        self.generation = self.generation.wrapping_add(1);
        self.engine = Some(engine);
        self.notify = Some(notify);
        self.snapshot = PlaybackSnapshot {
            status: PlaybackStatus::Loading,
            volume,
            rate,
            message: Some("Loading local media; playback starts only on request.".to_string()),
            ..PlaybackSnapshot::default()
        };
        Ok(())
    }

    fn close(&mut self) {
        self.shutdown();
    }

    fn play(&mut self) -> Result<(), BackendError> {
        let engine = self.engine()?;
        if self.snapshot.status == PlaybackStatus::Ended {
            unsafe { engine.SetCurrentTime(0.0) }
                .map_err(|error| map_error("rewinding ended media", error))?;
        }
        unsafe { engine.Play() }.map_err(|error| map_error("starting playback", error))?;
        self.snapshot.status = PlaybackStatus::Playing;
        self.snapshot.message = None;
        Ok(())
    }

    fn pause(&mut self) -> Result<(), BackendError> {
        unsafe { self.engine()?.Pause() }.map_err(|error| map_error("pausing playback", error))?;
        self.snapshot.status = PlaybackStatus::Paused;
        Ok(())
    }

    fn seek(&mut self, seconds: f64) -> Result<(), BackendError> {
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(BackendError::new(
                "seek position must be finite and non-negative",
            ));
        }
        let seconds = self
            .snapshot
            .duration
            .map(|duration| seconds.min(duration.as_secs_f64()))
            .unwrap_or(seconds);
        unsafe { self.engine()?.SetCurrentTime(seconds) }
            .map_err(|error| map_error("seeking media", error))?;
        self.snapshot.position = duration_from_seconds(seconds);
        Ok(())
    }

    fn step_frame(&mut self, forward: bool) -> Result<(), BackendError> {
        if unsafe { self.engine()?.FrameStep(forward) }.is_ok() {
            return Ok(());
        }
        // Many decoders cannot step, above all backwards: move by one frame of 30 fps video.
        let step = if forward { 1.0 } else { -1.0 } / 30.0;
        self.seek((self.snapshot().position.as_secs_f64() + step).max(0.0))
    }

    fn set_volume(&mut self, volume: f64) -> Result<(), BackendError> {
        if !volume.is_finite() {
            return Err(BackendError::new("volume must be finite"));
        }
        let volume = volume.clamp(0.0, 1.0);
        unsafe { self.engine()?.SetVolume(volume) }
            .map_err(|error| map_error("changing volume", error))?;
        self.snapshot.volume = volume;
        Ok(())
    }

    fn set_muted(&mut self, muted: bool) -> Result<(), BackendError> {
        unsafe { self.engine()?.SetMuted(muted) }
            .map_err(|error| map_error("changing mute", error))?;
        self.snapshot.muted = muted;
        Ok(())
    }

    fn set_rate(&mut self, rate: f64) -> Result<(), BackendError> {
        if !rate.is_finite() || !(0.5..=2.0).contains(&rate) {
            return Err(BackendError::new("playback speed must be within 0.5x–2x"));
        }
        unsafe { self.engine()?.SetPlaybackRate(rate) }
            .map_err(|error| map_error("changing playback speed", error))?;
        self.snapshot.rate = rate;
        Ok(())
    }

    fn snapshot(&self) -> PlaybackSnapshot {
        let mut snapshot = self.snapshot.clone();
        let Some(engine) = &self.engine else {
            return snapshot;
        };
        unsafe {
            let position = engine.GetCurrentTime();
            if position.is_finite() && position >= 0.0 {
                snapshot.position = duration_from_seconds(position);
            }
            let duration = engine.GetDuration();
            snapshot.duration =
                (duration.is_finite() && duration > 0.0).then(|| duration_from_seconds(duration));
            let volume = engine.GetVolume();
            if volume.is_finite() {
                snapshot.volume = volume.clamp(0.0, 1.0);
            }
            snapshot.muted = engine.GetMuted().as_bool();
            let rate = engine.GetPlaybackRate();
            if rate.is_finite() && rate > 0.0 {
                snapshot.rate = rate;
            }
            if engine.IsEnded().as_bool() {
                snapshot.status = PlaybackStatus::Ended;
            }
        }
        snapshot
    }

    fn copy_image(&mut self, image: &DecodedImage) -> Result<(), BackendError> {
        clipboard::copy_image(self.hwnd, image, self.theme)
    }
}

impl Drop for WindowsMediaBackend {
    fn drop(&mut self) {
        self.shutdown();
        if self.mf_started {
            let _ = unsafe { MFShutdown() };
            self.mf_started = false;
        }
        if self.com_initialized {
            unsafe { CoUninitialize() };
            self.com_initialized = false;
        }
    }
}

#[implement(IMFMediaEngineNotify)]
struct EngineNotify {
    hwnd: usize,
    generation: usize,
}

impl IMFMediaEngineNotify_Impl for EngineNotify_Impl {
    fn EventNotify(&self, event: u32, _param1: usize, _param2: u32) -> windows::core::Result<()> {
        unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_MEDIA_EVENT,
                WPARAM(event as usize),
                LPARAM(self.generation as isize),
            )
        }
    }
}

fn duration_from_seconds(seconds: f64) -> Duration {
    if seconds.is_finite() && seconds > 0.0 {
        Duration::from_secs_f64(seconds)
    } else {
        Duration::ZERO
    }
}

fn map_error(operation: &str, error: windows::core::Error) -> BackendError {
    BackendError::new(format!("{operation}: {error}"))
}
