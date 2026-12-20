use std::error::Error;
use std::fmt::{Debug, Display, Formatter};

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::WindowsClipboard;

#[derive(PartialEq, Eq)]
pub struct ClipboardSnapshot {
    pub text: String,
    pub source_app: Option<String>,
}

impl Debug for ClipboardSnapshot {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClipboardSnapshot")
            .field("source_app", &self.source_app)
            .field("text_bytes", &self.text.len())
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardError {
    Unsupported,
    Unavailable(&'static str),
    InvalidData(&'static str),
    Os { operation: &'static str, code: u32 },
}

impl Display for ClipboardError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported => write!(
                formatter,
                "clipboard access is unsupported on this platform"
            ),
            Self::Unavailable(operation) => {
                write!(formatter, "clipboard {operation} is unavailable")
            }
            Self::InvalidData(message) => write!(formatter, "invalid clipboard data: {message}"),
            Self::Os { operation, code } => {
                write!(
                    formatter,
                    "clipboard {operation} failed with OS error {code}"
                )
            }
        }
    }
}

impl Error for ClipboardError {}

pub trait ClipboardBackend {
    fn read_text(&mut self) -> Result<Option<ClipboardSnapshot>, ClipboardError>;
    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError>;
}

#[derive(Debug, Default)]
pub struct UnsupportedClipboard;

impl ClipboardBackend for UnsupportedClipboard {
    fn read_text(&mut self) -> Result<Option<ClipboardSnapshot>, ClipboardError> {
        Err(ClipboardError::Unsupported)
    }

    fn write_text(&mut self, _text: &str) -> Result<(), ClipboardError> {
        Err(ClipboardError::Unsupported)
    }
}

pub fn platform_clipboard() -> Box<dyn ClipboardBackend> {
    #[cfg(windows)]
    {
        Box::new(WindowsClipboard)
    }
    #[cfg(not(windows))]
    {
        Box::new(UnsupportedClipboard)
    }
}
