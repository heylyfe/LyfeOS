//! Procedural, antialiased glyph rasters for the launcher chrome.
//!
//! Everything is computed in Rust at pixel level (supersampled coverage),
//! returned as an opaque BGRA top-down raster and cached by the caller. No
//! image assets, no GDI+ and no continuous rendering: a glyph is generated
//! once per size/color combination and then blitted.
//!
//! Contract for the implementations:
//! - `size` is the square edge in pixels (clamped to a sane minimum);
//! - `fg`/`bg` are Win32 `COLORREF` values (0x00BBGGRR);
//! - output pixels are BGRA, fully opaque, alpha = 255;
//! - drawing is deterministic (same inputs -> identical bytes);
//! - coverage is supersampled (at least 4x4 samples per pixel) so edges are
//!   smooth at 100/150/200% DPI sizes.

/// An opaque BGRA raster, top-down rows, 4 bytes per pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

impl Raster {
    pub fn len(&self) -> usize {
        self.pixels.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pixels.is_empty()
    }

    /// BGRA of one pixel (0 when out of bounds).
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return [0, 0, 0, 0];
        }
        let index = ((y * self.width + x) * 4) as usize;
        [
            self.pixels[index],
            self.pixels[index + 1],
            self.pixels[index + 2],
            self.pixels[index + 3],
        ]
    }
}

/// A crisp magnifier: balanced ring, rounded handle, optical centering.
pub fn magnifier(size: i32, fg: u32, bg: u32) -> Raster {
    let _ = (size, fg, bg);
    todo!("Worker A implements the antialiased magnifier raster")
}

/// A four-point spark/target mark used by the Best match header.
pub fn spark(size: i32, fg: u32, bg: u32) -> Raster {
    let _ = (size, fg, bg);
    todo!("Worker A implements the antialiased spark raster")
}
