//! The user's own picture on an account's stamp, through Windows' GDI+.
//! Only for files that the user picks, never for anything from a letter.

use design_tokens::ui::win32::wide;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::{Gdi::HDC, GdiPlus as gp};

/// Sharp on the largest stamp at 400% scaling.
const SIZE: i32 = 128;
const LARGEST: u32 = 12_000;
const FORMAT: i32 = 0x0026_200A; // 32 bits with transparency
const PNG: GUID = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
const ORIENTATION: u32 = 0x112;

pub struct Picture(*mut gp::GpBitmap);

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            gp::GdipDisposeImage(self.0.cast());
        }
    }
}

/// Once, before anything else here.
pub fn start() {
    let input = gp::GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    let mut token = 0;
    unsafe {
        gp::GdiplusStartup(&mut token, &input, null_mut());
    }
}

impl Picture {
    pub fn load(path: &Path) -> Option<Self> {
        let path = wide(&path.to_string_lossy());
        let mut bitmap = null_mut();
        let status = unsafe { gp::GdipCreateBitmapFromFile(path.as_ptr(), &mut bitmap) };
        (status == gp::Ok && !bitmap.is_null()).then(|| Self(bitmap))
    }

    fn size(&self) -> (u32, u32) {
        let (mut width, mut height) = (0, 0);
        unsafe {
            gp::GdipGetImageWidth(self.0.cast(), &mut width);
            gp::GdipGetImageHeight(self.0.cast(), &mut height);
        }
        (width, height)
    }

    /// Phones save photos lying on their side, with a note that says so.
    fn turn_upright(&self) {
        unsafe {
            let mut size = 0;
            gp::GdipGetPropertyItemSize(self.0.cast(), ORIENTATION, &mut size);
            let mut buffer = [0_u64; 8];
            if size == 0 || size as usize > size_of_val(&buffer) {
                return;
            }
            let item: *mut gp::PropertyItem = buffer.as_mut_ptr().cast();
            if gp::GdipGetPropertyItem(self.0.cast(), ORIENTATION, size, item) != gp::Ok
                || (*item).length < 2
            {
                return;
            }
            let turn = match *(*item).value.cast::<u16>() {
                3 => 2,
                6 => 1,
                8 => 3,
                _ => return, // Mirrored photos are not worth more code.
            };
            gp::GdipImageRotateFlip(self.0.cast(), turn);
        }
    }

    /// Saves a small square copy, so that the original can be moved or deleted.
    /// A photo fills the square; a logo with a clear background fits inside.
    pub fn save_square(&self, to: &Path) -> Result<(), String> {
        let (width, height) = self.size();
        if width == 0 || height == 0 || width > LARGEST || height > LARGEST {
            return Err("This picture is too large".into());
        }
        self.turn_upright();
        let (width, height) = self.size();
        let mut corner = 0;
        let mut copy = null_mut();
        unsafe {
            gp::GdipBitmapGetPixel(self.0, 0, 0, &mut corner);
            gp::GdipCreateBitmapFromScan0(SIZE, SIZE, 0, FORMAT, null(), &mut copy);
        }
        if copy.is_null() {
            return Err("This picture could not be read".into());
        }
        let copy = Self(copy);
        let clear = corner >> 24 < 255;
        let side = if clear {
            width.max(height)
        } else {
            width.min(height)
        } as i32;
        let from = (
            (width as i32 - side) / 2,
            (height as i32 - side) / 2,
            side,
            side,
        );
        let path = wide(&to.to_string_lossy());
        let mut on = null_mut();
        let done = unsafe {
            gp::GdipGetImageGraphicsContext(copy.0.cast(), &mut on);
            let drawn = self.draw_on(on, (0, 0, SIZE, SIZE), from);
            gp::GdipDeleteGraphics(on);
            drawn && gp::GdipSaveImageToFile(copy.0.cast(), path.as_ptr(), &PNG, null()) == gp::Ok
        };
        done.then_some(())
            .ok_or_else(|| "This picture could not be saved".into())
    }

    pub fn draw(&self, hdc: HDC, to: RECT) {
        let (width, height) = self.size();
        let to = (to.left, to.top, to.right - to.left, to.bottom - to.top);
        let mut on = null_mut();
        unsafe {
            gp::GdipCreateFromHDC(hdc, &mut on);
            self.draw_on(on, to, (0, 0, width as i32, height as i32));
            gp::GdipDeleteGraphics(on);
        }
    }

    unsafe fn draw_on(
        &self,
        on: *mut gp::GpGraphics,
        to: (i32, i32, i32, i32),
        from: (i32, i32, i32, i32),
    ) -> bool {
        gp::GdipSetInterpolationMode(on, gp::InterpolationModeHighQualityBicubic);
        gp::GdipSetPixelOffsetMode(on, gp::PixelOffsetModeHighQuality);
        gp::GdipDrawImageRectRectI(
            on,
            self.0.cast(),
            to.0,
            to.1,
            to.2,
            to.3,
            from.0,
            from.1,
            from.2,
            from.3,
            gp::UnitPixel,
            null(),
            0,
            null_mut(),
        ) == gp::Ok
    }
}
