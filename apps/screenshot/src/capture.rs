use crate::geometry::{Monitor, Rect};
use crate::image::Frame;
use std::collections::VecDeque;
use std::error::Error;
use std::fmt;

#[derive(Clone, Debug)]
pub struct DesktopFrame {
    pub bounds: Rect,
    pub image: Frame,
    pub monitors: Vec<Monitor>,
    pub active_window: Option<Rect>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureError {
    Failed(String),
    TopologyChanged,
    Unsupported,
}

impl fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(message) => write!(formatter, "screen capture failed: {message}"),
            Self::TopologyChanged => {
                formatter.write_str("monitors changed during selection; try again")
            }
            Self::Unsupported => formatter.write_str("screen capture is unsupported"),
        }
    }
}

impl Error for CaptureError {}

pub trait CaptureBackend {
    fn capture(&mut self) -> Result<DesktopFrame, CaptureError>;
    fn monitors(&mut self) -> Result<Vec<Monitor>, CaptureError>;
}

#[derive(Debug)]
pub struct FakeCapture {
    pub desktop: DesktopFrame,
    pub current_monitors: Vec<Monitor>,
    pub failures: VecDeque<CaptureError>,
    pub capture_count: usize,
}

impl FakeCapture {
    pub fn new(desktop: DesktopFrame) -> Self {
        let current_monitors = desktop.monitors.clone();
        Self {
            desktop,
            current_monitors,
            failures: VecDeque::new(),
            capture_count: 0,
        }
    }

    pub fn fail_next(&mut self, error: CaptureError) {
        self.failures.push_back(error);
    }
}

impl CaptureBackend for FakeCapture {
    fn capture(&mut self) -> Result<DesktopFrame, CaptureError> {
        if let Some(error) = self.failures.pop_front() {
            return Err(error);
        }
        self.capture_count += 1;
        Ok(self.desktop.clone())
    }

    fn monitors(&mut self) -> Result<Vec<Monitor>, CaptureError> {
        if let Some(error) = self.failures.pop_front() {
            return Err(error);
        }
        Ok(self.current_monitors.clone())
    }
}

#[derive(Debug, Default)]
pub struct UnsupportedCapture;

impl CaptureBackend for UnsupportedCapture {
    fn capture(&mut self) -> Result<DesktopFrame, CaptureError> {
        Err(CaptureError::Unsupported)
    }

    fn monitors(&mut self) -> Result<Vec<Monitor>, CaptureError> {
        Err(CaptureError::Unsupported)
    }
}
