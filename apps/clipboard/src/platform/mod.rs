use std::error::Error;
use std::fmt::{Debug, Display, Formatter};

use crate::content::{ClipboardContent, ContentError};

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{
    map_file, press_paste, press_paste_after_hiding, system_reduced_motion, system_work_area,
    wake_popup, WindowsClipboard, WindowsClipboardListener,
};

#[derive(PartialEq, Eq)]
pub struct ClipboardSnapshot {
    pub content: ClipboardContent,
    pub source_app: Option<String>,
}

impl Debug for ClipboardSnapshot {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClipboardSnapshot")
            .field("content_kind", &self.content.kind())
            .field("source_app", &self.source_app)
            .field("decoded_bytes", &self.content.byte_len())
            .finish_non_exhaustive()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ClipboardError {
    Unsupported,
    ExcludedByOwner,
    Unavailable(&'static str),
    InvalidData(&'static str),
    InvalidContent(ContentError),
    Os { operation: &'static str, code: u32 },
}

impl Display for ClipboardError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported => write!(
                formatter,
                "clipboard access is unsupported on this platform"
            ),
            Self::ExcludedByOwner => {
                write!(formatter, "clipboard owner marked this content as excluded")
            }
            Self::Unavailable(operation) => {
                write!(formatter, "clipboard {operation} is unavailable")
            }
            Self::InvalidData(message) => write!(formatter, "invalid clipboard data: {message}"),
            Self::InvalidContent(source) => {
                write!(formatter, "invalid clipboard content: {source}")
            }
            Self::Os { operation, code } => {
                write!(
                    formatter,
                    "clipboard {operation} failed with OS error {code}"
                )
            }
        }
    }
}

impl Error for ClipboardError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidContent(source) => Some(source),
            _ => None,
        }
    }
}

impl From<ContentError> for ClipboardError {
    fn from(error: ContentError) -> Self {
        Self::InvalidContent(error)
    }
}

/// What `CanIncludeInClipboardHistory` says: a DWORD, zero for "do not keep
/// this". Browsers set it for private windows. Unreadable counts as zero.
#[cfg_attr(not(windows), allow(dead_code))]
fn history_allowed(answer: Option<&[u8]>) -> bool {
    answer
        .and_then(|bytes| bytes.first_chunk::<4>())
        .is_some_and(|dword| u32::from_le_bytes(*dword) != 0)
}

pub trait ClipboardBackend {
    fn read(&mut self) -> Result<Option<ClipboardSnapshot>, ClipboardError>;
    fn write(&mut self, content: &ClipboardContent) -> Result<(), ClipboardError>;
}

/// Called from the listener's thread when the clipboard changes, so nothing
/// has to poll for it.
pub type Waker = std::sync::Arc<dyn Fn() + Send + Sync>;

pub trait ClipboardListener {
    /// Takes effect at the next `start`.
    fn set_waker(&mut self, _waker: Waker) {}
    fn start(&mut self) -> Result<(), ClipboardError>;
    fn stop(&mut self) -> Result<(), ClipboardError>;
    fn take_changed(&mut self) -> bool;
    fn is_running(&self) -> bool;
}

#[derive(Debug, Default)]
pub struct UnsupportedClipboard;

impl ClipboardBackend for UnsupportedClipboard {
    fn read(&mut self) -> Result<Option<ClipboardSnapshot>, ClipboardError> {
        Err(ClipboardError::Unsupported)
    }

    fn write(&mut self, _content: &ClipboardContent) -> Result<(), ClipboardError> {
        Err(ClipboardError::Unsupported)
    }
}

#[derive(Debug, Default)]
pub struct UnsupportedListener;

impl ClipboardListener for UnsupportedListener {
    fn start(&mut self) -> Result<(), ClipboardError> {
        Err(ClipboardError::Unsupported)
    }

    fn stop(&mut self) -> Result<(), ClipboardError> {
        Ok(())
    }

    fn take_changed(&mut self) -> bool {
        false
    }

    fn is_running(&self) -> bool {
        false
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

pub fn platform_listener() -> Box<dyn ClipboardListener> {
    #[cfg(windows)]
    {
        Box::new(WindowsClipboardListener::default())
    }
    #[cfg(not(windows))]
    {
        Box::new(UnsupportedListener)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_zero_or_unreadable_history_answer_means_do_not_keep() {
        assert!(history_allowed(Some(&[1, 0, 0, 0])));
        assert!(history_allowed(Some(&[1, 0, 0, 0, 0, 0, 0, 0])));
        for no in [None, Some(&[0u8, 0, 0, 0][..]), Some(&[1][..]), Some(&[])] {
            assert!(!history_allowed(no), "{no:?}");
        }
    }
}
