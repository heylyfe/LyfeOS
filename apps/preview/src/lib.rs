#![forbid(unsafe_code)]

mod archive;
mod budget;
mod error;
mod image_preview;
mod json;
mod markdown;
mod text;

pub use error::PreviewError;

use budget::{read_bounded, Deadline};
use std::fs::File;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    Text,
    Markdown,
    Json,
    Image,
    Zip,
    Tar,
    TarGz,
    SevenZip,
}

impl PreviewKind {
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, PreviewError> {
        let path = path.as_ref();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                PreviewError::UnsupportedFormat("path has no UTF-8 file name".to_string())
            })?
            .to_ascii_lowercase();

        if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            return Ok(Self::TarGz);
        }

        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match extension.as_str() {
            "txt" | "log" | "csv" | "rs" | "toml" | "yaml" | "yml" | "ini" | "cfg" | "c" | "h"
            | "cpp" | "hpp" | "cs" | "js" | "ts" | "xml" | "html" | "css" => Ok(Self::Text),
            "md" | "markdown" => Ok(Self::Markdown),
            "json" => Ok(Self::Json),
            "png" | "jpg" | "jpeg" | "gif" | "webp" => Ok(Self::Image),
            "zip" => Ok(Self::Zip),
            "tar" => Ok(Self::Tar),
            "7z" => Ok(Self::SevenZip),
            _ => Err(PreviewError::UnsupportedFormat(path.display().to_string())),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PreviewOptions {
    pub max_input_bytes: usize,
    pub max_text_bytes: usize,
    pub max_json_bytes: usize,
    pub max_image_dimension: u32,
    pub max_image_pixels: u64,
    pub max_image_alloc_bytes: u64,
    pub max_thumbnail_dimension: u32,
    pub max_archive_entries: usize,
    pub max_archive_entry_name_bytes: usize,
    pub max_archive_uncompressed_bytes: u64,
    pub timeout: Duration,
}

impl Default for PreviewOptions {
    fn default() -> Self {
        Self {
            max_input_bytes: 32 * 1024 * 1024,
            max_text_bytes: 1024 * 1024,
            max_json_bytes: 4 * 1024 * 1024,
            max_image_dimension: 16_384,
            max_image_pixels: 16 * 1024 * 1024,
            max_image_alloc_bytes: 64 * 1024 * 1024,
            max_thumbnail_dimension: 256,
            max_archive_entries: 10_000,
            max_archive_entry_name_bytes: 4096,
            max_archive_uncompressed_bytes: 256 * 1024 * 1024,
            timeout: Duration::from_secs(2),
        }
    }
}

impl PreviewOptions {
    pub fn validate(&self) -> Result<(), PreviewError> {
        if self.max_input_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_input_bytes must be positive",
            ));
        }
        if self.max_text_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_text_bytes must be positive",
            ));
        }
        if self.max_json_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_json_bytes must be positive",
            ));
        }
        if self.max_image_dimension == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_image_dimension must be positive",
            ));
        }
        if self.max_image_pixels == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_image_pixels must be positive",
            ));
        }
        if self.max_image_alloc_bytes < 4 {
            return Err(PreviewError::InvalidOptions(
                "max_image_alloc_bytes must be at least four",
            ));
        }
        if self.max_thumbnail_dimension == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_thumbnail_dimension must be positive",
            ));
        }
        if self.max_archive_entries == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_archive_entries must be positive",
            ));
        }
        if self.max_archive_entry_name_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_archive_entry_name_bytes must be positive",
            ));
        }
        if self.max_archive_uncompressed_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_archive_uncompressed_bytes must be positive",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPreview {
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonRoot {
    Null,
    Boolean,
    Number,
    String,
    Array,
    Object,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonPreview {
    pub text: String,
    pub truncated: bool,
    pub root: JsonRoot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
    WebP,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagePreview {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    pub thumbnail: Thumbnail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
    SevenZip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveEntryKind {
    File,
    Directory,
    Link,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntry {
    pub name: String,
    pub kind: ArchiveEntryKind,
    pub size: u64,
    pub compressed_size: Option<u64>,
    pub encrypted: Option<bool>,
    pub unsafe_path: bool,
    pub name_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivePreview {
    pub format: ArchiveFormat,
    pub entries: Vec<ArchiveEntry>,
    pub total_entries: Option<u64>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    Text(TextPreview),
    Markdown(TextPreview),
    Json(JsonPreview),
    Image(ImagePreview),
    Archive(ArchivePreview),
}

pub fn preview_file(
    path: impl AsRef<Path>,
    options: &PreviewOptions,
) -> Result<Preview, PreviewError> {
    options.validate()?;
    let deadline = Deadline::new(options.timeout);
    let path = path.as_ref();
    let kind = PreviewKind::from_path(path)?;
    let metadata = std::fs::symlink_metadata(path)?;
    deadline.check()?;
    if !metadata.file_type().is_file() {
        return Err(PreviewError::InvalidData(
            "preview input must be a regular file, not a symlink or special file".to_string(),
        ));
    }
    if metadata.len() > options.max_input_bytes as u64 {
        return Err(PreviewError::InputTooLarge {
            limit: options.max_input_bytes,
        });
    }
    let file = File::open(path)?;
    let opened_metadata = file.metadata()?;
    if !opened_metadata.file_type().is_file() {
        return Err(PreviewError::InvalidData(
            "preview input is not a regular file".to_string(),
        ));
    }
    if opened_metadata.len() > options.max_input_bytes as u64 {
        return Err(PreviewError::InputTooLarge {
            limit: options.max_input_bytes,
        });
    }
    preview_reader_at(kind, file, options, &deadline)
}

pub fn preview_reader(
    kind: PreviewKind,
    reader: impl std::io::Read,
    options: &PreviewOptions,
) -> Result<Preview, PreviewError> {
    options.validate()?;
    let deadline = Deadline::new(options.timeout);
    preview_reader_at(kind, reader, options, &deadline)
}

pub fn preview_bytes(
    kind: PreviewKind,
    bytes: &[u8],
    options: &PreviewOptions,
) -> Result<Preview, PreviewError> {
    options.validate()?;
    if bytes.len() > options.max_input_bytes {
        return Err(PreviewError::InputTooLarge {
            limit: options.max_input_bytes,
        });
    }
    let deadline = Deadline::new(options.timeout);
    dispatch(kind, bytes, options, &deadline)
}

fn preview_reader_at(
    kind: PreviewKind,
    reader: impl std::io::Read,
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<Preview, PreviewError> {
    let bytes = read_bounded(reader, options.max_input_bytes, deadline)?;
    dispatch(kind, &bytes, options, deadline)
}

fn dispatch(
    kind: PreviewKind,
    bytes: &[u8],
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<Preview, PreviewError> {
    deadline.check()?;
    match kind {
        PreviewKind::Text => {
            text::preview(bytes, options.max_text_bytes, deadline).map(Preview::Text)
        }
        PreviewKind::Markdown => {
            markdown::preview(bytes, options.max_text_bytes, deadline).map(Preview::Markdown)
        }
        PreviewKind::Json => json::preview(
            bytes,
            options.max_json_bytes,
            options.max_text_bytes,
            deadline,
        )
        .map(Preview::Json),
        PreviewKind::Image => image_preview::preview(bytes, options, deadline).map(Preview::Image),
        PreviewKind::Zip => archive::zip(bytes, options, deadline).map(Preview::Archive),
        PreviewKind::Tar => archive::tar(bytes, options, deadline).map(Preview::Archive),
        PreviewKind::TarGz => archive::tar_gz(bytes, options, deadline).map(Preview::Archive),
        PreviewKind::SevenZip => archive::seven_zip(bytes, options, deadline).map(Preview::Archive),
    }
}
