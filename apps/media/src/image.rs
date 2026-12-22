use crate::{MediaError, Result};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::io::Cursor;
use std::path::Path;

pub const MAX_ENCODED_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_IMAGE_PIXELS: u64 = 40_000_000;
pub const MAX_IMAGE_AXIS: u32 = 16_384;
pub const MAX_DECODER_ALLOCATION: u64 = 256 * 1024 * 1024;
pub const MAX_EXIF_FIELDS: usize = 64;
pub const MAX_EXIF_VALUE_CHARS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    WebP,
    Gif,
    Bmp,
}

impl ImageKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::WebP => "WebP",
            Self::Gif => "GIF",
            Self::Bmp => "BMP",
        }
    }

    fn from_format(format: image::ImageFormat) -> Result<Self> {
        match format {
            image::ImageFormat::Png => Ok(Self::Png),
            image::ImageFormat::Jpeg => Ok(Self::Jpeg),
            image::ImageFormat::WebP => Ok(Self::WebP),
            image::ImageFormat::Gif => Ok(Self::Gif),
            image::ImageFormat::Bmp => Ok(Self::Bmp),
            image::ImageFormat::Avif => Err(MediaError::new(
                "AVIF is not enabled; no decoder passed the provenance and runtime dependency review",
            )),
            _ => Err(MediaError::new(format!(
                "unsupported image format: {format:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExifField {
    pub ifd: String,
    pub tag: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExifMetadata {
    pub orientation: Option<u32>,
    pub fields: Vec<ExifField>,
    pub warning: Option<String>,
}

impl ExifMetadata {
    fn read(bytes: &[u8], kind: ImageKind) -> Self {
        if !matches!(kind, ImageKind::Jpeg | ImageKind::Png | ImageKind::WebP) {
            return Self::default();
        }
        let mut reader = std::io::BufReader::new(Cursor::new(bytes));
        match exif::Reader::new().read_from_container(&mut reader) {
            Ok(exif) => {
                let orientation = exif
                    .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
                    .and_then(|field| field.value.get_uint(0));
                let fields = exif
                    .fields()
                    .take(MAX_EXIF_FIELDS)
                    .map(|field| ExifField {
                        ifd: format!("{:?}", field.ifd_num),
                        tag: field.tag.to_string(),
                        value: truncate_chars(
                            &field.display_value().with_unit(&exif).to_string(),
                            MAX_EXIF_VALUE_CHARS,
                        ),
                    })
                    .collect();
                Self {
                    orientation,
                    fields,
                    warning: None,
                }
            }
            Err(error) => Self {
                warning: Some(format!("No readable EXIF metadata: {error}")),
                ..Self::default()
            },
        }
    }

    pub fn display_text(&self) -> String {
        let mut lines = Vec::new();
        if let Some(orientation) = self.orientation {
            lines.push(format!("Orientation: {orientation}"));
        }
        for field in &self.fields {
            lines.push(format!("{} / {}: {}", field.ifd, field.tag, field.value));
        }
        if lines.is_empty() {
            lines.push("No EXIF fields found.".to_string());
        }
        if let Some(warning) = &self.warning {
            lines.push(warning.clone());
        }
        lines.join("\r\n")
    }
}

#[derive(Debug, Clone)]
pub struct DecodedImage {
    kind: ImageKind,
    pixels: RgbaImage,
    metadata: ExifMetadata,
}

impl DecodedImage {
    pub fn kind(&self) -> ImageKind {
        self.kind
    }

    pub fn pixels(&self) -> &RgbaImage {
        &self.pixels
    }

    pub fn width(&self) -> u32 {
        self.pixels.width()
    }

    pub fn height(&self) -> u32 {
        self.pixels.height()
    }

    pub fn metadata(&self) -> &ExifMetadata {
        &self.metadata
    }

    pub(crate) fn with_pixels(&self, pixels: RgbaImage) -> Result<Self> {
        crate::edit::validate_dimensions(pixels.width(), pixels.height())?;
        Ok(Self {
            kind: self.kind,
            pixels,
            metadata: self.metadata.clone(),
        })
    }

    pub fn rotated(&self, quarter_turns: u8) -> Self {
        let mut pixels = self.pixels.clone();
        for _ in 0..quarter_turns % 4 {
            pixels = image::imageops::rotate90(&pixels);
        }
        Self {
            kind: self.kind,
            pixels,
            metadata: self.metadata.clone(),
        }
    }

    pub fn display_text(&self) -> String {
        format!(
            "{}\r\n{} × {} pixels\r\n\r\n{}",
            self.kind.label(),
            self.width(),
            self.height(),
            self.metadata.display_text()
        )
    }
}

pub fn decode_path(path: &Path) -> Result<DecodedImage> {
    decode_bytes(&read_bounded(path)?)
        .map_err(|error| MediaError::new(format!("{}: {error}", path.display())))
}

pub(crate) fn read_bounded(path: &Path) -> Result<Vec<u8>> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| MediaError::new(format!("cannot inspect {}: {error}", path.display())))?;
    if metadata.len() > MAX_ENCODED_BYTES as u64 {
        return Err(MediaError::new(format!(
            "{} exceeds the 128 MiB encoded-image limit",
            path.display()
        )));
    }
    std::fs::read(path)
        .map_err(|error| MediaError::new(format!("cannot read {}: {error}", path.display())))
}

pub fn decode_bytes(bytes: &[u8]) -> Result<DecodedImage> {
    if bytes.len() > MAX_ENCODED_BYTES {
        return Err(MediaError::new("encoded image exceeds 128 MiB"));
    }
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let format = reader
        .format()
        .ok_or_else(|| MediaError::new("image format could not be determined"))?;
    let kind = ImageKind::from_format(format)?;
    let metadata = ExifMetadata::read(bytes, kind);
    let mut decoder = reader.into_decoder()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_AXIS);
    limits.max_image_height = Some(MAX_IMAGE_AXIS);
    limits.max_alloc = Some(MAX_DECODER_ALLOCATION);
    decoder.set_limits(limits)?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut decoded = DynamicImage::from_decoder(decoder)?;
    decoded.apply_orientation(orientation);
    let pixels = decoded.to_rgba8();
    let pixel_count = u64::from(pixels.width()) * u64::from(pixels.height());
    if pixel_count == 0 || pixel_count > MAX_IMAGE_PIXELS {
        return Err(MediaError::new(format!(
            "image has {pixel_count} pixels; the limit is {MAX_IMAGE_PIXELS}"
        )));
    }
    Ok(DecodedImage {
        kind,
        pixels,
        metadata,
    })
}

fn truncate_chars(value: &str, maximum: usize) -> String {
    if value.chars().count() <= maximum {
        return value.to_string();
    }
    let mut truncated: String = value.chars().take(maximum.saturating_sub(1)).collect();
    truncated.push('…');
    truncated
}
