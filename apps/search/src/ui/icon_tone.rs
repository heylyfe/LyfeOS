//! Icon tone classification and contrast wells.
//!
//! Some shell icons are monochrome light (for dark surfaces) or monochrome
//! dark (for light surfaces). Drawing them directly on the opposite surface
//! makes them disappear. This module classifies an icon's bitmap and, only
//! when needed, chooses a small contrasting well behind it. Most icons are
//! neutral and get no well, so the clean icon-only look is preserved.
//!
//! Pure functions over BGRA pixels: no GDI, no Win32, fully unit-testable.

/// Overall lightness of an icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    Light,
    Dark,
    #[default]
    Neutral,
}

/// Classify top-down BGRA pixels (`width * height * 4` bytes).
///
/// Average the luminance (Rec. 601) of pixels whose alpha is > 64:
/// - `Light` when the average is >= 175 (a white monochrome icon),
/// - `Dark` when the average is <= 70 (a near-black icon),
/// - `Neutral` otherwise, or when there is no opaque pixel.
pub fn classify(bgra: &[u8]) -> Tone {
    let _ = bgra;
    todo!("Worker A implements icon tone classification")
}

/// A contrasting well color for an icon of this tone on the current surface,
/// or `None` when the icon already reads fine (the common case).
///
/// `text`, `bg` and `surface_alt` are Win32 COLORREF design tokens; the result
/// is a COLORREF too. A light icon on a light theme needs a dark well and a
/// dark icon on a dark theme needs a light one; everything else returns None.
pub fn well(tone: Tone, dark_theme: bool, text: u32, bg: u32, surface_alt: u32) -> Option<u32> {
    let _ = (tone, dark_theme, text, bg, surface_alt);
    todo!("Worker A implements contrast-well selection")
}
