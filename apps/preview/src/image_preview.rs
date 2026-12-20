use crate::budget::Deadline;
use crate::{
    detect_format, ImageFormat, ImagePreview, PreviewError, PreviewKind, PreviewOptions, Thumbnail,
};
use image::{DynamicImage, ImageReader, Limits};
use resvg::{tiny_skia, usvg};
use std::collections::HashSet;
use std::io::Cursor;
use std::sync::{Arc, OnceLock};

static SVG_FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();

#[cfg(any(target_os = "linux", target_os = "windows"))]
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
    Arc::clone(SVG_FONTS.get_or_init(|| {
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
    }))
}

fn scan_trusted_fonts(database: &mut fontdb::Database) {
    #[cfg(target_os = "linux")]
    {
        database.load_fonts_dir("/usr/share/fonts");
        database.load_fonts_dir("/usr/local/share/fonts");
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(root) = std::env::var_os("SYSTEMROOT") {
            database.load_fonts_dir(std::path::PathBuf::from(root).join("Fonts"));
        }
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
