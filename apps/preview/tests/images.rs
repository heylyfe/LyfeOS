use image::{DynamicImage, ImageBuffer, Rgb, Rgba};
use preview::{preview_bytes, ImageFormat, Preview, PreviewError, PreviewKind, PreviewOptions};
use std::io::Cursor;
use std::time::Duration;

fn encode(format: image::ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    match format {
        image::ImageFormat::Jpeg => {
            DynamicImage::ImageRgb8(ImageBuffer::from_pixel(width, height, Rgb([20, 40, 60])))
                .write_to(&mut Cursor::new(&mut bytes), format)
                .unwrap();
        }
        _ => {
            DynamicImage::ImageRgba8(ImageBuffer::from_pixel(
                width,
                height,
                Rgba([20, 40, 60, 255]),
            ))
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap();
        }
    }
    bytes
}

#[test]
fn png_jpeg_gif_and_webp_produce_bounded_rgba_thumbnails() {
    let cases = [
        (image::ImageFormat::Png, ImageFormat::Png),
        (image::ImageFormat::Jpeg, ImageFormat::Jpeg),
        (image::ImageFormat::Gif, ImageFormat::Gif),
        (image::ImageFormat::WebP, ImageFormat::WebP),
    ];
    let options = PreviewOptions {
        max_thumbnail_dimension: 16,
        ..PreviewOptions::default()
    };

    for (encoding, expected) in cases {
        let bytes = encode(encoding, 40, 20);
        let preview = preview_bytes(PreviewKind::Image, &bytes, &options).unwrap();
        let Preview::Image(image) = preview else {
            panic!("wrong preview kind");
        };
        assert_eq!(image.format, expected);
        assert_eq!((image.width, image.height), (40, 20));
        assert!(image.thumbnail.width <= 16);
        assert!(image.thumbnail.height <= 16);
        assert_eq!(
            image.thumbnail.rgba.len(),
            (image.thumbnail.width * image.thumbnail.height * 4) as usize
        );
    }
}

#[test]
fn small_images_are_not_upscaled() {
    let bytes = encode(image::ImageFormat::Png, 4, 2);
    let options = PreviewOptions {
        max_thumbnail_dimension: 16,
        ..PreviewOptions::default()
    };
    let preview = preview_bytes(PreviewKind::Image, &bytes, &options).unwrap();
    let Preview::Image(image) = preview else {
        panic!("wrong preview kind");
    };
    assert_eq!((image.thumbnail.width, image.thumbnail.height), (4, 2));
}

#[test]
fn dimension_pixel_and_allocation_caps_are_enforced() {
    let bytes = encode(image::ImageFormat::Png, 32, 32);
    let dimension_limited = PreviewOptions {
        max_image_dimension: 16,
        ..PreviewOptions::default()
    };
    assert!(preview_bytes(PreviewKind::Image, &bytes, &dimension_limited).is_err());

    let pixel_limited = PreviewOptions {
        max_image_pixels: 100,
        ..PreviewOptions::default()
    };
    assert!(matches!(
        preview_bytes(PreviewKind::Image, &bytes, &pixel_limited),
        Err(PreviewError::LimitExceeded("image pixel cap"))
    ));

    let allocation_limited = PreviewOptions {
        max_image_alloc_bytes: 100,
        ..PreviewOptions::default()
    };
    assert!(matches!(
        preview_bytes(PreviewKind::Image, &bytes, &allocation_limited),
        Err(PreviewError::LimitExceeded("image allocation cap"))
    ));
}

#[test]
fn huge_png_dimensions_are_rejected_from_the_header() {
    let mut bytes = encode(image::ImageFormat::Png, 1, 1);
    bytes[16..20].copy_from_slice(&100_000_u32.to_be_bytes());
    bytes[20..24].copy_from_slice(&100_000_u32.to_be_bytes());
    let checksum = crc32(&bytes[12..29]);
    bytes[29..33].copy_from_slice(&checksum.to_be_bytes());
    assert!(matches!(
        preview_bytes(PreviewKind::Image, &bytes, &PreviewOptions::default()),
        Err(PreviewError::LimitExceeded("image dimension cap"))
    ));
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0_u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

#[test]
fn corrupt_images_and_expired_deadlines_are_errors() {
    assert!(matches!(
        preview_bytes(
            PreviewKind::Image,
            b"\x89PNG\r\n\x1a\nnot really an image",
            &PreviewOptions::default()
        ),
        Err(PreviewError::InvalidData(_)) | Err(PreviewError::UnsupportedFormat(_))
    ));
    let bytes = encode(image::ImageFormat::Png, 4, 4);
    let options = PreviewOptions {
        timeout: Duration::ZERO,
        ..PreviewOptions::default()
    };
    assert!(matches!(
        preview_bytes(PreviewKind::Image, &bytes, &options),
        Err(PreviewError::Timeout)
    ));
}
