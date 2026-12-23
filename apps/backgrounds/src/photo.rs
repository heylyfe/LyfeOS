//! Reads a photo with Windows' own decoder, cropped the way Windows' "Fill"
//! crops a wallpaper.
#![allow(unsafe_code)]

use std::path::Path;
use windows::core::{Result, HSTRING};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging as wic;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

/// `width` by `height` pixels of `0x00RRGGBB`, top row first.
pub fn read(path: &Path, width: u32, height: u32) -> Result<Vec<u32>> {
    let mut bytes = vec![0u8; (width * height * 4) as usize];
    unsafe {
        let factory: wic::IWICImagingFactory =
            CoCreateInstance(&wic::CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let photo = factory
            .CreateDecoderFromFilename(
                &HSTRING::from(path),
                None,
                GENERIC_READ,
                wic::WICDecodeMetadataCacheOnDemand,
            )?
            .GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        photo.GetSize(&mut w, &mut h)?;
        // The smallest size that still covers everything.
        let scale = f64::max(
            f64::from(width) / f64::from(w),
            f64::from(height) / f64::from(h),
        );
        let fit = |size: u32, least: u32| ((f64::from(size) * scale).round() as u32).max(least);
        let (w, h) = (fit(w, width), fit(h, height));
        let small = factory.CreateBitmapScaler()?;
        small.Initialize(&photo, w, h, wic::WICBitmapInterpolationModeFant)?;
        let colors = factory.CreateFormatConverter()?;
        colors.Initialize(
            &small,
            &wic::GUID_WICPixelFormat32bppBGR,
            wic::WICBitmapDitherTypeNone,
            None,
            0.0,
            wic::WICBitmapPaletteTypeCustom,
        )?;
        let middle = wic::WICRect {
            X: ((w - width) / 2) as i32,
            Y: ((h - height) / 2) as i32,
            Width: width as i32,
            Height: height as i32,
        };
        colors.CopyPixels(&middle, width * 4, &mut bytes)?;
    }
    let pixels = bytes.chunks_exact(4);
    Ok(pixels
        .map(|p| u32::from_be_bytes([0, p[2], p[1], p[0]]))
        .collect())
}
