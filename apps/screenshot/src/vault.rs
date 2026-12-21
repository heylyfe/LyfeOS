use crate::clipboard::{write_text_with_retry, ClipboardBackend, ClipboardError, RetryPolicy};
use crate::image::{Frame, ImageError};
use crate::save::{file_name_at, SaveError};
use notepad::fs::{FsBackend, RealFs};
use notepad::vault::inbox::attach_screenshot;
use notepad::vault::VaultError;
use screenshot_config::validate_save_folder;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultAttachment {
    pub relative_path: String,
    pub absolute_path: PathBuf,
    pub markdown: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultCopy {
    pub attachment: VaultAttachment,
    pub clipboard_attempts: usize,
}

#[derive(Debug)]
pub enum VaultExportError {
    InvalidFolder(String),
    Save(SaveError),
    Image(ImageError),
    Notepad(VaultError),
    Clipboard {
        error: ClipboardError,
        attachment: VaultAttachment,
    },
}

impl fmt::Display for VaultExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFolder(message) => write!(formatter, "unsafe Notepad vault: {message}"),
            Self::Save(error) => write!(formatter, "could not name the vault attachment: {error}"),
            Self::Image(error) => {
                write!(formatter, "could not encode the vault attachment: {error}")
            }
            Self::Notepad(error) => {
                write!(formatter, "could not save the vault attachment: {error}")
            }
            Self::Clipboard { error, attachment } => write!(
                formatter,
                "image was saved to {} but the Markdown link could not be copied: {error}",
                attachment.absolute_path.display()
            ),
        }
    }
}

impl Error for VaultExportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Save(error) => Some(error),
            Self::Image(error) => Some(error),
            Self::Notepad(error) => Some(error),
            Self::Clipboard { error, .. } => Some(error),
            Self::InvalidFolder(_) => None,
        }
    }
}

pub fn default_notepad_vault() -> PathBuf {
    notepad::Config::for_user().default_vault
}

pub fn send_frame_to_vault(
    clipboard: &mut dyn ClipboardBackend,
    frame: &Frame,
    root: &Path,
    unix_ms: i64,
    retry: RetryPolicy,
    sleep: &mut dyn FnMut(Duration),
) -> Result<VaultCopy, VaultExportError> {
    send_frame_to_vault_with_fs(
        clipboard,
        frame,
        root,
        unix_ms,
        retry,
        sleep,
        &RealFs::new(),
    )
}

pub fn send_frame_to_vault_with_fs(
    clipboard: &mut dyn ClipboardBackend,
    frame: &Frame,
    root: &Path,
    unix_ms: i64,
    retry: RetryPolicy,
    sleep: &mut dyn FnMut(Duration),
    fs: &dyn FsBackend,
) -> Result<VaultCopy, VaultExportError> {
    let root_text = root
        .to_str()
        .ok_or_else(|| VaultExportError::InvalidFolder("path is not valid UTF-8".to_owned()))?;
    validate_save_folder(root_text)
        .map_err(|error| VaultExportError::InvalidFolder(error.message))?;
    if !root.is_absolute() {
        return Err(VaultExportError::InvalidFolder(
            "vault root must be absolute".to_owned(),
        ));
    }
    let file_name = file_name_at(unix_ms).map_err(VaultExportError::Save)?;
    let png = frame.encode_png().map_err(VaultExportError::Image)?;
    let relative_path = attach_screenshot(fs, root, file_name.trim_end_matches(".png"), &png)
        .map_err(VaultExportError::Notepad)?;
    let attachment = VaultAttachment {
        absolute_path: root.join(&relative_path),
        markdown: ["![](/", relative_path.as_str(), ")"].concat(),
        relative_path,
    };
    let clipboard_attempts = write_text_with_retry(clipboard, &attachment.markdown, retry, sleep)
        .map_err(|error| VaultExportError::Clipboard {
        error,
        attachment: attachment.clone(),
    })?;
    Ok(VaultCopy {
        attachment,
        clipboard_attempts,
    })
}
