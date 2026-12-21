use crate::image::{ClipboardPayload, ImageError};
use std::collections::VecDeque;
use std::error::Error;
use std::fmt;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardError {
    Locked,
    Unsupported,
    InvalidPayload(String),
    Os(String),
    Image(ImageError),
}

impl fmt::Display for ClipboardError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locked => formatter.write_str(
                "the clipboard is locked by another app; close its clipboard dialog and try again",
            ),
            Self::Unsupported => formatter.write_str("clipboard access is unsupported"),
            Self::InvalidPayload(message) => {
                write!(formatter, "invalid clipboard payload: {message}")
            }
            Self::Os(message) => write!(formatter, "clipboard operation failed: {message}"),
            Self::Image(error) => write!(formatter, "clipboard image conversion failed: {error}"),
        }
    }
}

impl Error for ClipboardError {}

impl From<ImageError> for ClipboardError {
    fn from(error: ImageError) -> Self {
        Self::Image(error)
    }
}

pub trait ClipboardBackend {
    fn write(&mut self, payload: &ClipboardPayload, defer_png: bool) -> Result<(), ClipboardError>;

    fn write_text(&mut self, _text: &str) -> Result<(), ClipboardError> {
        Err(ClipboardError::Unsupported)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetryPolicy {
    pub attempts: usize,
    pub initial_delay: Duration,
    pub maximum_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            attempts: 4,
            initial_delay: Duration::from_millis(5),
            maximum_delay: Duration::from_millis(40),
        }
    }
}

impl RetryPolicy {
    pub fn validate(self) -> Result<Self, ClipboardError> {
        if !(1..=8).contains(&self.attempts) || self.initial_delay > self.maximum_delay {
            return Err(ClipboardError::InvalidPayload(
                "retry attempts must be 1-8 and delays must be ordered".to_owned(),
            ));
        }
        Ok(self)
    }
}

pub fn write_with_retry(
    backend: &mut dyn ClipboardBackend,
    payload: &ClipboardPayload,
    defer_png: bool,
    policy: RetryPolicy,
    sleep: &mut dyn FnMut(Duration),
) -> Result<usize, ClipboardError> {
    retry_write(policy, sleep, || backend.write(payload, defer_png))
}

pub fn write_text_with_retry(
    backend: &mut dyn ClipboardBackend,
    text: &str,
    policy: RetryPolicy,
    sleep: &mut dyn FnMut(Duration),
) -> Result<usize, ClipboardError> {
    retry_write(policy, sleep, || backend.write_text(text))
}

fn retry_write(
    policy: RetryPolicy,
    sleep: &mut dyn FnMut(Duration),
    mut write: impl FnMut() -> Result<(), ClipboardError>,
) -> Result<usize, ClipboardError> {
    let policy = policy.validate()?;
    let mut delay = policy.initial_delay;
    for attempt in 1..=policy.attempts {
        match write() {
            Ok(()) => return Ok(attempt),
            Err(ClipboardError::Locked) if attempt < policy.attempts => {
                sleep(delay);
                delay = delay.saturating_mul(2).min(policy.maximum_delay);
            }
            Err(error) => return Err(error),
        }
    }
    Err(ClipboardError::Locked)
}

#[derive(Clone, Debug)]
pub struct FakeWrite {
    pub dib_bytes: usize,
    pub dibv5_bytes: usize,
    pub deferred_png: bool,
    pub png_bytes: Option<usize>,
}

#[derive(Debug, Default)]
pub struct FakeClipboard {
    pub writes: Vec<FakeWrite>,
    pub failures: VecDeque<ClipboardError>,
    pub payload: Option<ClipboardPayload>,
    pub texts: Vec<String>,
}

impl FakeClipboard {
    pub fn fail_next(&mut self, error: ClipboardError) {
        self.failures.push_back(error);
    }

    pub fn render_delayed_png(&mut self) -> Result<usize, ClipboardError> {
        if let Some(error) = self.failures.pop_front() {
            return Err(error);
        }
        let payload = self.payload.as_ref().ok_or(ClipboardError::InvalidPayload(
            "no image was copied".to_owned(),
        ))?;
        let png = payload.render_png()?;
        let write = self
            .writes
            .last_mut()
            .ok_or(ClipboardError::InvalidPayload(
                "no image was copied".to_owned(),
            ))?;
        if !write.deferred_png || write.png_bytes.is_some() {
            return Err(ClipboardError::InvalidPayload(
                "PNG was not waiting for delayed rendering".to_owned(),
            ));
        }
        write.png_bytes = Some(png.len());
        Ok(png.len())
    }
}

impl ClipboardBackend for FakeClipboard {
    fn write(&mut self, payload: &ClipboardPayload, defer_png: bool) -> Result<(), ClipboardError> {
        if let Some(error) = self.failures.pop_front() {
            return Err(error);
        }
        let png_bytes = if defer_png {
            None
        } else {
            Some(payload.render_png()?.len())
        };
        self.writes.push(FakeWrite {
            dib_bytes: payload.dib().len(),
            dibv5_bytes: payload.dibv5().len(),
            deferred_png: defer_png,
            png_bytes,
        });
        self.payload = Some(payload.clone());
        Ok(())
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        if let Some(error) = self.failures.pop_front() {
            return Err(error);
        }
        self.texts.push(text.to_owned());
        self.payload = None;
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct UnsupportedClipboard;

impl ClipboardBackend for UnsupportedClipboard {
    fn write(
        &mut self,
        _payload: &ClipboardPayload,
        _defer_png: bool,
    ) -> Result<(), ClipboardError> {
        Err(ClipboardError::Unsupported)
    }
}
