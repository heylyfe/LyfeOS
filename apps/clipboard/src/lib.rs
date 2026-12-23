#[cfg(windows)]
mod app;
mod content;
mod history;
mod notepad;
mod pins;
mod platform;
mod queue;
mod search;
mod sensitivity;
mod storage;
pub mod theme;
mod transform;

#[cfg(windows)]
pub use app::{run_popup, PopupStores};
pub use content::{
    ClipboardContent, ContentError, FileListContent, ImageContent, RichTextContent,
    MAX_FILE_LIST_BYTES, MAX_FILE_PATHS, MAX_IMAGE_BYTES, MAX_IMAGE_DIMENSION, MAX_IMAGE_PIXELS,
    MAX_RTF_BYTES, MAX_TEXT_BYTES,
};
pub use history::{
    normalize_app_name, CaptureOutcome, ClipboardEntry, ExclusionReason, History, HistoryConfig,
    HistoryError, SensitiveKind,
};
pub use notepad::{default_notepad_folder, send_to_notepad_vault, NotepadError, NotepadOutcome};
pub use pins::{
    Category, ImportReport, Pin, PinBundle, PinDraft, PinError, PinStore, GENERAL_CATEGORY_ID,
    MAX_CATEGORY_CHARS, MAX_LABEL_CHARS, MAX_PINS, MAX_PIN_TOTAL_BYTES, MAX_USER_CATEGORIES,
};
pub use platform::{
    platform_clipboard, platform_listener, ClipboardBackend, ClipboardError, ClipboardListener,
    ClipboardSnapshot, UnsupportedClipboard, UnsupportedListener,
};
#[cfg(windows)]
pub use platform::{WindowsClipboard, WindowsClipboardListener};
pub use queue::PasteQueue;
pub use search::{matches_query, MAX_QUERY_CHARS};
pub use storage::{
    default_history_path, default_pins_path, export_pin_bundle, import_pin_bundle, LoadedHistory,
    LoadedPins, PinStorage, Storage, StorageError,
};
pub use transform::Change;
