mod ora;
mod png;
mod recovery;

pub use ora::{load_ora, save_ora};
pub use png::{decode_png, encode_png};
pub use recovery::{open_recovery, Autosave, RecoveryStore};

use crate::{Document, DocumentError};
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const MAX_FILE_BYTES: u64 = 300 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct FileError(pub String);

impl fmt::Display for FileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for FileError {}

impl From<io::Error> for FileError {
    fn from(error: io::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<DocumentError> for FileError {
    fn from(error: DocumentError) -> Self {
        Self(error.0)
    }
}

impl From<::png::DecodingError> for FileError {
    fn from(error: ::png::DecodingError) -> Self {
        Self(error.to_string())
    }
}

impl From<::png::EncodingError> for FileError {
    fn from(error: ::png::EncodingError) -> Self {
        Self(error.to_string())
    }
}

impl From<zip::result::ZipError> for FileError {
    fn from(error: zip::result::ZipError) -> Self {
        Self(error.to_string())
    }
}

impl From<serde_json::Error> for FileError {
    fn from(error: serde_json::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<String> for FileError {
    fn from(error: String) -> Self {
        Self(error)
    }
}

impl From<&str> for FileError {
    fn from(error: &str) -> Self {
        Self(error.to_owned())
    }
}

pub fn load_png(path: &Path, memory_cap: usize) -> Result<Document, FileError> {
    let bytes = read_file_bounded(path, MAX_FILE_BYTES)?;
    let canvas = decode_png(&bytes)?;
    let width = canvas.width();
    let height = canvas.height();
    let mut layer = crate::Layer::raster(1, "Layer 1", width, height);
    layer.kind = crate::LayerKind::Raster(canvas);
    Ok(Document::from_parts(
        width,
        height,
        vec![layer],
        Some(1),
        memory_cap,
    )?)
}

pub fn save_png(document: &Document, path: &Path) -> Result<(), FileError> {
    let bytes = encode_png(&document.composite())?;
    write_atomic(path, &bytes)
}

pub fn load_auto(path: &Path, memory_cap: usize) -> Result<Document, FileError> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "ora" => load_ora(path, memory_cap),
        "png" => load_png(path, memory_cap),
        _ => Err(FileError("Sketch opens .ora and .png files".to_owned())),
    }
}

pub(crate) fn read_file_bounded(path: &Path, maximum: u64) -> Result<Vec<u8>, FileError> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() || metadata.len() > maximum {
        return Err(FileError(format!(
            "file is not a regular file within the {} byte limit",
            maximum
        )));
    }
    Ok(fs::read(path)?)
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), FileError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = temporary_path(path);
    let result = (|| {
        let mut file = File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub(crate) fn temporary_path(path: &Path) -> PathBuf {
    let mut value = path.as_os_str().to_os_string();
    value.push(".tmp");
    PathBuf::from(value)
}
