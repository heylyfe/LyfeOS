use crate::image::DecodedImage;
use crate::MediaKind;
use std::fmt::{Display, Formatter};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendError {
    message: String,
}

impl BackendError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl Display for BackendError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for BackendError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackStatus {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    Ended,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackSnapshot {
    pub status: PlaybackStatus,
    pub position: Duration,
    pub duration: Option<Duration>,
    pub volume: f64,
    pub rate: f64,
    pub muted: bool,
    pub message: Option<String>,
}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Idle,
            position: Duration::ZERO,
            duration: None,
            volume: 1.0,
            rate: 1.0,
            muted: false,
            message: None,
        }
    }
}

pub trait MediaBackend {
    fn open(&mut self, _path: &Path, kind: MediaKind) -> Result<(), BackendError> {
        if kind == MediaKind::Image {
            Ok(())
        } else {
            Err(BackendError::new(
                "audio and video playback are unsupported on this platform",
            ))
        }
    }

    fn open_with_settings(
        &mut self,
        path: &Path,
        kind: MediaKind,
        volume: f64,
        rate: f64,
    ) -> Result<(), BackendError> {
        self.open(path, kind)?;
        self.set_volume(volume)?;
        self.set_rate(rate)?;
        Ok(())
    }

    fn close(&mut self) {}

    fn play(&mut self) -> Result<(), BackendError> {
        Err(BackendError::new("playback is unavailable"))
    }

    fn pause(&mut self) -> Result<(), BackendError> {
        Err(BackendError::new("playback is unavailable"))
    }

    fn seek(&mut self, _seconds: f64) -> Result<(), BackendError> {
        Err(BackendError::new("playback is unavailable"))
    }

    /// Shows the next or previous video frame of a paused video.
    fn step_frame(&mut self, _forward: bool) -> Result<(), BackendError> {
        Err(BackendError::new("frame stepping is unavailable"))
    }

    fn set_volume(&mut self, _volume: f64) -> Result<(), BackendError> {
        Err(BackendError::new("playback is unavailable"))
    }

    fn set_muted(&mut self, _muted: bool) -> Result<(), BackendError> {
        Err(BackendError::new("playback is unavailable"))
    }

    fn set_rate(&mut self, _rate: f64) -> Result<(), BackendError> {
        Err(BackendError::new("playback speed is unavailable"))
    }

    fn snapshot(&self) -> PlaybackSnapshot {
        PlaybackSnapshot::default()
    }

    fn copy_image(&mut self, _image: &DecodedImage) -> Result<(), BackendError> {
        Err(BackendError::new(
            "image clipboard copy is unsupported on this platform",
        ))
    }
}

#[derive(Debug, Default)]
pub struct UnsupportedBackend;

impl MediaBackend for UnsupportedBackend {}
