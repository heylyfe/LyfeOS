use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt::{Debug, Display, Formatter};
use zeroize::Zeroize;

pub const MAX_TEXT_BYTES: usize = 64 * 1024;
pub const MAX_RTF_BYTES: usize = 1024 * 1024;
pub const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_IMAGE_DIMENSION: u32 = 4096;
pub const MAX_IMAGE_PIXELS: u64 = 1024 * 1024;
pub const MAX_FILE_PATHS: usize = 1024;
pub const MAX_FILE_LIST_BYTES: usize = 64 * 1024;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ClipboardContent {
    Text(String),
    RichText(RichTextContent),
    Image(ImageContent),
    Files(FileListContent),
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichTextContent {
    pub plain_text: String,
    pub rtf_base64: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageContent {
    pub width: u32,
    pub height: u32,
    pub rgba_base64: String,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileListContent {
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentError {
    Empty,
    TooLarge(&'static str),
    InvalidRtf,
    InvalidBase64(&'static str),
    InvalidImage,
    InvalidPath,
    InvalidFileCount,
}

impl Display for ContentError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(formatter, "clipboard content is empty"),
            Self::TooLarge(kind) => write!(formatter, "{kind} exceeds its size limit"),
            Self::InvalidRtf => write!(formatter, "rich text does not have a valid RTF header"),
            Self::InvalidBase64(kind) => write!(formatter, "{kind} is not valid Base64"),
            Self::InvalidImage => write!(formatter, "image dimensions or RGBA data are invalid"),
            Self::InvalidPath => write!(formatter, "file path is not an absolute local path"),
            Self::InvalidFileCount => write!(formatter, "file list must contain 1 to 1024 paths"),
        }
    }
}

impl Error for ContentError {}

impl ClipboardContent {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    pub fn rich_text(plain_text: String, rtf: &[u8]) -> Result<Self, ContentError> {
        Ok(Self::RichText(RichTextContent {
            plain_text,
            rtf_base64: STANDARD.encode(rtf),
        }))
    }

    pub fn image(width: u32, height: u32, rgba: &[u8]) -> Result<Self, ContentError> {
        Ok(Self::Image(ImageContent {
            width,
            height,
            rgba_base64: STANDARD.encode(rgba),
        }))
    }

    pub fn files(paths: Vec<String>) -> Self {
        Self::Files(FileListContent { paths })
    }

    /// The text without fonts, colours or links; files become their paths. An
    /// image has no text and stays as it is.
    pub fn plain(&self) -> Self {
        match self {
            Self::RichText(rich) if !rich.plain_text.trim().is_empty() => {
                Self::Text(rich.plain_text.clone())
            }
            Self::Files(files) => Self::Text(files.paths.join("\r\n")),
            _ => self.clone(),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Text(_) => "text",
            Self::RichText(_) => "rich text",
            Self::Image(_) => "image",
            Self::Files(_) => "files",
        }
    }

    pub fn validate(&self) -> Result<(), ContentError> {
        match self {
            Self::Text(text) => {
                if text.trim().is_empty() {
                    return Err(ContentError::Empty);
                }
                if text.len() > MAX_TEXT_BYTES {
                    return Err(ContentError::TooLarge("text"));
                }
            }
            Self::RichText(rich) => {
                if rich.plain_text.len() > MAX_TEXT_BYTES {
                    return Err(ContentError::TooLarge("rich-text fallback"));
                }
                let rtf = rich.decoded_rtf()?;
                if rtf.len() > MAX_RTF_BYTES {
                    return Err(ContentError::TooLarge("RTF"));
                }
                if !rtf.starts_with(b"{\\rtf1") {
                    return Err(ContentError::InvalidRtf);
                }
            }
            Self::Image(image) => {
                let rgba = image.decoded_rgba()?;
                validate_image(image.width, image.height, rgba.len())?;
            }
            Self::Files(files) => {
                if files.paths.is_empty() || files.paths.len() > MAX_FILE_PATHS {
                    return Err(ContentError::InvalidFileCount);
                }
                let total_bytes = files
                    .paths
                    .iter()
                    .fold(0_usize, |total, path| total.saturating_add(path.len()));
                if total_bytes > MAX_FILE_LIST_BYTES {
                    return Err(ContentError::TooLarge("file list"));
                }
                for path in &files.paths {
                    validate_local_path(path)?;
                }
            }
        }
        Ok(())
    }

    pub fn byte_len(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::RichText(rich) => rich.plain_text.len().saturating_add(
                base64_decoded_len(&rich.rtf_base64).unwrap_or(rich.rtf_base64.len()),
            ),
            Self::Image(image) => {
                base64_decoded_len(&image.rgba_base64).unwrap_or(image.rgba_base64.len())
            }
            Self::Files(files) => files
                .paths
                .iter()
                .fold(0_usize, |total, path| total.saturating_add(path.len())),
        }
    }

    pub fn searchable_text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::RichText(rich) => {
                let mut text = rich.plain_text.clone();
                if let Ok(rtf) = rich.decoded_rtf() {
                    text.push(' ');
                    text.push_str(&rtf_text(&rtf));
                }
                text
            }
            Self::Image(_) => String::new(),
            Self::Files(files) => files.paths.join(" "),
        }
    }

    pub fn summary(&self, maximum_chars: usize) -> String {
        let summary = match self {
            Self::Text(text) => text.clone(),
            Self::RichText(rich) => rich.plain_text.clone(),
            Self::Image(image) => format!("Image {}×{}", image.width, image.height),
            Self::Files(files) => {
                let first = files.paths.first().map(String::as_str).unwrap_or("");
                format!("{} file(s): {first}", files.paths.len())
            }
        };
        // One line, however many the content has.
        let summary = summary.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut characters = summary.chars();
        let truncated: String = characters.by_ref().take(maximum_chars).collect();
        if characters.next().is_some() {
            format!("{truncated}…")
        } else {
            truncated
        }
    }
}

