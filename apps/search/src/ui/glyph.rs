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

use super::win32::mix;

/// An opaque BGRA raster, top-down rows, 4 bytes per pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

impl Raster {
    #[allow(dead_code)] // small value-inspection helpers used by callers/tests
    pub fn len(&self) -> usize {
        self.pixels.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.pixels.is_empty()
    }

    /// BGRA of one pixel (0 when out of bounds).
    #[allow(dead_code)]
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

/// Supersampling grid edge: SS x SS samples per output pixel.
const SS: i32 = 4;

/// Convert a COLORREF (0x00BBGGRR) to BGRA bytes with alpha=255.
#[inline]
fn colorref_to_bgra(color: u32) -> [u8; 4] {
    [
        ((color >> 16) & 0xFF) as u8, // B
        ((color >> 8) & 0xFF) as u8,  // G
        (color & 0xFF) as u8,         // R
        255,                          // A
    ]
}

/// Write one pixel into the raster buffer from a mixed COLORREF.
#[inline]
fn write_pixel(pixels: &mut [u8], index: usize, color: u32) {
    let bgra = colorref_to_bgra(color);
    pixels[index] = bgra[0];
    pixels[index + 1] = bgra[1];
    pixels[index + 2] = bgra[2];
    pixels[index + 3] = bgra[3];
}

/// Distance from point to line segment, squared.
fn dist_sq_to_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-9 {
        let ddx = px - x1;
        let ddy = py - y1;
        return ddx * ddx + ddy * ddy;
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0, 1.0);
    let proj_x = x1 + t * dx;
    let proj_y = y1 + t * dy;
    let ddx = px - proj_x;
    let ddy = py - proj_y;
    ddx * ddx + ddy * ddy
}

/// A crisp magnifier: balanced ring, rounded handle, optical centering.
pub fn magnifier(size: i32, fg: u32, bg: u32) -> Raster {
    let size = size.clamp(8, 256);
    let s = size as f32;

    // Ring geometry: outer radius ~28% of size, stroke ~10.5% (min 1.5px).
    let outer_r = s * 0.28;
    let stroke = (s * 0.105).max(1.5);
    let inner_r = outer_r - stroke;

    // Optical centering: shift the ring toward the upper-left so the handle
    // (which extends to the lower-right) balances the composition.
    let cx = s * 0.5 - s * 0.07;
    let cy = s * 0.5 - s * 0.07;

    // Handle: capsule from the ring's outer edge at 45° toward lower-right.
    let dir = std::f32::consts::FRAC_1_SQRT_2; // cos(45°) == sin(45°)
    let handle_start_x = cx + outer_r * dir;
    let handle_start_y = cy + outer_r * dir;
    let handle_len = s * 0.20;
    let handle_end_x = handle_start_x + handle_len * dir;
    let handle_end_y = handle_start_y + handle_len * dir;
    let handle_radius = stroke * 0.5;
    let handle_radius_sq = handle_radius * handle_radius;

    let inner_r_sq = inner_r * inner_r;
    let outer_r_sq = outer_r * outer_r;

    let total_samples = (SS * SS) as f32;
    let mut pixels = vec![0u8; (size * size * 4) as usize];

    for y in 0..size {
        for x in 0..size {
            let mut inside = 0u32;
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) / SS as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32;

                    // Ring test: point in annulus.
                    let dx = px - cx;
                    let dy = py - cy;
                    let dist_sq = dx * dx + dy * dy;
                    let in_ring = dist_sq >= inner_r_sq && dist_sq <= outer_r_sq;

                    // Handle test: point within capsule radius of segment.
                    let in_handle = !in_ring
                        && dist_sq_to_segment(
                            px,
                            py,
                            handle_start_x,
                            handle_start_y,
                            handle_end_x,
                            handle_end_y,
                        ) <= handle_radius_sq;

                    if in_ring || in_handle {
                        inside += 1;
                    }
                }
            }

            let coverage = inside as f32 / total_samples;
            let color = mix(bg, fg, coverage);
            let index = ((y * size + x) * 4) as usize;
            write_pixel(&mut pixels, index, color);
        }
    }

    Raster {
        width: size,
        height: size,
        pixels,
    }
}

