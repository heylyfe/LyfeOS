//! Turns the Bloom startup's letters into pixels, for the flower at the
//! first sign-in and for the Bloom picture.

use crate::paint::Canvas;
use design_tokens::ui::bloom::{self, Frame};

/// Every printable ASCII letter as a mask, one byte per pixel.
pub struct Glyphs {
    pub width: usize,
    pub height: usize,
    /// From space to `~`.
    pub masks: Vec<Vec<u8>>,
}

impl Glyphs {
    /// Plain blocks in place of letters, for tests without a font.
    pub fn blocks(height: usize) -> Self {
        let width = height.div_ceil(2);
        Self {
            width,
            height,
            masks: (0..95).map(|i| vec![i * 2; width * height]).collect(),
        }
    }

    /// The largest grid of letters for a screen, as the startup allows it.
    pub fn grid(&self, width: usize, height: usize) -> Frame {
        Frame::new((width / self.width).max(1), (height / self.height).max(1))
    }
}

/// Draws `frame` with its middle at `x`, `y`. Empty cells leave what is there.
pub fn draw(canvas: &mut Canvas, frame: &Frame, glyphs: &Glyphs, x: isize, y: isize) {
    let left = x - (frame.w * glyphs.width / 2) as isize;
    let top = y - (frame.h * glyphs.height / 2) as isize;
    for (n, cell) in frame.cells.iter().enumerate() {
        if cell.ch == ' ' && cell.bg == [0; 3] {
            continue;
        }
        let mask = &glyphs.masks[(cell.ch as usize).clamp(32, 126) - 32];
        let cx = left + (n % frame.w * glyphs.width) as isize;
        let cy = top + (n / frame.w * glyphs.height) as isize;
        for (i, &ink) in mask.iter().enumerate() {
            let (px, py) = (
                cx + (i % glyphs.width) as isize,
                cy + (i / glyphs.width) as isize,
            );
            if px < 0 || py < 0 || px >= canvas.width as isize || py >= canvas.height as isize {
                continue;
            }
            let at = (py as usize * canvas.width + px as usize) * 3;
            let pixel = &mut canvas.pixels[at..at + 3];
            for (k, value) in pixel.iter_mut().enumerate() {
                let behind = if cell.bg == [0; 3] {
                    *value
                } else {
                    cell.bg[k]
                };
                let (behind, ink) = (u32::from(behind), u32::from(ink));
                *value = ((behind * (255 - ink) + u32::from(cell.rgb[k]) * ink) / 255) as u8;
            }
        }
    }
}

/// The open rose on dark, a little low so a lock screen's clock stays clear.
pub fn still(canvas: &mut Canvas, glyphs: &Glyphs) {
    canvas.fade([0x17, 0x17, 0x1B], [0x33, 0x14, 0x2B]);
    let (w, h) = (canvas.width, canvas.height);
    let grid = glyphs.grid(w.min(h * 3 / 2), h * 4 / 5);
    let place = ((w / 2) as isize, (h * 3 / 5) as isize);
    draw(canvas, &bloom::still(&grid), glyphs, place.0, place.1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rose_fits_any_screen() {
        // Wide, turned and tiny.
        for (width, height) in [(640, 360), (270, 480), (32, 18)] {
            let mut canvas = Canvas::new(width, height);
            still(&mut canvas, &Glyphs::blocks((height / 90).max(4)));
            let bare = {
                let mut bare = Canvas::new(width, height);
                bare.fade([0x17, 0x17, 0x1B], [0x33, 0x14, 0x2B]);
                bare.pixels
            };
            assert!(canvas.pixels != bare, "{width}x{height} has no rose");
            // The top stays free for the lock screen's clock.
            let top = width * 3 * (height / 8);
            assert!(canvas.pixels[..top] == bare[..top], "{width}x{height}");
        }
    }
}
