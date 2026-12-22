mod annotation;
mod capture;
mod clipboard;
mod color;
mod config;
mod feedback;
mod geometry;
mod history;
mod icon;
mod image;
mod ocr;
mod pin;
mod save;
mod selection;
mod session;
pub mod theme;
mod vault;

#[cfg(windows)]
mod windows;

/// One capture without staying in the background: `screenshot capture`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OneShot {
    Image,
    Text,
}

pub use annotation::{
    Annotation, AnnotationDocument, AnnotationError, MAX_ANNOTATIONS, MAX_PEN_POINTS,
    MAX_TEXT_CHARS,
};
pub use capture::{CaptureBackend, CaptureError, DesktopFrame, FakeCapture, UnsupportedCapture};
pub use clipboard::{
    write_text_with_retry, write_with_retry, ClipboardBackend, ClipboardError, FakeClipboard,
    FakeWrite, RetryPolicy, UnsupportedClipboard,
};
pub use color::{color_at, copy_color_with_retry, hex_color};
pub use config::{
    default_settings_path, load_settings, load_settings_from, parse_setting_value,
    set_setting_from_str, validate_hotkeys, write_setting, ConfigLoadError, LoadedSettings,
    COLOR_PICKER_HOTKEY, LYFEOS_GLOBAL_HOTKEYS, PIN_HOTKEY,
};
pub use feedback::Feedback;
pub use geometry::{
    logical_to_physical, monitor_at, physical_to_logical, same_topology, virtual_bounds,
    GeometryError, Monitor, Point, Rect,
};
pub use history::{
    CaptureHistory, HistoryEntry, HistoryError, CAPTURE_HISTORY_LIMIT,
    CAPTURE_HISTORY_MEMORY_BUDGET, CAPTURE_THUMBNAIL_SIZE,
};
pub use icon::{icon_frame, ICON_SIZE};
pub use image::{
    build_dib, decode_dib, decode_png, encode_png_rgba, ClipboardPayload, Frame, ImageError,
    MAX_FRAME_BYTES, MAX_PAYLOAD_BYTES,
};
pub use ocr::{
    copy_text, prepare_ocr_frame, recognize_and_copy, validate_ocr_text, FakeOcr, OcrBackend,
    OcrError, TextCopy, MAX_OCR_TEXT_BYTES,
};
pub use pin::{fit_frame, initial_pin_bounds};
pub use save::{
    default_save_folder, file_name_at, save_bytes, save_frame_png, save_png, SaveError,
};
pub use screenshot_config::{
    CaptureMode, ConfigError, Hotkey, Modifiers, ScreenshotConfig, HISTORY_HOTKEY,
    NOTEPAD_VAULT_HOTKEY, OCR_HOTKEY,
};
pub use selection::{Selection, SelectionError, SelectionMachine, SelectionMode, SelectionState};
pub use session::{complete_copy, CommitOutcome, CopiedImage, ScreenshotSession, SessionError};
pub use vault::{
    default_notepad_vault, send_frame_to_vault, send_frame_to_vault_with_fs, VaultAttachment,
    VaultCopy, VaultExportError,
};

#[cfg(windows)]
pub use windows::run_windows;
