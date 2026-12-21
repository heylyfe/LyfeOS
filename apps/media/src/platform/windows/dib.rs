#![allow(unsafe_code)]

use crate::{BackendError, DecodedImage, Theme};
use std::mem::size_of;
use windows::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, BI_RGB};

pub struct Dib {
    pub info: BITMAPINFO,
    pub pixels: Vec<u8>,
    pub width: i32,
    pub height: i32,
}

impl Dib {
    pub fn from_image(image: &DecodedImage, theme: Theme) -> Result<Self, BackendError> {
        Self::from_rgba(
            image.width(),
            image.height(),
            image.pixels().as_raw(),
            theme,
        )
    }

    pub fn from_rgba(
        width: u32,
        height: u32,
        source: &[u8],
        theme: Theme,
    ) -> Result<Self, BackendError> {
        let width = i32::try_from(width)
            .map_err(|_| BackendError::new("image width exceeds Win32 limits"))?;
        let height = i32::try_from(height)
            .map_err(|_| BackendError::new("image height exceeds Win32 limits"))?;
        let expected = width as usize * height as usize * 4;
        if width <= 0 || height <= 0 || source.len() != expected {
            return Err(BackendError::new(
                "invalid RGBA dimensions or buffer length",
            ));
        }
        let mut pixels = vec![0_u8; source.len()];
        for (target, source) in pixels.chunks_exact_mut(4).zip(source.chunks_exact(4)) {
            let alpha = u32::from(source[3]);
            let blend = |channel: u8, background: u8| {
                ((u32::from(channel) * alpha + u32::from(background) * (255 - alpha)) / 255) as u8
            };
            target[0] = blend(source[2], theme.background.b);
            target[1] = blend(source[1], theme.background.g);
            target[2] = blend(source[0], theme.background.r);
            target[3] = 255;
        }
        let row_bytes = width as usize * 4;
        for row in 0..height as usize / 2 {
            let opposite = height as usize - 1 - row;
            for byte in 0..row_bytes {
                pixels.swap(row * row_bytes + byte, opposite * row_bytes + byte);
            }
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB.0;
        info.bmiHeader.biSizeImage = pixels.len() as u32;
        Ok(Self {
            info,
            pixels,
            width,
            height,
        })
    }

    pub fn clipboard_bytes(&self) -> Vec<u8> {
        let header = unsafe {
            std::slice::from_raw_parts(
                (&self.info.bmiHeader as *const BITMAPINFOHEADER).cast::<u8>(),
                size_of::<BITMAPINFOHEADER>(),
            )
        };
        let mut bytes = Vec::with_capacity(header.len() + self.pixels.len());
        bytes.extend_from_slice(header);
        bytes.extend_from_slice(&self.pixels);
        bytes
    }
}
