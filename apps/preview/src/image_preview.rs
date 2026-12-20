use crate::budget::Deadline;
use crate::{
    detect_format, ImageFormat, ImagePreview, PreviewError, PreviewKind, PreviewOptions, Thumbnail,
};
use image::{DynamicImage, ImageReader, Limits};
use resvg::{tiny_skia, usvg};
#[cfg(not(target_os = "windows"))]
use std::collections::HashSet;
use std::io::Cursor;
use std::sync::{Arc, OnceLock};

static SVG_FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();

pub(crate) fn initialize_svg_fonts() {
    let _ = svg_fonts();
}

pub(crate) fn preview(
    bytes: &[u8],
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<ImagePreview, PreviewError> {
    if detect_format("image.svg", bytes) == PreviewKind::Svg {
        return svg_preview(bytes, options, deadline);
    }
    raster_preview(bytes, options, deadline)
}

fn raster_preview(
    bytes: &[u8],
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<ImagePreview, PreviewError> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(options.max_image_dimension);
    limits.max_image_height = Some(options.max_image_dimension);
    limits.max_alloc = Some(options.max_image_alloc_bytes);
    let mut header_reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| PreviewError::InvalidData(format!("cannot read image header: {error}")))?;
    let mut header_limits = limits.clone();
    header_limits.max_alloc = None;
    header_reader.limits(header_limits);
    let source_format = header_reader.format().ok_or_else(|| {
        PreviewError::UnsupportedFormat("image signature is not recognized".to_string())
    })?;
    let format = map_format(source_format)?;
    let (width, height) = header_reader.into_dimensions().map_err(map_header_error)?;
    deadline.check()?;
    validate_dimensions(width, height, options)?;

    let mut decode_reader = ImageReader::new(Cursor::new(bytes));
    decode_reader.set_format(source_format);
    decode_reader.limits(limits);
    let image = decode_reader.decode().map_err(map_decode_error)?;
    deadline.check()?;
    let thumbnail =
        if width > options.max_thumbnail_dimension || height > options.max_thumbnail_dimension {
            image.thumbnail(
                options.max_thumbnail_dimension,
                options.max_thumbnail_dimension,
            )
        } else {
            image
        };
    deadline.check()?;
    thumbnail_preview(format, width, height, thumbnail)
}

fn validate_explicit_dimensions(
    document: &roxmltree::Document,
    options: &PreviewOptions,
) -> Result<(), PreviewError> {
    let root = document.root_element();
    for value in [root.attribute("width"), root.attribute("height")] {
        if let Some(value) = value.and_then(|value| value.parse::<f32>().ok()) {
            if value.is_finite() && value > options.max_image_dimension as f32 {
                return Err(PreviewError::LimitExceeded("image dimension cap"));
            }
        }
    }
    Ok(())
}

