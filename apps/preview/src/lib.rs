#![deny(unsafe_code)]

mod archive;
mod budget;
mod detect;
mod error;
mod explorer;
mod image_preview;
mod json;
mod markdown;
mod office;
#[cfg(feature = "ui")]
mod open;
mod pdf;
mod renderer;
mod sandbox;
mod text;
#[cfg(feature = "ui")]
mod ui;
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
mod windows_sandbox;
mod worker;

pub use detect::detect_format;
pub use error::PreviewError;
pub use explorer::{
    parse_explorer_message, ExplorerEnvelope, ExplorerRequest, FileIdentity, NavigationDirection,
    PreviewEnvelope, PreviewEvent, EXPLORER_IPC_VERSION, MAX_EXPLORER_MESSAGE_BYTES,
};
pub use renderer::{
    render_path, render_path_page, render_path_page_cancellable, LocalRenderer, Renderer,
};
#[cfg(feature = "ui")]
pub use ui::{
    PreviewApp, ResolvedTheme, ThemeChoice, CANONICAL_TOKENS, TOKEN_SHA256, TOKEN_SOURCE_COMMIT,
};
pub use worker::{worker_main, ProcessRenderer, RenderCancellation};

use budget::{read_bounded, Deadline};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use syntax_highlight::Language;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewKind {
    Text,
    Code,
    Markdown,
    Json,
    Csv,
    Image,
    Svg,
    Pdf,
    Docx,
    Pptx,
    Xlsx,
    Zip,
    Tar,
    TarGz,
    SevenZip,
    Unsupported,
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
            "txt" | "log" => Ok(Self::Text),
            "rs" | "toml" | "yaml" | "yml" | "ini" | "cfg" | "c" | "h" | "cpp" | "hpp" | "cs"
            | "js" | "ts" | "xml" | "html" | "css" | "py" | "java" | "go" | "rb" | "php" | "sh"
            | "ps1" | "sql" => Ok(Self::Code),
            "csv" => Ok(Self::Csv),
            "md" | "markdown" => Ok(Self::Markdown),
            "json" => Ok(Self::Json),
            "png" | "jpg" | "jpeg" | "gif" | "webp" => Ok(Self::Image),
            "svg" => Ok(Self::Svg),
            "pdf" => Ok(Self::Pdf),
            "docx" => Ok(Self::Docx),
            "pptx" => Ok(Self::Pptx),
            "xlsx" => Ok(Self::Xlsx),
            "zip" => Ok(Self::Zip),
            "tar" => Ok(Self::Tar),
            "7z" => Ok(Self::SevenZip),
            _ => Err(PreviewError::UnsupportedFormat(path.display().to_string())),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewOptions {
    pub max_input_bytes: usize,
    pub max_text_bytes: usize,
    pub max_json_bytes: usize,
    pub max_image_dimension: u32,
    pub max_image_pixels: u64,
    pub max_image_alloc_bytes: u64,
    pub max_thumbnail_dimension: u32,
    pub max_svg_nodes: u32,
    pub max_archive_entries: usize,
    pub max_archive_entry_name_bytes: usize,
    pub max_archive_uncompressed_bytes: u64,
    pub max_office_uncompressed_bytes: u64,
    pub max_office_xml_bytes: usize,
    pub max_office_xml_depth: usize,
    pub max_office_text_bytes: usize,
    pub max_office_pages: usize,
    pub max_office_images: usize,
    pub max_office_image_bytes: usize,
    pub max_pdf_pages: usize,
    pub max_worker_memory_bytes: u64,
    pub worker_cpu_seconds: u64,
    pub worker_timeout: Duration,
    pub max_worker_response_bytes: usize,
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
            max_svg_nodes: 100_000,
            max_archive_entries: 10_000,
            max_archive_entry_name_bytes: 4096,
            max_archive_uncompressed_bytes: 256 * 1024 * 1024,
            max_office_uncompressed_bytes: 64 * 1024 * 1024,
            max_office_xml_bytes: 4 * 1024 * 1024,
            max_office_xml_depth: 64,
            max_office_text_bytes: 1024 * 1024,
            max_office_pages: 100,
            max_office_images: 16,
            max_office_image_bytes: 8 * 1024 * 1024,
            max_pdf_pages: 1000,
            max_worker_memory_bytes: 512 * 1024 * 1024,
            worker_cpu_seconds: 5,
            worker_timeout: Duration::from_secs(5),
            max_worker_response_bytes: 32 * 1024 * 1024,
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
        if self.max_svg_nodes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_svg_nodes must be positive",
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
        if self.max_office_uncompressed_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_office_uncompressed_bytes must be positive",
            ));
        }
        if self.max_office_xml_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_office_xml_bytes must be positive",
            ));
        }
        if self.max_office_xml_depth == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_office_xml_depth must be positive",
            ));
        }
        if self.max_office_text_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_office_text_bytes must be positive",
            ));
        }
        if self.max_office_pages == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_office_pages must be positive",
            ));
        }
        if self.max_office_images == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_office_images must be positive",
            ));
        }
        if self.max_office_image_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_office_image_bytes must be positive",
            ));
        }
        if self.max_pdf_pages == 0 || self.max_pdf_pages > u32::MAX as usize {
            return Err(PreviewError::InvalidOptions(
                "max_pdf_pages must be between 1 and u32::MAX",
            ));
        }
        if self.max_worker_memory_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_worker_memory_bytes must be positive",
            ));
        }
        if self.worker_cpu_seconds == 0 {
            return Err(PreviewError::InvalidOptions(
                "worker_cpu_seconds must be positive",
            ));
        }
        if self.max_worker_response_bytes == 0 {
            return Err(PreviewError::InvalidOptions(
                "max_worker_response_bytes must be positive",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextPreview {
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightedTextPreview {
    pub text: String,
    pub truncated: bool,
    pub spans: Vec<syntax_highlight::Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JsonRoot {
    Null,
    Boolean,
    Number,
    String,
    Array,
    Object,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsonPreview {
    pub text: String,
    pub truncated: bool,
    pub root: JsonRoot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
    WebP,
    Svg,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImagePreview {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    pub thumbnail: Thumbnail,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfPreview {
    pub page: u32,
    pub total_pages: u32,
    pub thumbnail: Thumbnail,
    pub text: Vec<String>,
    pub text_truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentFormat {
    Docx,
    Pptx,
    Xlsx,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentBlock {
    Text(String),
    Image(ImagePreview),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentPage {
    pub label: String,
    pub blocks: Vec<DocumentBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentPreview {
    pub format: DocumentFormat,
    pub pages: Vec<DocumentPage>,
    pub truncated: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupportedPreview {
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
    SevenZip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArchiveEntryKind {
    File,
    Directory,
    Link,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveEntry {
    pub name: String,
    pub kind: ArchiveEntryKind,
    pub size: u64,
    pub compressed_size: Option<u64>,
    pub encrypted: Option<bool>,
    pub unsafe_path: bool,
    pub name_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchivePreview {
    pub format: ArchiveFormat,
    pub entries: Vec<ArchiveEntry>,
    pub total_entries: Option<u64>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preview {
    Text(TextPreview),
    Code(HighlightedTextPreview),
    Markdown(HighlightedTextPreview),
    Json(JsonPreview),
    Csv(TextPreview),
    Image(ImagePreview),
    Pdf(PdfPreview),
    Document(DocumentPreview),
    Archive(ArchivePreview),
    Unsupported(UnsupportedPreview),
}

pub fn preview_file(
    path: impl AsRef<Path>,
    options: &PreviewOptions,
) -> Result<Preview, PreviewError> {
    render_path(&LocalRenderer, path, options)
}

pub fn preview_reader(
    kind: PreviewKind,
    reader: impl std::io::Read,
    options: &PreviewOptions,
) -> Result<Preview, PreviewError> {
    options.validate()?;
    let deadline = Deadline::new(options.timeout);
    let bytes = read_bounded(reader, options.max_input_bytes, &deadline)?;
    dispatch(kind, &bytes, 0, options, &deadline, None)
}

pub fn preview_bytes(
    kind: PreviewKind,
    bytes: &[u8],
    options: &PreviewOptions,
) -> Result<Preview, PreviewError> {
    preview_bytes_page(kind, bytes, 0, options)
}

pub fn preview_bytes_page(
    kind: PreviewKind,
    bytes: &[u8],
    page: u32,
    options: &PreviewOptions,
) -> Result<Preview, PreviewError> {
    preview_bytes_page_with_language(kind, bytes, page, options, None)
}

pub(crate) fn preview_bytes_page_with_language(
    kind: PreviewKind,
    bytes: &[u8],
    page: u32,
    options: &PreviewOptions,
    language: Option<Language>,
) -> Result<Preview, PreviewError> {
    options.validate()?;
    if bytes.len() > options.max_input_bytes {
        return Err(PreviewError::InputTooLarge {
            limit: options.max_input_bytes,
        });
    }
    let deadline = Deadline::new(options.timeout);
    dispatch(kind, bytes, page, options, &deadline, language)
}

pub(crate) fn dispatch(
    kind: PreviewKind,
    bytes: &[u8],
    page: u32,
    options: &PreviewOptions,
    deadline: &Deadline,
    language: Option<Language>,
) -> Result<Preview, PreviewError> {
    deadline.check()?;
    if page != 0 && kind != PreviewKind::Pdf {
        return Err(PreviewError::InvalidData(
            "page navigation is only available for PDF".to_string(),
        ));
    }
    match kind {
        PreviewKind::Text => {
            text::preview(bytes, options.max_text_bytes, deadline).map(Preview::Text)
        }
        PreviewKind::Code => text::preview(bytes, options.max_text_bytes, deadline)
            .and_then(|preview| text::highlighted(preview, language, deadline))
            .map(Preview::Code),
        PreviewKind::Csv => {
            text::preview(bytes, options.max_text_bytes, deadline).map(Preview::Csv)
        }
        PreviewKind::Markdown => markdown::preview(bytes, options.max_text_bytes, deadline)
            .and_then(|preview| text::highlighted(preview, Some(Language::Markdown), deadline))
            .map(Preview::Markdown),
        PreviewKind::Json => json::preview(
            bytes,
            options.max_json_bytes,
            options.max_text_bytes,
            deadline,
        )
        .map(Preview::Json),
        PreviewKind::Image | PreviewKind::Svg => {
            image_preview::preview(bytes, options, deadline).map(Preview::Image)
        }
        PreviewKind::Pdf => pdf::preview(bytes, page, options, deadline).map(Preview::Pdf),
        PreviewKind::Docx | PreviewKind::Pptx | PreviewKind::Xlsx => {
            office::preview(kind, bytes, options, deadline).map(Preview::Document)
        }
        PreviewKind::Zip => archive::zip(bytes, options, deadline).map(Preview::Archive),
        PreviewKind::Tar => archive::tar(bytes, options, deadline).map(Preview::Archive),
        PreviewKind::TarGz => archive::tar_gz(bytes, options, deadline).map(Preview::Archive),
        PreviewKind::SevenZip => archive::seven_zip(bytes, options, deadline).map(Preview::Archive),
        PreviewKind::Unsupported => Ok(Preview::Unsupported(UnsupportedPreview {
            reason: "No preview renderer is available for this file type".to_string(),
        })),
    }
}
