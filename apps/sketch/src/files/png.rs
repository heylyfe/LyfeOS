use super::FileError;
use crate::canvas::MAX_CANVAS_DIMENSION;
use crate::Canvas;
use std::io::{BufReader, Cursor};

pub fn decode_png(bytes: &[u8]) -> Result<Canvas, FileError> {
    let mut decoder = png::Decoder::new(BufReader::new(Cursor::new(bytes)));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info()?;
    let (width, height) = reader.info().size();
    validate_dimensions(width, height)?;
    let output_size = reader
        .output_buffer_size()
        .ok_or_else(|| FileError("PNG output size overflows the address space".to_owned()))?;
    if output_size > width as usize * height as usize * 4 {
        return Err(FileError("PNG output exceeds its RGBA bounds".to_owned()));
    }
    let mut buffer = vec![0; output_size];
    let info = reader.next_frame(&mut buffer)?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err(FileError(
            "PNG did not normalize to 8-bit channels".to_owned(),
        ));
    }
    let buffer = &buffer[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => buffer.to_vec(),
        png::ColorType::Rgb => buffer
            .chunks_exact(3)
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255])
            .collect(),
        png::ColorType::Grayscale => buffer
            .iter()
            .flat_map(|value| [*value, *value, *value, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buffer
            .chunks_exact(2)
            .flat_map(|pixel| [pixel[0], pixel[0], pixel[0], pixel[1]])
            .collect(),
        png::ColorType::Indexed => {
            return Err(FileError("indexed PNG was not expanded".to_owned()))
        }
    };
    if rgba.len() != width as usize * height as usize * 4 {
        return Err(FileError(
            "decoded PNG buffer has an invalid length".to_owned(),
        ));
    }
    Canvas::from_straight_rgba(width, height, &rgba).map_err(FileError)
}

pub fn encode_png(canvas: &Canvas) -> Result<Vec<u8>, FileError> {
    validate_dimensions(canvas.width(), canvas.height())?;
    let rgba = canvas.to_straight_rgba();
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, canvas.width(), canvas.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&rgba)?;
        writer.finish()?;
    }
    Ok(bytes)
}

fn validate_dimensions(width: u32, height: u32) -> Result<(), FileError> {
    if width == 0 || height == 0 || width > MAX_CANVAS_DIMENSION || height > MAX_CANVAS_DIMENSION {
        return Err(FileError(
            "PNG dimensions must be between 1 and 8192 pixels".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

    #[test]
    fn png_export_and_decode_preserve_straight_pixels() {
        let mut canvas = Canvas::new(2, 1);
        canvas.set_pixel(0, 0, Color::rgba(200, 100, 50, 128).premultiplied());
        canvas.set_pixel(1, 0, Color::rgb(1, 2, 3).premultiplied());
        let encoded = encode_png(&canvas).unwrap();
        assert!(encoded.starts_with(b"\x89PNG\r\n\x1a\n"));
        let decoded = decode_png(&encoded).unwrap();
        assert!(
            Color::from_premultiplied(decoded.pixel(0, 0)).distance(Color::rgba(200, 100, 50, 128))
                <= 3.0
        );
        assert_eq!(decoded.pixel(1, 0), [1, 2, 3, 255]);
    }

    #[test]
    fn invalid_dimensions_are_rejected_before_allocation() {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 8193, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&vec![0; 8193 * 4]).unwrap();
            writer.finish().unwrap();
        }
        assert!(decode_png(&bytes).is_err());
    }
}
