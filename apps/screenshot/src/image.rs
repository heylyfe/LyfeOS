use crate::geometry::Rect;
use std::error::Error;
use std::fmt;
use std::io::Cursor;
use std::sync::Arc;

pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_PAYLOAD_BYTES: usize = MAX_FRAME_BYTES * 3 + 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    width: u32,
    height: u32,
    stride: usize,
    pixels: Arc<[u8]>,
}

impl Frame {
    pub fn new(
        width: u32,
        height: u32,
        stride: usize,
        pixels: Vec<u8>,
    ) -> Result<Self, ImageError> {
        validate_dimensions(width, height, stride, pixels.len())?;
        Ok(Self {
            width,
            height,
            stride,
            pixels: pixels.into(),
        })
    }

    pub fn packed_bgra(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, ImageError> {
        let stride = row_stride(width)?;
        Self::new(width, height, stride, pixels)
    }

    pub fn opaque_bgra(
        width: u32,
        height: u32,
        stride: usize,
        mut pixels: Vec<u8>,
    ) -> Result<Self, ImageError> {
        validate_dimensions(width, height, stride, pixels.len())?;
        for y in 0..height as usize {
            for x in 0..width as usize {
                pixels[y * stride + x * 4 + 3] = 255;
            }
        }
        Self::new(width, height, stride, pixels)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn stride(&self) -> usize {
        self.stride
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn byte_len(&self) -> usize {
        self.pixels.len()
    }

    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = y as usize * self.stride + x as usize * 4;
        self.pixels[index..index + 4].try_into().ok()
    }

    pub fn crop(&self, area: Rect) -> Result<Self, ImageError> {
        if area.left < 0
            || area.top < 0
            || area.right < area.left
            || area.bottom < area.top
            || area.right > self.width as i32
            || area.bottom > self.height as i32
            || area.is_empty()
        {
            return Err(ImageError::InvalidCrop);
        }
        let width = area.width() as u32;
        let height = area.height() as u32;
        let output_stride = row_stride(width)?;
        let mut output = vec![0; output_stride * height as usize];
        for y in 0..height as usize {
            let source = (area.top as usize + y) * self.stride + area.left as usize * 4;
            let target = y * output_stride;
            output[target..target + width as usize * 4]
                .copy_from_slice(&self.pixels[source..source + width as usize * 4]);
        }
        Self::packed_bgra(width, height, output)
    }

    pub fn to_rgba(&self) -> Vec<u8> {
        let mut rgba = vec![0; self.width as usize * self.height as usize * 4];
        for y in 0..self.height as usize {
            for x in 0..self.width as usize {
                let source = y * self.stride + x * 4;
                let target = (y * self.width as usize + x) * 4;
                rgba[target] = self.pixels[source + 2];
                rgba[target + 1] = self.pixels[source + 1];
                rgba[target + 2] = self.pixels[source];
                rgba[target + 3] = self.pixels[source + 3];
            }
        }
        rgba
    }

    pub fn to_packed_bgra(&self) -> Vec<u8> {
        let row_bytes = self.width as usize * 4;
        let mut packed = vec![0; row_bytes * self.height as usize];
        for y in 0..self.height as usize {
            let source = y * self.stride;
            let target = y * row_bytes;
            packed[target..target + row_bytes]
                .copy_from_slice(&self.pixels[source..source + row_bytes]);
        }
        packed
    }

    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Self, ImageError> {
        let stride = row_stride(width)?;
        let expected = stride
            .checked_mul(height as usize)
            .ok_or(ImageError::DimensionsOverflow)?;
        let rgba_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(ImageError::DimensionsOverflow)?;
        if rgba.len() != rgba_len {
            return Err(ImageError::InvalidBuffer);
        }
        validate_dimensions(width, height, stride, expected)?;
        let mut bgra = vec![0; expected];
        for y in 0..height as usize {
            for x in 0..width as usize {
                let source = (y * width as usize + x) * 4;
                let target = y * stride + x * 4;
                bgra[target] = rgba[source + 2];
                bgra[target + 1] = rgba[source + 1];
                bgra[target + 2] = rgba[source];
                bgra[target + 3] = rgba[source + 3];
            }
        }
        Self::new(width, height, stride, bgra)
    }

    pub fn thumbnail(&self, maximum: u32) -> Result<Self, ImageError> {
        if maximum == 0 {
            return Err(ImageError::InvalidDimensions);
        }
        let scale = self.width.max(self.height).div_ceil(maximum).max(1);
        let width = self.width.div_ceil(scale).max(1);
        let height = self.height.div_ceil(scale).max(1);
        let mut pixels = vec![0; width as usize * height as usize * 4];
        for y in 0..height {
            for x in 0..width {
                let source = self
                    .pixel(
                        (x * scale).min(self.width - 1),
                        (y * scale).min(self.height - 1),
                    )
                    .ok_or(ImageError::InvalidDimensions)?;
                let target = (y as usize * width as usize + x as usize) * 4;
                pixels[target..target + 4].copy_from_slice(&source);
            }
        }
        Self::packed_bgra(width, height, pixels)
    }

    pub fn encode_png(&self) -> Result<Vec<u8>, ImageError> {
        encode_png_rgba(self.width, self.height, &self.to_rgba())
    }
}

#[derive(Clone, Debug)]
pub struct ClipboardPayload {
    dib: Arc<[u8]>,
    dibv5: Arc<[u8]>,
    frame: Frame,
}

impl ClipboardPayload {
    pub fn new(frame: Frame) -> Result<Self, ImageError> {
        let dib = build_dib(&frame, false)?;
        let dibv5 = build_dib(&frame, true)?;
        let payload = Self {
            dib: dib.into(),
            dibv5: dibv5.into(),
            frame,
        };
        if payload.byte_len() > MAX_PAYLOAD_BYTES {
            return Err(ImageError::TooLarge);
        }
        Ok(payload)
    }

    pub fn dib(&self) -> &[u8] {
        &self.dib
    }

    pub fn dibv5(&self) -> &[u8] {
        &self.dibv5
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn byte_len(&self) -> usize {
        self.dib.len() + self.dibv5.len() + self.frame.byte_len()
    }

    pub fn render_png(&self) -> Result<Vec<u8>, ImageError> {
        self.frame.encode_png()
    }

    pub fn render_thumbnail_png(&self, maximum: u32) -> Result<Vec<u8>, ImageError> {
        self.frame.thumbnail(maximum)?.encode_png()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageError {
    InvalidDimensions,
    DimensionsOverflow,
    InvalidBuffer,
    InvalidStride,
    InvalidCrop,
    InvalidDib(&'static str),
    TooLarge,
    Png(String),
    PngDecode(String),
}

impl fmt::Display for ImageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidDimensions => "image dimensions must be non-zero and fit in 32 bits",
            Self::DimensionsOverflow => "image dimensions overflow the address space",
            Self::InvalidBuffer => "image buffer length does not match its dimensions",
            Self::InvalidStride => "image stride is smaller than one BGRA row",
            Self::InvalidCrop => "crop rectangle is outside the frame or empty",
            Self::InvalidDib(message) => return write!(formatter, "invalid DIB: {message}"),
            Self::TooLarge => "image exceeds the bounded capture memory budget",
            Self::Png(message) => return write!(formatter, "PNG encoding failed: {message}"),
            Self::PngDecode(message) => return write!(formatter, "PNG decoding failed: {message}"),
        };
        formatter.write_str(message)
    }
}

impl Error for ImageError {}

pub fn build_dib(frame: &Frame, version5: bool) -> Result<Vec<u8>, ImageError> {
    let width = i32::try_from(frame.width).map_err(|_| ImageError::InvalidDimensions)?;
    let height = i32::try_from(frame.height).map_err(|_| ImageError::InvalidDimensions)?;
    let image_bytes = (frame.width as usize)
        .checked_mul(frame.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(ImageError::DimensionsOverflow)?;
    let image_bytes_u32 = u32::try_from(image_bytes).map_err(|_| ImageError::TooLarge)?;
    let header_size = if version5 { 124 } else { 40 };
    let mut bytes = vec![0; header_size + image_bytes];
    put_u32(&mut bytes, 0, header_size as u32);
    put_i32(&mut bytes, 4, width);
    put_i32(&mut bytes, 8, height);
    put_u16(&mut bytes, 12, 1);
    put_u16(&mut bytes, 14, 32);
    put_u32(&mut bytes, 16, 0);
    put_u32(&mut bytes, 20, image_bytes_u32);
    if version5 {
        put_u32(&mut bytes, 40, 0x00ff_0000);
        put_u32(&mut bytes, 44, 0x0000_ff00);
        put_u32(&mut bytes, 48, 0x0000_00ff);
        put_u32(&mut bytes, 52, 0xff00_0000);
        put_u32(&mut bytes, 56, 0x7352_4742);
        put_u32(&mut bytes, 108, 4);
    }
    for y in 0..frame.height as usize {
        let source = (frame.height as usize - 1 - y) * frame.stride;
        let target = header_size + y * frame.width as usize * 4;
        bytes[target..target + frame.width as usize * 4]
            .copy_from_slice(&frame.pixels()[source..source + frame.width as usize * 4]);
    }
    Ok(bytes)
}

pub fn decode_dib(bytes: &[u8]) -> Result<Frame, ImageError> {
    let header_size = read_u32(bytes, 0)? as usize;
    if header_size < 40 || header_size > bytes.len() {
        return Err(ImageError::InvalidDib("unsupported header size"));
    }
    let width = read_i32(bytes, 4)?;
    let raw_height = read_i32(bytes, 8)?;
    if width <= 0 || raw_height == 0 || raw_height == i32::MIN {
        return Err(ImageError::InvalidDib("invalid dimensions"));
    }
    if read_u16(bytes, 12)? != 1 || read_u16(bytes, 14)? != 32 || read_u32(bytes, 16)? != 0 {
        return Err(ImageError::InvalidDib(
            "only packed 32-bit BI_RGB is supported",
        ));
    }
    let width = width as u32;
    let height = raw_height.unsigned_abs();
    let stride = row_stride(width)?;
    let pixel_bytes = stride
        .checked_mul(height as usize)
        .ok_or(ImageError::DimensionsOverflow)?;
    if pixel_bytes > MAX_FRAME_BYTES {
        return Err(ImageError::TooLarge);
    }
    let pixel_offset = header_size
        .checked_add(pixel_bytes)
        .ok_or(ImageError::DimensionsOverflow)?;
    if bytes.len() < pixel_offset {
        return Err(ImageError::InvalidDib("pixel data is truncated"));
    }
    let mut pixels = vec![0; pixel_bytes];
    for y in 0..height as usize {
        let source_y = if raw_height > 0 {
            height as usize - 1 - y
        } else {
            y
        };
        let source = header_size + source_y * stride;
        let target = y * stride;
        pixels[target..target + stride].copy_from_slice(&bytes[source..source + stride]);
    }
    Frame::new(width, height, stride, pixels)
}

pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, ImageError> {
    validate_dimensions(width, height, row_stride(width)?, rgba.len())?;
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|error| ImageError::Png(error.to_string()))?;
        writer
            .write_image_data(rgba)
            .map_err(|error| ImageError::Png(error.to_string()))?;
    }
    Ok(bytes)
}

pub fn decode_png(bytes: &[u8]) -> Result<Frame, ImageError> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder
        .read_info()
        .map_err(|error| ImageError::PngDecode(error.to_string()))?;
    let output_size = reader
        .output_buffer_size()
        .ok_or_else(|| ImageError::PngDecode("missing output buffer size".to_owned()))?;
    if output_size > MAX_FRAME_BYTES {
        return Err(ImageError::TooLarge);
    }
    let mut buffer = vec![0; output_size];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| ImageError::PngDecode(error.to_string()))?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(ImageError::PngDecode(
            "only 8-bit RGBA PNG images are supported".to_owned(),
        ));
    }
    let expected = (info.width as usize)
        .checked_mul(info.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(ImageError::DimensionsOverflow)?;
    if expected > MAX_FRAME_BYTES {
        return Err(ImageError::TooLarge);
    }
    if info.buffer_size() != expected || expected > buffer.len() {
        return Err(ImageError::InvalidBuffer);
    }
    Frame::from_rgba(info.width, info.height, &buffer[..expected])
}

