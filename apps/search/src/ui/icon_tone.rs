//! Icon tone classification and contrast wells.
//!
//! Some shell icons are monochrome light (for dark surfaces) or monochrome
//! dark (for light surfaces). Drawing them directly on the opposite surface
//! makes them disappear. This module classifies an icon's bitmap and, only
//! when needed, chooses a small contrasting well behind it. Most icons are
//! neutral and get no well, so the clean icon-only look is preserved.
//!
//! Pure functions over BGRA pixels: no GDI, no Win32, fully unit-testable.

use super::win32::mix;

/// Overall lightness of an icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    Light,
    Dark,
    #[default]
    Neutral,
}

/// Rec. 601 luma coefficients.
const LUMA_R: f32 = 0.299;
const LUMA_G: f32 = 0.587;
const LUMA_B: f32 = 0.114;

/// Alpha threshold above which a pixel counts as opaque enough to classify.
const ALPHA_MIN: u8 = 64;

/// Average luminance at or above which an icon reads as light.
const LIGHT_THRESHOLD: f32 = 175.0;

/// Average luminance at or below which an icon reads as dark.
const DARK_THRESHOLD: f32 = 70.0;

/// Classify top-down BGRA pixels (`width * height * 4` bytes).
///
/// Average the luminance (Rec. 601) of pixels whose alpha is > 64:
/// - `Light` when the average is >= 175 (a white monochrome icon),
/// - `Dark` when the average is <= 70 (a near-black icon),
/// - `Neutral` otherwise, or when there is no opaque pixel.
///
/// Trailing bytes that do not form a complete 4-byte pixel are ignored.
pub fn classify(bgra: &[u8]) -> Tone {
    let mut sum: f32 = 0.0;
    let mut count: u32 = 0;

    // Process only complete 4-byte pixels; ignore trailing partial bytes.
    for chunk in bgra.chunks_exact(4) {
        let b = chunk[0] as f32;
        let g = chunk[1] as f32;
        let r = chunk[2] as f32;
        let a = chunk[3];

        if a > ALPHA_MIN {
            sum += LUMA_R * r + LUMA_G * g + LUMA_B * b;
            count += 1;
        }
    }

    if count == 0 {
        return Tone::Neutral;
    }

    let avg = sum / count as f32;
    if avg >= LIGHT_THRESHOLD {
        Tone::Light
    } else if avg <= DARK_THRESHOLD {
        Tone::Dark
    } else {
        Tone::Neutral
    }
}