/// The words in an RTF document, without fonts, styles, pictures and control
/// words. Those look like random tokens and would match any search.
fn rtf_text(rtf: &[u8]) -> String {
    const NOT_TEXT: [&[u8]; 10] = [
        b"fonttbl",
        b"colortbl",
        b"stylesheet",
        b"info",
        b"pict",
        b"themedata",
        b"colorschememapping",
        b"latentstyles",
        b"datastore",
        b"generator",
    ];
    let mut text = String::new();
    let mut skipped = vec![false];
    let mut at = 0;
    while let Some(&byte) = rtf.get(at) {
        at += 1;
        let skipping = skipped.last().copied().unwrap_or(false);
        match byte {
            b'{' => skipped.push(skipping),
            b'}' => drop(skipped.pop()),
            b'\r' | b'\n' => {}
            b'\\' => {
                let rest = &rtf[at..];
                let letters = rest
                    .iter()
                    .take_while(|byte| byte.is_ascii_alphabetic())
                    .count();
                if letters > 0 {
                    let word = &rest[..letters];
                    at += letters;
                    at += usize::from(rtf.get(at) == Some(&b'-'));
                    at += rtf[at..].iter().take_while(|b| b.is_ascii_digit()).count();
                    at += usize::from(rtf.get(at) == Some(&b' '));
                    if NOT_TEXT.contains(&word) {
                        if let Some(skip) = skipped.last_mut() {
                            *skip = true;
                        }
                    } else if matches!(word, b"par" | b"line" | b"tab" | b"cell" | b"row") {
                        text.push('\n');
                    }
                } else {
                    at += 1;
                    match rest.first() {
                        Some(b'*') => {
                            if let Some(skip) = skipped.last_mut() {
                                *skip = true;
                            }
                        }
                        Some(b'\'') => {
                            let code = rest.get(1..3).and_then(|hex| std::str::from_utf8(hex).ok());
                            if let Some(code) =
                                code.and_then(|hex| u8::from_str_radix(hex, 16).ok())
                            {
                                at += 2;
                                if !skipping {
                                    text.push(char::from(code));
                                }
                            }
                        }
                        Some(b'~') if !skipping => text.push(' '),
                        Some(&symbol) if !skipping => text.push(char::from(symbol)),
                        _ => {}
                    }
                }
            }
            _ if !skipping => text.push(char::from(byte)),
            _ => {}
        }
    }
    text
}

impl RichTextContent {
    pub fn decoded_rtf(&self) -> Result<Vec<u8>, ContentError> {
        STANDARD
            .decode(&self.rtf_base64)
            .map_err(|_| ContentError::InvalidBase64("RTF"))
    }
}

impl ImageContent {
    pub fn decoded_rgba(&self) -> Result<Vec<u8>, ContentError> {
        STANDARD
            .decode(&self.rgba_base64)
            .map_err(|_| ContentError::InvalidBase64("image"))
    }
}

impl Debug for ClipboardContent {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClipboardContent")
            .field("kind", &self.kind())
            .field("decoded_bytes", &self.byte_len())
            .finish_non_exhaustive()
    }
}

impl Default for ClipboardContent {
    fn default() -> Self {
        Self::Text(String::new())
    }
}

impl Zeroize for ClipboardContent {
    fn zeroize(&mut self) {
        match self {
            Self::Text(text) => text.zeroize(),
            Self::RichText(rich) => {
                rich.plain_text.zeroize();
                rich.rtf_base64.zeroize();
            }
            Self::Image(image) => image.rgba_base64.zeroize(),
            Self::Files(files) => {
                for path in &mut files.paths {
                    path.zeroize();
                }
            }
        }
    }
}

impl Drop for ClipboardContent {
    fn drop(&mut self) {
        self.zeroize();
    }
}

fn validate_image(width: u32, height: u32, actual_bytes: usize) -> Result<(), ContentError> {
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(ContentError::InvalidImage);
    }
    let pixels = u64::from(width) * u64::from(height);
    let expected_bytes = pixels
        .checked_mul(4)
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or(ContentError::InvalidImage)?;
    if pixels > MAX_IMAGE_PIXELS
        || expected_bytes > MAX_IMAGE_BYTES
        || actual_bytes != expected_bytes
    {
        return Err(ContentError::InvalidImage);
    }
    Ok(())
}

pub(crate) fn validate_local_path(path: &str) -> Result<(), ContentError> {
    let bytes = path.as_bytes();
    let windows_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\');
    let unix_absolute = path.starts_with('/') && !path.starts_with("//");
    if path.contains('\0')
        || path.contains("://")
        || path.starts_with('\\')
        || (!windows_drive && !unix_absolute)
    {
        return Err(ContentError::InvalidPath);
    }
    Ok(())
}

fn base64_decoded_len(encoded: &str) -> Option<usize> {
    if encoded.len() % 4 != 0 {
        return None;
    }
    let padding = if encoded.ends_with("==") {
        2
    } else if encoded.ends_with('=') {
        1
    } else {
        0
    };
    Some(encoded.len() / 4 * 3 - padding)
}