fn validate_dimensions(
    width: u32,
    height: u32,
    stride: usize,
    buffer_len: usize,
) -> Result<(), ImageError> {
    if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
        return Err(ImageError::InvalidDimensions);
    }
    let minimum_stride = row_stride(width)?;
    if stride < minimum_stride {
        return Err(ImageError::InvalidStride);
    }
    let expected = stride
        .checked_mul(height as usize)
        .ok_or(ImageError::DimensionsOverflow)?;
    if expected != buffer_len {
        return Err(ImageError::InvalidBuffer);
    }
    if expected > MAX_FRAME_BYTES {
        return Err(ImageError::TooLarge);
    }
    Ok(())
}

fn row_stride(width: u32) -> Result<usize, ImageError> {
    (width as usize)
        .checked_mul(4)
        .ok_or(ImageError::DimensionsOverflow)
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, ImageError> {
    let value = bytes
        .get(offset..offset + 2)
        .ok_or(ImageError::InvalidDib("truncated header"))?;
    Ok(u16::from_le_bytes(
        value.try_into().expect("two-byte slice"),
    ))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, ImageError> {
    let value = bytes
        .get(offset..offset + 4)
        .ok_or(ImageError::InvalidDib("truncated header"))?;
    Ok(u32::from_le_bytes(
        value.try_into().expect("four-byte slice"),
    ))
}

fn read_i32(bytes: &[u8], offset: usize) -> Result<i32, ImageError> {
    Ok(read_u32(bytes, offset)? as i32)
}

fn put_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_i32(bytes: &mut [u8], offset: usize, value: i32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
