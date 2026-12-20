mod history;
mod platform;
mod sensitivity;
mod storage;

pub use history::{
    CaptureOutcome, ClipboardEntry, ExclusionReason, History, HistoryConfig, HistoryError,
    SensitiveKind,
};
#[cfg(windows)]
pub use platform::WindowsClipboard;
pub use platform::{
    platform_clipboard, ClipboardBackend, ClipboardError, ClipboardSnapshot, UnsupportedClipboard,
};
pub use storage::{default_history_path, LoadedHistory, Storage, StorageError};