/// A contrasting well color for an icon of this tone on the current surface,
/// or `None` when the icon already reads fine (the common case).
///
/// `text`, `bg` and `surface_alt` are Win32 COLORREF design tokens; the result
/// is a COLORREF too. A light icon on a light theme needs a dark well and a
/// dark icon on a dark theme needs a light one; everything else returns None.
///
/// The well is kept subtle: it is a blend of the theme's own text and
/// background tokens, never pure black or pure white.
pub fn well(tone: Tone, dark_theme: bool, text: u32, bg: u32, surface_alt: u32) -> Option<u32> {
    let _ = surface_alt; // reserved for future well variants
    match (tone, dark_theme) {
        // Light icon on a light surface: put a dark well behind it.
        // Blend mostly text (dark) with a touch of bg to soften it.
        (Tone::Light, false) => Some(mix(text, bg, 0.18)),
        // Dark icon on a dark surface: put a light well behind it.
        // Blend mostly text (light in dark theme) with a touch of bg.
        (Tone::Dark, true) => Some(mix(bg, text, 0.82)),
        // Light icon on dark theme, dark icon on light theme, or neutral
        // icon on any theme: the icon already contrasts, no well needed.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::win32::rgb;

    /// Build a solid-color BGRA buffer of `pixels` pixels.
    fn solid_bgra(b: u8, g: u8, r: u8, a: u8, pixels: usize) -> Vec<u8> {
        let mut buf = Vec::with_capacity(pixels * 4);
        for _ in 0..pixels {
            buf.extend_from_slice(&[b, g, r, a]);
        }
        buf
    }

    // --- classify: basic tones ---

    #[test]
    fn all_white_opaque_is_light() {
        // BGRA: B=255, G=255, R=255, A=255 -> luminance 255
        let buf = solid_bgra(255, 255, 255, 255, 16);
        assert_eq!(classify(&buf), Tone::Light);
    }

    #[test]
    fn all_black_opaque_is_dark() {
        // BGRA: B=0, G=0, R=0, A=255 -> luminance 0
        let buf = solid_bgra(0, 0, 0, 255, 16);
        assert_eq!(classify(&buf), Tone::Dark);
    }

    #[test]
    fn mid_gray_is_neutral() {
        // BGRA: B=128, G=128, R=128, A=255 -> luminance 128
        let buf = solid_bgra(128, 128, 128, 255, 16);
        assert_eq!(classify(&buf), Tone::Neutral);
    }

    #[test]
    fn fully_transparent_is_neutral() {
        // Alpha = 0 on every pixel: no opaque pixels to average.
        let buf = solid_bgra(255, 255, 255, 0, 16);
        assert_eq!(classify(&buf), Tone::Neutral);
    }

    #[test]
    fn empty_slice_is_neutral() {
        assert_eq!(classify(&[]), Tone::Neutral);
    }

    #[test]
    fn short_slice_is_neutral() {
        // Fewer than 4 bytes: not even one complete pixel.
        assert_eq!(classify(&[255, 255, 255]), Tone::Neutral);
        assert_eq!(classify(&[0]), Tone::Neutral);
        assert_eq!(classify(&[0, 0]), Tone::Neutral);
    }

    // --- classify: alpha handling ---

    #[test]
    fn alpha_at_or_below_64_is_ignored() {
        // Alpha = 64 is not > 64, so these pixels are skipped.
        // White color but transparent enough to ignore -> Neutral.
        let buf = solid_bgra(255, 255, 255, 64, 8);
        assert_eq!(classify(&buf), Tone::Neutral);
    }

    #[test]
    fn alpha_above_64_is_counted() {
        // Alpha = 65 is > 64, so these white pixels count -> Light.
        let buf = solid_bgra(255, 255, 255, 65, 8);
        assert_eq!(classify(&buf), Tone::Light);
    }

    #[test]
    fn mixed_pixels_with_alpha_zero_ignored() {
        // Half the pixels are opaque black, half are fully transparent white.
        // Only the opaque black pixels count -> Dark.
        let mut buf = Vec::new();
        for _ in 0..8 {
            buf.extend_from_slice(&[0, 0, 0, 255]); // opaque black
            buf.extend_from_slice(&[255, 255, 255, 0]); // transparent white (ignored)
        }
        assert_eq!(classify(&buf), Tone::Dark);
    }

    #[test]
    fn mixed_light_and_dark_averages_to_neutral() {
        // Equal parts opaque white and opaque black -> avg ~127.5 -> Neutral.
        let mut buf = Vec::new();
        for _ in 0..8 {
            buf.extend_from_slice(&[255, 255, 255, 255]); // white
            buf.extend_from_slice(&[0, 0, 0, 255]); // black
        }
        assert_eq!(classify(&buf), Tone::Neutral);
    }

    #[test]
    fn mostly_white_with_one_black_is_light() {
        // 7 white + 1 black: avg = (7*255 + 0) / 8 = 223.125 -> Light.
        let mut buf = Vec::new();
        for _ in 0..7 {
            buf.extend_from_slice(&[255, 255, 255, 255]);
        }
        buf.extend_from_slice(&[0, 0, 0, 255]);
        assert_eq!(classify(&buf), Tone::Light);
    }

    // --- classify: trailing bytes ---

    #[test]
    fn trailing_partial_pixel_is_ignored() {
        // One complete white pixel + 3 trailing bytes (not a full pixel).
        let mut buf = solid_bgra(255, 255, 255, 255, 1);
        buf.extend_from_slice(&[0, 0, 0]); // incomplete pixel, ignored
        assert_eq!(classify(&buf), Tone::Light);
    }

    #[test]
    fn trailing_bytes_do_not_change_classification() {
        // One complete black pixel + varying trailing bytes.
        let base = solid_bgra(0, 0, 0, 255, 1);
        assert_eq!(classify(&base), Tone::Dark);

        let mut with_trailing = base.clone();
        with_trailing.extend_from_slice(&[255, 255, 255]);
        assert_eq!(classify(&with_trailing), Tone::Dark);

        let mut with_more = base.clone();
        with_more.extend_from_slice(&[255, 255, 255, 255, 128]); // 1 full + 1 partial
        assert_eq!(classify(&with_more), Tone::Neutral); // avg(0, 255) = 127.5
    }

    // --- classify: Rec. 601 luminance correctness ---

    #[test]
    fn rec601_weights_are_correct() {
        // Pure red (R=255, G=0, B=0): luminance = 0.299 * 255 = 76.245 -> Neutral
        // (above 70, below 175)
        let buf = solid_bgra(0, 0, 255, 255, 4);
        assert_eq!(classify(&buf), Tone::Neutral);

        // Pure green (R=0, G=255, B=0): luminance = 0.587 * 255 = 149.685 -> Neutral
        let buf = solid_bgra(0, 255, 0, 255, 4);
        assert_eq!(classify(&buf), Tone::Neutral);

        // Pure blue (R=0, G=0, B=255): luminance = 0.114 * 255 = 29.07 -> Dark
        let buf = solid_bgra(255, 0, 0, 255, 4);
        assert_eq!(classify(&buf), Tone::Dark);
    }

    #[test]
    fn boundary_at_light_threshold() {
        // Luminance exactly 175 should be Light.
        // Gray level g: luminance = g (since 0.299+0.587+0.114 = 1.0)
        let buf = solid_bgra(175, 175, 175, 255, 4);
        assert_eq!(classify(&buf), Tone::Light);
    }

    #[test]
    fn boundary_at_dark_threshold() {
        // Luminance exactly 70 should be Dark.
        let buf = solid_bgra(70, 70, 70, 255, 4);
        assert_eq!(classify(&buf), Tone::Dark);
    }

    #[test]
    fn just_below_light_threshold_is_neutral() {
        let buf = solid_bgra(174, 174, 174, 255, 4);
        assert_eq!(classify(&buf), Tone::Neutral);
    }

    #[test]
    fn just_above_dark_threshold_is_neutral() {
        let buf = solid_bgra(71, 71, 71, 255, 4);
        assert_eq!(classify(&buf), Tone::Neutral);
    }

    // --- well: matrix for both themes and all tones ---

    // Light theme tokens (from render.rs Palette::light())
    const LIGHT_TEXT: u32 = rgb(0x17, 0x17, 0x1B); // INK
    const LIGHT_BG: u32 = rgb(0xF5, 0xF5, 0xF2); // PAPER
    const LIGHT_SURFACE_ALT: u32 = rgb(0xEF, 0xEF, 0xEA);

    // Dark theme tokens (from render.rs Palette::dark())
    const DARK_TEXT: u32 = rgb(0xF5, 0xF5, 0xF2); // PAPER
    const DARK_BG: u32 = rgb(0x17, 0x17, 0x1B); // INK
    const DARK_SURFACE_ALT: u32 = rgb(0x24, 0x24, 0x2B);

    #[test]
    fn well_light_icon_on_light_theme_gets_dark_well() {
        let result = well(Tone::Light, false, LIGHT_TEXT, LIGHT_BG, LIGHT_SURFACE_ALT);
        assert!(result.is_some());
        let well_color = result.unwrap();
        // The well should be darker than the light theme background.
        assert!(luminance_of(well_color) < luminance_of(LIGHT_BG));
        // And meaningfully dark (closer to text than to bg).
        assert!(luminance_of(well_color) < 100.0);
    }

    #[test]
    fn well_dark_icon_on_dark_theme_gets_light_well() {
        let result = well(Tone::Dark, true, DARK_TEXT, DARK_BG, DARK_SURFACE_ALT);
        assert!(result.is_some());
        let well_color = result.unwrap();
        // The well should be lighter than the dark theme background.
        assert!(luminance_of(well_color) > luminance_of(DARK_BG));
        // And meaningfully light (closer to text than to bg).
        assert!(luminance_of(well_color) > 155.0);
    }

    #[test]
    fn well_light_icon_on_dark_theme_gets_none() {
        // Light icon on dark theme already contrasts fine.
        assert_eq!(well(Tone::Light, true, DARK_TEXT, DARK_BG, DARK_SURFACE_ALT), None);
    }

    #[test]
    fn well_dark_icon_on_light_theme_gets_none() {
        // Dark icon on light theme already contrasts fine.
        assert_eq!(well(Tone::Dark, false, LIGHT_TEXT, LIGHT_BG, LIGHT_SURFACE_ALT), None);
    }

    #[test]
    fn well_neutral_on_light_theme_gets_none() {
        assert_eq!(well(Tone::Neutral, false, LIGHT_TEXT, LIGHT_BG, LIGHT_SURFACE_ALT), None);
    }

    #[test]
    fn well_neutral_on_dark_theme_gets_none() {
        assert_eq!(well(Tone::Neutral, true, DARK_TEXT, DARK_BG, DARK_SURFACE_ALT), None);
    }

    // --- well: returned colors contrast with the icon tone ---

    #[test]
    fn light_icon_well_is_meaningfully_darker_than_icon() {
        // A light icon has luminance >= 175. The well must be much darker.
        let well_color = well(Tone::Light, false, LIGHT_TEXT, LIGHT_BG, LIGHT_SURFACE_ALT).unwrap();
        let well_luma = luminance_of(well_color);
        // Light icon minimum luminance is 175; well should be well below that.
        assert!(well_luma < 175.0 - 60.0, "well luma {well_luma} too close to light icon");
    }

    #[test]
    fn dark_icon_well_is_meaningfully_lighter_than_icon() {
        // A dark icon has luminance <= 70. The well must be much lighter.
        let well_color = well(Tone::Dark, true, DARK_TEXT, DARK_BG, DARK_SURFACE_ALT).unwrap();
        let well_luma = luminance_of(well_color);
        // Dark icon maximum luminance is 70; well should be well above that.
        assert!(well_luma > 70.0 + 60.0, "well luma {well_luma} too close to dark icon");
    }

    #[test]
    fn wells_are_subtle_not_pure_black_or_white() {
        let dark_well = well(Tone::Light, false, LIGHT_TEXT, LIGHT_BG, LIGHT_SURFACE_ALT).unwrap();
        let light_well = well(Tone::Dark, true, DARK_TEXT, DARK_BG, DARK_SURFACE_ALT).unwrap();

        // Dark well should not be pure black (0,0,0).
        assert_ne!(dark_well, rgb(0, 0, 0));
        // Light well should not be pure white (255,255,255).
        assert_ne!(light_well, rgb(255, 255, 255));

        // Dark well should have some nonzero luminance (not absolute black).
        assert!(luminance_of(dark_well) > 5.0);
        // Light well should not be at maximum luminance (not absolute white).
        assert!(luminance_of(light_well) < 250.0);
    }

    // --- helpers ---

    /// Compute Rec. 601 luminance of a COLORREF (0x00BBGGRR).
    fn luminance_of(colorref: u32) -> f32 {
        let r = (colorref & 0xFF) as f32;
        let g = ((colorref >> 8) & 0xFF) as f32;
        let b = ((colorref >> 16) & 0xFF) as f32;
        LUMA_R * r + LUMA_G * g + LUMA_B * b
    }
}
