use crate::annotation::AnnotationDocument;
use crate::capture::{CaptureBackend, CaptureError, DesktopFrame};
use crate::clipboard::{write_with_retry, ClipboardBackend, ClipboardError, RetryPolicy};
use crate::geometry::{same_topology, Point, Rect};
use crate::image::{ClipboardPayload, Frame, ImageError};
use crate::save::{default_save_folder, save_png};
use crate::selection::{SelectionError, SelectionMachine, SelectionMode};
use screenshot_config::ScreenshotConfig;
use std::error::Error;
use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct CopiedImage {
    pub payload: ClipboardPayload,
    pub clipboard_attempts: usize,
    pub saved_path: Option<std::path::PathBuf>,
    pub save_error: Option<String>,
    pub history_error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum CommitOutcome {
    Copied(CopiedImage),
    Annotate(AnnotationDocument),
    Ocr(Frame),
    Vault(Frame),
}

#[derive(Debug)]
pub enum SessionError {
    Capture(CaptureError),
    Clipboard(ClipboardError),
    Selection(SelectionError),
    Image(ImageError),
    TopologyChanged,
    Clock,
    NoDesktop,
    NoHistory,
}

impl fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capture(error) => write!(formatter, "{error}"),
            Self::Clipboard(error) => write!(formatter, "{error}"),
            Self::Selection(error) => write!(formatter, "{error}"),
            Self::Image(error) => write!(formatter, "{error}"),
            Self::TopologyChanged => {
                write!(formatter, "monitors changed during selection; try again")
            }
            Self::Clock => formatter.write_str("the system clock is before the Unix epoch"),
            Self::NoDesktop => formatter.write_str("press the Screenshot hotkey before committing"),
            Self::NoHistory => formatter.write_str("no earlier screenshot is in memory"),
        }
    }
}

impl Error for SessionError {}

impl From<CaptureError> for SessionError {
    fn from(error: CaptureError) -> Self {
        Self::Capture(error)
    }
}

impl From<ClipboardError> for SessionError {
    fn from(error: ClipboardError) -> Self {
        Self::Clipboard(error)
    }
}

impl From<SelectionError> for SessionError {
    fn from(error: SelectionError) -> Self {
        Self::Selection(error)
    }
}

impl From<ImageError> for SessionError {
    fn from(error: ImageError) -> Self {
        Self::Image(error)
    }
}

pub struct ScreenshotSession<C: CaptureBackend, B: ClipboardBackend> {
    capture: C,
    clipboard: B,
    config: ScreenshotConfig,
    retry: RetryPolicy,
    selection: SelectionMachine,
    desktop: Option<DesktopFrame>,
}

impl<C: CaptureBackend, B: ClipboardBackend> ScreenshotSession<C, B> {
    pub fn new(capture: C, clipboard: B, config: ScreenshotConfig) -> Self {
        Self {
            capture,
            clipboard,
            config,
            retry: RetryPolicy::default(),
            selection: SelectionMachine::default(),
            desktop: None,
        }
    }

