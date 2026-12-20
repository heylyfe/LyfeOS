use crate::budget::Deadline;
use crate::{ImageFormat, ImagePreview, PreviewError, PreviewOptions, Thumbnail};
use image::{DynamicImage, ImageReader, Limits};
use std::io::Cursor;

pub(crate) fn preview(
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