fn svg_preview(
    bytes: &[u8],
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<ImagePreview, PreviewError> {
    let source = std::str::from_utf8(bytes)
        .map_err(|error| PreviewError::InvalidData(format!("SVG is not UTF-8: {error}")))?;
    let document = roxmltree::Document::parse_with_options(
        source,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: options.max_svg_nodes,
        },
    )
    .map_err(|error| PreviewError::InvalidData(format!("invalid SVG XML: {error}")))?;
    deadline.check()?;
    validate_explicit_dimensions(&document, options)?;
    let remaining = deadline.remaining();
    initialize_svg_fonts();
    let deadline = Deadline::new(remaining);

    let parse_options = usvg::Options {
        resources_dir: None,
        fontdb: svg_fonts(),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_xmltree(&document, &parse_options)
        .map_err(|error| PreviewError::InvalidData(format!("invalid SVG: {error}")))?;
    deadline.check()?;

    let size = tree.size();
    let source_width = size.width();
    let source_height = size.height();
    if !source_width.is_finite()
        || !source_height.is_finite()
        || source_width <= 0.0
        || source_height <= 0.0
    {
        return Err(PreviewError::InvalidData(
            "SVG dimensions must be finite and positive".to_string(),
        ));
    }
    if source_width > options.max_image_dimension as f32
        || source_height > options.max_image_dimension as f32
    {
        return Err(PreviewError::LimitExceeded("image dimension cap"));
    }
    let width = source_width.ceil() as u32;
    let height = source_height.ceil() as u32;
    validate_dimensions(width, height, options)?;

    let scale = 1.0_f32
        .min(options.max_thumbnail_dimension as f32 / source_width)
        .min(options.max_thumbnail_dimension as f32 / source_height);
    let thumbnail_width = (source_width * scale).round().max(1.0) as u32;
    let thumbnail_height = (source_height * scale).round().max(1.0) as u32;
    let output_bytes = u64::from(thumbnail_width) * u64::from(thumbnail_height) * 4;
    if output_bytes > options.max_image_alloc_bytes {
        return Err(PreviewError::LimitExceeded("image allocation cap"));
    }
    let mut pixmap = tiny_skia::Pixmap::new(thumbnail_width, thumbnail_height)
        .ok_or(PreviewError::LimitExceeded("image allocation cap"))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    deadline.check()?;

    let mut rgba = Vec::with_capacity(output_bytes as usize);
    for pixel in pixmap.pixels() {
        let color = pixel.demultiply();
        rgba.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    Ok(ImagePreview {
        format: ImageFormat::Svg,
        width,
        height,
        thumbnail: Thumbnail {
            width: thumbnail_width,
            height: thumbnail_height,
            rgba,
        },
    })
}

fn svg_fonts() -> Arc<fontdb::Database> {
    Arc::clone(SVG_FONTS.get_or_init(build_svg_fonts))
}

#[cfg(target_os = "windows")]
fn build_svg_fonts() -> Arc<fontdb::Database> {
    const CORE_FONTS: &[&str] = &[
        "arial.ttf",
        "arialbd.ttf",
        "ariali.ttf",
        "arialbi.ttf",
        "cour.ttf",
        "courbd.ttf",
        "couri.ttf",
        "courbi.ttf",
        "segoeui.ttf",
        "segoeuib.ttf",
        "times.ttf",
        "timesbd.ttf",
        "timesi.ttf",
        "timesbi.ttf",
    ];

    let mut database = fontdb::Database::new();
    if let Some(root) = std::env::var_os("SYSTEMROOT") {
        let directory = std::path::PathBuf::from(root).join("Fonts");
        for name in CORE_FONTS {
            if let Ok(data) = std::fs::read(directory.join(name)) {
                database.load_font_data(data);
            }
        }
    }
    Arc::new(database)
}

#[cfg(not(target_os = "windows"))]
fn build_svg_fonts() -> Arc<fontdb::Database> {
    let mut scanned = fontdb::Database::new();
    scan_trusted_fonts(&mut scanned);
    let mut paths = HashSet::new();
    for face in scanned.faces() {
        if let Some((fontdb::Source::File(path), _)) = scanned.face_source(face.id) {
            paths.insert(path);
        }
    }
    let mut database = fontdb::Database::new();
    for path in paths {
        if let Ok(data) = std::fs::read(path) {
            database.load_font_data(data);
        }
    }
    Arc::new(database)
}

#[cfg(not(target_os = "windows"))]
fn scan_trusted_fonts(database: &mut fontdb::Database) {
    #[cfg(target_os = "linux")]
    {
        database.load_fonts_dir("/usr/share/fonts");
        database.load_fonts_dir("/usr/local/share/fonts");
    }
    #[cfg(target_os = "macos")]
    {
        database.load_fonts_dir("/Library/Fonts");
        database.load_fonts_dir("/System/Library/Fonts");
    }
}

fn map_header_error(error: image::ImageError) -> PreviewError {
    match error {
        image::ImageError::Limits(_) => PreviewError::LimitExceeded("image dimension cap"),
        other => PreviewError::InvalidData(format!("invalid image header: {other}")),
    }
}

fn map_decode_error(error: image::ImageError) -> PreviewError {
    match error {
        image::ImageError::Limits(_) => PreviewError::LimitExceeded("image decoder limit"),
        other => PreviewError::InvalidData(format!("cannot decode image: {other}")),
    }
}

fn validate_dimensions(
    width: u32,
    height: u32,
    options: &PreviewOptions,
) -> Result<(), PreviewError> {
    if width == 0 || height == 0 {
        return Err(PreviewError::InvalidData(
            "image dimensions must be non-zero".to_string(),
        ));
    }
    if width > options.max_image_dimension || height > options.max_image_dimension {
        return Err(PreviewError::LimitExceeded("image dimension cap"));
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > options.max_image_pixels {
        return Err(PreviewError::LimitExceeded("image pixel cap"));
    }
    let rgba_bytes = pixels
        .checked_mul(4)
        .ok_or(PreviewError::LimitExceeded("image allocation cap"))?;
    if rgba_bytes > options.max_image_alloc_bytes {
        return Err(PreviewError::LimitExceeded("image allocation cap"));
    }
    Ok(())
}

fn thumbnail_preview(
    format: ImageFormat,
    width: u32,
    height: u32,
    thumbnail: DynamicImage,
) -> Result<ImagePreview, PreviewError> {
    let thumbnail = thumbnail.to_rgba8();
    let (thumbnail_width, thumbnail_height) = thumbnail.dimensions();
    let expected = u64::from(thumbnail_width) * u64::from(thumbnail_height) * 4;
    if expected != thumbnail.as_raw().len() as u64 {
        return Err(PreviewError::InvalidData(
            "decoder returned an inconsistent thumbnail buffer".to_string(),
        ));
    }
    Ok(ImagePreview {
        format,
        width,
        height,
        thumbnail: Thumbnail {
            width: thumbnail_width,
            height: thumbnail_height,
            rgba: thumbnail.into_raw(),
        },
    })
}

fn map_format(format: image::ImageFormat) -> Result<ImageFormat, PreviewError> {
    match format {
        image::ImageFormat::Png => Ok(ImageFormat::Png),
        image::ImageFormat::Jpeg => Ok(ImageFormat::Jpeg),
        image::ImageFormat::Gif => Ok(ImageFormat::Gif),
        image::ImageFormat::WebP => Ok(ImageFormat::WebP),
        other => Err(PreviewError::UnsupportedFormat(format!(
            "image format {other:?} is disabled"
        ))),
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    fn windows_fonts_are_present_and_loaded_into_memory() {
        let database = build_svg_fonts();
        assert!(
            database.faces().next().is_some(),
            "Windows trusted font directory contained no usable fonts"
        );
        for face in database.faces() {
            assert!(matches!(
                database.face_source(face.id),
                Some((fontdb::Source::Binary(_), _))
            ));
        }
    }
}