    pub fn with_retry_policy(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    pub fn capture_backend(&self) -> &C {
        &self.capture
    }

    pub fn capture_backend_mut(&mut self) -> &mut C {
        &mut self.capture
    }

    pub fn clipboard_backend(&self) -> &B {
        &self.clipboard
    }

    pub fn clipboard_backend_mut(&mut self) -> &mut B {
        &mut self.clipboard
    }

    pub fn desktop(&self) -> Option<&DesktopFrame> {
        self.desktop.as_ref()
    }

    pub fn selection(&self) -> &SelectionMachine {
        &self.selection
    }

    pub fn begin(&mut self, point: Point) -> Result<(), SessionError> {
        self.desktop = None;
        self.selection.reset();
        let desktop = self.capture.capture()?;
        let mode = SelectionMode::from_config(self.config.default_mode, &desktop.monitors, point);
        self.selection.start(
            point,
            mode,
            desktop.bounds,
            desktop.monitors.clone(),
            desktop.active_window,
        )?;
        self.desktop = Some(desktop);
        Ok(())
    }

    pub fn drag(&mut self, point: Point) -> Result<(), SessionError> {
        self.selection.drag(point)?;
        Ok(())
    }

    pub fn adjust(&mut self, anchor: Point, current: Point) -> Result<(), SessionError> {
        self.selection.adjust(anchor, current)?;
        Ok(())
    }

    pub fn choose(&mut self, mode: SelectionMode) -> Result<(), SessionError> {
        self.selection.choose(mode)?;
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.desktop = None;
        self.selection.cancel();
    }

    pub fn commit(&mut self) -> Result<CommitOutcome, SessionError> {
        self.commit_at_with(unix_time_ms()?, &mut thread_sleep)
    }

    pub fn commit_annotation(&mut self) -> Result<CommitOutcome, SessionError> {
        self.commit_annotation_at_with(unix_time_ms()?, &mut thread_sleep)
    }

    pub fn commit_ocr(&mut self) -> Result<CommitOutcome, SessionError> {
        self.commit_frame().map(CommitOutcome::Ocr)
    }

    pub fn commit_vault(&mut self) -> Result<CommitOutcome, SessionError> {
        self.commit_frame().map(CommitOutcome::Vault)
    }

    fn commit_frame(&mut self) -> Result<Frame, SessionError> {
        let (desktop, region) = self.commit_desktop()?;
        crop_region(&desktop, region)
    }

    pub fn commit_at_with(
        &mut self,
        unix_ms: i64,
        sleep: &mut dyn FnMut(Duration),
    ) -> Result<CommitOutcome, SessionError> {
        self.commit_inner(unix_ms, sleep, self.config.annotate)
    }

    pub fn commit_annotation_at_with(
        &mut self,
        unix_ms: i64,
        sleep: &mut dyn FnMut(Duration),
    ) -> Result<CommitOutcome, SessionError> {
        self.commit_inner(unix_ms, sleep, true)
    }

    fn commit_inner(
        &mut self,
        unix_ms: i64,
        sleep: &mut dyn FnMut(Duration),
        annotate: bool,
    ) -> Result<CommitOutcome, SessionError> {
        let (desktop, region) = self.commit_desktop()?;
        self.commit_region(desktop, region, unix_ms, sleep, annotate)
    }

    fn commit_desktop(&mut self) -> Result<(DesktopFrame, Rect), SessionError> {
        let desktop = self.desktop.as_ref().ok_or(SessionError::NoDesktop)?;
        if !same_topology(&desktop.monitors, &self.capture.monitors()?) {
            self.desktop = None;
            self.selection.reset();
            return Err(SessionError::TopologyChanged);
        }
        let region = self.selection.commit()?;
        let desktop = self.desktop.take().ok_or(SessionError::NoDesktop)?;
        self.selection.reset();
        Ok((desktop, region))
    }

    fn commit_region(
        &mut self,
        desktop: DesktopFrame,
        region: Rect,
        unix_ms: i64,
        sleep: &mut dyn FnMut(Duration),
        annotate: bool,
    ) -> Result<CommitOutcome, SessionError> {
        let frame = crop_region(&desktop, region)?;
        if annotate {
            return Ok(CommitOutcome::Annotate(AnnotationDocument::new(frame)));
        }
        let payload = ClipboardPayload::new(frame)?;
        complete_copy(
            &mut self.clipboard,
            &payload,
            &self.config,
            self.retry,
            unix_ms,
            sleep,
        )
        .map(CommitOutcome::Copied)
    }
}

fn crop_region(desktop: &DesktopFrame, region: Rect) -> Result<Frame, SessionError> {
    let local = Rect::new(
        checked_offset(region.left, desktop.bounds.left)?,
        checked_offset(region.top, desktop.bounds.top)?,
        checked_offset(region.right, desktop.bounds.left)?,
        checked_offset(region.bottom, desktop.bounds.top)?,
    );
    Ok(desktop.image.crop(local)?)
}

pub fn complete_copy(
    clipboard: &mut dyn ClipboardBackend,
    payload: &ClipboardPayload,
    config: &ScreenshotConfig,
    retry: RetryPolicy,
    unix_ms: i64,
    sleep: &mut dyn FnMut(Duration),
) -> Result<CopiedImage, SessionError> {
    let clipboard_attempts = write_with_retry(clipboard, payload, true, retry, sleep)?;
    let mut saved_path = None;
    let mut save_error = None;
    if config.auto_save {
        let folder = if config.save_folder.is_empty() {
            default_save_folder()
        } else {
            Ok(config.save_folder.clone())
        };
        match folder {
            Ok(folder) => match save_png(payload, &folder, unix_ms) {
                Ok(path) => saved_path = Some(path),
                Err(error) => save_error = Some(error.to_string()),
            },
            Err(error) => save_error = Some(error.to_string()),
        }
    }
    Ok(CopiedImage {
        payload: payload.clone(),
        clipboard_attempts,
        saved_path,
        save_error,
        history_error: None,
    })
}

fn checked_offset(value: i32, origin: i32) -> Result<i32, SessionError> {
    value
        .checked_sub(origin)
        .ok_or(SessionError::Image(ImageError::InvalidCrop))
}

fn unix_time_ms() -> Result<i64, SessionError> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| SessionError::Clock)?;
    i64::try_from(duration.as_millis()).map_err(|_| SessionError::Clock)
}

fn thread_sleep(duration: Duration) {
    std::thread::sleep(duration);
}
