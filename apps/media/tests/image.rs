mod common;

use common::encoded_image;
use image::ImageFormat;
use media::{decode_bytes, ImageKind};

#[test]
fn decodes_every_enabled_format_from_generated_bytes() {
    for (format, expected) in [
        (ImageFormat::Png, ImageKind::Png),
        (ImageFormat::Jpeg, ImageKind::Jpeg),
        (ImageFormat::WebP, ImageKind::WebP),
        (ImageFormat::Gif, ImageKind::Gif),
        (ImageFormat::Bmp, ImageKind::Bmp),
    ] {
        let decoded = decode_bytes(&encoded_image(format, 3, 2)).expect("decode generated image");
        assert_eq!(decoded.kind(), expected);
        assert_eq!((decoded.width(), decoded.height()), (3, 2));
        assert_eq!(decoded.pixels().as_raw().len(), 3 * 2 * 4);
    }
}

#[test]
fn rejects_invalid_and_empty_inputs() {
    assert!(decode_bytes(&[]).is_err());
    assert!(decode_bytes(b"not an image").is_err());
}

#[test]
fn applies_exif_orientation_and_exposes_metadata() {
    let jpeg = encoded_image(ImageFormat::Jpeg, 3, 2);
    let oriented = insert_orientation(&jpeg, 6);
    let decoded = decode_bytes(&oriented).expect("decode oriented JPEG");
    assert_eq!((decoded.width(), decoded.height()), (2, 3));
    assert_eq!(decoded.metadata().orientation, Some(6));
    assert!(decoded
        .metadata()
        .fields
        .iter()
        .any(|field| field.tag == "Orientation"));
    assert!(decoded.display_text().contains("Orientation: 6"));
}

#[test]
fn rotation_changes_pixels_without_changing_metadata() {
    let decoded = decode_bytes(&encoded_image(ImageFormat::Png, 3, 2)).expect("decode PNG");
    let rotated = decoded.rotated(1);
    assert_eq!((rotated.width(), rotated.height()), (2, 3));
    assert_eq!(rotated.metadata(), decoded.metadata());
    assert_eq!(decoded.rotated(4).pixels(), decoded.pixels());
}

#[test]
fn animated_gif_decodes_only_its_first_frame() {
    let decoded = decode_bytes(&animated_gif()).expect("decode animated GIF");
    assert_eq!((decoded.width(), decoded.height()), (1, 1));
    assert_eq!(decoded.pixels().get_pixel(0, 0).0, [255, 0, 0, 255]);
}

#[test]
fn dimension_limits_are_enforced_before_decoding() {
    let mut png = encoded_image(ImageFormat::Png, 1, 1);
    png[16..20].copy_from_slice(&20_000_u32.to_be_bytes());
    assert!(decode_bytes(&png).is_err());
}

fn animated_gif() -> Vec<u8> {
    fn lzw_pixel(pixel: u8) -> Vec<u8> {
        let codes = [4_u32, u32::from(pixel), 4, 5];
        let mut packed = Vec::new();
        let mut buffer = 0_u32;
        let mut bits = 0_u32;
        for code in codes {
            buffer |= code << bits;
            bits += 3;
            while bits >= 8 {
                packed.push(buffer as u8);
                buffer >>= 8;
                bits -= 8;
            }
        }
        if bits > 0 {
            packed.push(buffer as u8);
        }
        packed
    }

    fn frame(output: &mut Vec<u8>, pixel: u8) {
        output.extend_from_slice(&[0x21, 0xf9, 0x04, 0x00, 0x0a, 0x00, 0x00, 0x00]);
        output.extend_from_slice(&[0x2c, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00]);
        let data = lzw_pixel(pixel);
        output.extend_from_slice(&[0x02, u8::try_from(data.len()).expect("tiny LZW payload")]);
        output.extend_from_slice(&data);
        output.push(0x00);
    }

    let mut gif = b"GIF89a\x01\x00\x01\x00\x80\x00\x00".to_vec();
    gif.extend_from_slice(&[255, 0, 0, 0, 0, 255]);
    frame(&mut gif, 0);
    frame(&mut gif, 1);
    gif.push(0x3b);
    gif
}

fn insert_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    assert_eq!(&jpeg[..2], &[0xff, 0xd8]);
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42_u16.to_le_bytes());
    tiff.extend_from_slice(&8_u32.to_le_bytes());
    tiff.extend_from_slice(&1_u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112_u16.to_le_bytes());
    tiff.extend_from_slice(&3_u16.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&orientation.to_le_bytes());
    tiff.extend_from_slice(&0_u16.to_le_bytes());
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend_from_slice(&tiff);
    let length = u16::try_from(payload.len() + 2).expect("small EXIF segment");
    let mut output = jpeg[..2].to_vec();
    output.extend_from_slice(&[0xff, 0xe1]);
    output.extend_from_slice(&length.to_be_bytes());
    output.extend_from_slice(&payload);
    output.extend_from_slice(&jpeg[2..]);
    output
}