/// A four-point spark/target mark used by the Best match header.
///
/// Astroid curve: |x|^0.5 + |y|^0.5 <= 1 in normalized [-1, 1] coordinates,
/// producing a concave four-point star.
pub fn spark(size: i32, fg: u32, bg: u32) -> Raster {
    let size = size.clamp(8, 256);
    let s = size as f32;
    let half = s * 0.5;
    // Inset slightly so the star tips don't touch the raster edge.
    let scale = half * 0.92;

    let total_samples = (SS * SS) as f32;
    let mut pixels = vec![0u8; (size * size * 4) as usize];

    for y in 0..size {
        for x in 0..size {
            let mut inside = 0u32;
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) / SS as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32;

                    // Normalize to [-1, 1].
                    let nx = (px - half) / scale;
                    let ny = (py - half) / scale;

                    // Astroid: |x|^0.5 + |y|^0.5 <= 1
                    if nx.abs().sqrt() + ny.abs().sqrt() <= 1.0 {
                        inside += 1;
                    }
                }
            }

            let coverage = inside as f32 / total_samples;
            let color = mix(bg, fg, coverage);
            let index = ((y * size + x) * 4) as usize;
            write_pixel(&mut pixels, index, color);
        }
    }

    Raster {
        width: size,
        height: size,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FG_DARK: u32 = 0x0017_171B; // ink (COLORREF: B=0x1B, G=0x17, R=0x17)
    const BG_LIGHT: u32 = 0x00F2_F5F5; // paper (COLORREF: B=0xF5, G=0xF5, R=0xF2)

    #[test]
    fn magnifier_pixel_length_matches_dimensions() {
        for size in [8, 22, 33, 44, 256] {
            let r = magnifier(size, FG_DARK, BG_LIGHT);
            assert_eq!(r.len(), (size * size * 4) as usize, "size={size}");
            assert_eq!(r.width, size);
            assert_eq!(r.height, size);
        }
    }

    #[test]
    fn magnifier_all_alpha_255() {
        let r = magnifier(44, FG_DARK, BG_LIGHT);
        for chunk in r.pixels.chunks_exact(4) {
            assert_eq!(chunk[3], 255, "alpha must be 255");
        }
    }

    #[test]
    fn magnifier_deterministic() {
        let a = magnifier(33, FG_DARK, BG_LIGHT);
        let b = magnifier(33, FG_DARK, BG_LIGHT);
        assert_eq!(a.pixels, b.pixels, "same inputs must produce identical bytes");
    }

    #[test]
    fn magnifier_corners_are_bg() {
        let size = 44;
        let r = magnifier(size, FG_DARK, BG_LIGHT);
        let bg_bgra = colorref_to_bgra(BG_LIGHT);
        // Check all four corners.
        for (x, y) in [
            (0, 0),
            (size - 1, 0),
            (0, size - 1),
            (size - 1, size - 1),
        ] {
            let p = r.pixel(x, y);
            assert_eq!(p, bg_bgra, "corner ({x},{y}) should be bg");
        }
    }

    #[test]
    fn magnifier_ring_center_is_hollow() {
        let size = 44;
        let r = magnifier(size, FG_DARK, BG_LIGHT);
        let bg_bgra = colorref_to_bgra(BG_LIGHT);
        // The optical center of the ring (shifted upper-left from raster center).
        let cx = (size as f32 * 0.5 - size as f32 * 0.07) as i32;
        let cy = (size as f32 * 0.5 - size as f32 * 0.07) as i32;
        let p = r.pixel(cx, cy);
        assert_eq!(p, bg_bgra, "ring center should be bg (hollow)");
    }

    #[test]
    fn magnifier_has_fg_pixels() {
        let r = magnifier(44, FG_DARK, BG_LIGHT);
        let fg_bgra = colorref_to_bgra(FG_DARK);
        let bg_bgra = colorref_to_bgra(BG_LIGHT);
        let mut found_fg = false;
        for chunk in r.pixels.chunks_exact(4) {
            let p = [chunk[0], chunk[1], chunk[2], chunk[3]];
            if p == fg_bgra {
                found_fg = true;
                break;
            }
            // Also accept pixels closer to fg than bg.
            let d_fg = (p[0] as i32 - fg_bgra[0] as i32).abs()
                + (p[1] as i32 - fg_bgra[1] as i32).abs()
                + (p[2] as i32 - fg_bgra[2] as i32).abs();
            let d_bg = (p[0] as i32 - bg_bgra[0] as i32).abs()
                + (p[1] as i32 - bg_bgra[1] as i32).abs()
                + (p[2] as i32 - bg_bgra[2] as i32).abs();
            if d_fg < d_bg {
                found_fg = true;
                break;
            }
        }
        assert!(found_fg, "some pixels should be closer to fg than bg");
    }

    #[test]
    fn magnifier_sizes_differ() {
        let a = magnifier(22, FG_DARK, BG_LIGHT);
        let b = magnifier(33, FG_DARK, BG_LIGHT);
        let c = magnifier(44, FG_DARK, BG_LIGHT);
        assert_ne!(a.pixels, b.pixels, "22px and 33px should differ");
        assert_ne!(b.pixels, c.pixels, "33px and 44px should differ");
        assert_ne!(a.pixels, c.pixels, "22px and 44px should differ");
    }

    #[test]
    fn magnifier_inverted_fg_bg_flips() {
        let size = 44;
        let normal = magnifier(size, FG_DARK, BG_LIGHT);
        let inverted = magnifier(size, BG_LIGHT, FG_DARK);

        // Find a pixel that is pure fg in the normal rendering. In the
        // inverted rendering that same pixel must be pure bg (colors swapped).
        let fg_bgra = colorref_to_bgra(FG_DARK);
        let bg_bgra = colorref_to_bgra(BG_LIGHT);
        let mut checked = 0;
        for y in 0..size {
            for x in 0..size {
                let p_normal = normal.pixel(x, y);
                if p_normal == fg_bgra {
                    let p_inverted = inverted.pixel(x, y);
                    assert_eq!(
                        p_inverted, bg_bgra,
                        "pixel ({x},{y}): inverted fg/bg should swap colors"
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "should find at least one pure fg pixel");
    }

    #[test]
    fn magnifier_no_panic_at_extremes() {
        let _ = magnifier(8, FG_DARK, BG_LIGHT);
        let _ = magnifier(256, FG_DARK, BG_LIGHT);
        let _ = magnifier(0, FG_DARK, BG_LIGHT); // clamps to 8
        let _ = magnifier(-5, FG_DARK, BG_LIGHT); // clamps to 8
        let _ = magnifier(1000, FG_DARK, BG_LIGHT); // clamps to 256
    }

    // --- Spark tests ---

    #[test]
    fn spark_pixel_length_matches_dimensions() {
        for size in [8, 22, 33, 44, 256] {
            let r = spark(size, FG_DARK, BG_LIGHT);
            assert_eq!(r.len(), (size * size * 4) as usize, "size={size}");
        }
    }

    #[test]
    fn spark_all_alpha_255() {
        let r = spark(44, FG_DARK, BG_LIGHT);
        for chunk in r.pixels.chunks_exact(4) {
            assert_eq!(chunk[3], 255);
        }
    }

    #[test]
    fn spark_deterministic() {
        let a = spark(33, FG_DARK, BG_LIGHT);
        let b = spark(33, FG_DARK, BG_LIGHT);
        assert_eq!(a.pixels, b.pixels);
    }

    #[test]
    fn spark_corners_are_bg() {
        let size = 44;
        let r = spark(size, FG_DARK, BG_LIGHT);
        let bg_bgra = colorref_to_bgra(BG_LIGHT);
        for (x, y) in [
            (0, 0),
            (size - 1, 0),
            (0, size - 1),
            (size - 1, size - 1),
        ] {
            assert_eq!(r.pixel(x, y), bg_bgra, "corner ({x},{y})");
        }
    }

    #[test]
    fn spark_center_is_fg() {
        let size = 44;
        let r = spark(size, FG_DARK, BG_LIGHT);
        let center = size / 2;
        let p = r.pixel(center, center);
        let fg_bgra = colorref_to_bgra(FG_DARK);
        // Center of astroid is fully inside, should be pure fg.
        assert_eq!(p, fg_bgra, "spark center should be fg");
    }

    #[test]
    fn spark_has_fg_pixels() {
        let r = spark(44, FG_DARK, BG_LIGHT);
        let fg_bgra = colorref_to_bgra(FG_DARK);
        let mut found = false;
        for chunk in r.pixels.chunks_exact(4) {
            if [chunk[0], chunk[1], chunk[2], chunk[3]] == fg_bgra {
                found = true;
                break;
            }
        }
        assert!(found, "spark should have pure fg pixels");
    }

    #[test]
    fn spark_sizes_differ() {
        let a = spark(22, FG_DARK, BG_LIGHT);
        let b = spark(33, FG_DARK, BG_LIGHT);
        let c = spark(44, FG_DARK, BG_LIGHT);
        assert_ne!(a.pixels, b.pixels);
        assert_ne!(b.pixels, c.pixels);
    }

    #[test]
    fn spark_no_panic_at_extremes() {
        let _ = spark(8, FG_DARK, BG_LIGHT);
        let _ = spark(256, FG_DARK, BG_LIGHT);
        let _ = spark(0, FG_DARK, BG_LIGHT);
        let _ = spark(1000, FG_DARK, BG_LIGHT);
    }
}
