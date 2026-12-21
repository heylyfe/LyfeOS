//! Ready-to-use UI values for native LyfeOS apps.
//!
//! Every app used to resolve the same roles, fonts and pixel sizes by hand,
//! and they drifted (different fonts, button fills with too little contrast,
//! light-only windows). This module is the one place that turns the JSON
//! tokens into plain values: a [`UiTheme`] of colours, [`Metrics`] in
//! 96-DPI pixels, and the [`fonts`] faces. Missing optional roles fall back
//! so a UI can never panic on a token.

use crate::color::Rgb;
use crate::tokens::TokenSet;

/// Theme names in the order apps should offer them.
pub const THEME_NAMES: [&str; 3] = ["light", "dark", "high-contrast"];

/// Font faces for native UI. Windows ships both; GDI falls back on its own
/// when a face is missing, so no font files are bundled.
pub mod fonts {
    /// Gothic sans for all functional UI (labels, buttons, lists).
    pub const UI: &str = "Yu Gothic UI";
    /// Mincho serif, only for artistic accents (titles, startup art).
    pub const SERIF: &str = "Yu Mincho";
    /// Monospace for code and logs in GDI apps. Consolas is on every
    /// Windows install; GDI takes one face with no fallback list, so the
    /// CSS stack's Cascadia Code is not used here.
    pub const MONO: &str = "Consolas";
}

/// Every colour a window needs, resolved for one theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiTheme {
    pub name: &'static str,
    pub background: Rgb,
    pub surface: Rgb,
    /// Inputs, menus and hovered rows. Falls back to `surface`.
    pub surface_raised: Rgb,
    pub text: Rgb,
    pub text_muted: Rgb,
    /// Link and selected-item text colour.
    pub accent: Rgb,
    /// Fill of primary buttons and selection pills. Falls back to `accent`.
    pub accent_fill: Rgb,
    /// Text on `accent_fill`.
    pub accent_text: Rgb,
    pub focus_ring: Rgb,
    pub border: Rgb,
    pub danger: Rgb,
}

impl UiTheme {
    /// Theme by name; unknown names get `dark`, the LyfeOS default.
    pub fn named(name: &str) -> Self {
        let name: &'static str = match name {
            "light" => "light",
            "high-contrast" => "high-contrast",
            _ => "dark",
        };
        let tokens = TokenSet::embedded();
        let fallback = Rgb {
            r: 0x17,
            g: 0x17,
            b: 0x1B,
        };
        let role = |role: &str| tokens.theme_color(name, role).ok();
        let required = |r: &str| role(r).unwrap_or(fallback);
        let surface = required("surface");
        let accent = required("accent");
        Self {
            name,
            background: required("background"),
            surface,
            surface_raised: role("surfaceRaised").unwrap_or(surface),
            text: required("text"),
            text_muted: required("textMuted"),
            accent,
            accent_fill: role("accentStrong").unwrap_or(accent),
            accent_text: required("accentText"),
            focus_ring: required("focusRing"),
            border: required("border"),
            danger: tokens
                .syntax_color(name, "error")
                .unwrap_or_else(|_| required("text")),
        }
    }

    pub fn light() -> Self {
        Self::named("light")
    }

    pub fn dark() -> Self {
        Self::named("dark")
    }

    pub fn high_contrast() -> Self {
        Self::named("high-contrast")
    }
}

/// Win32 `COLORREF` (0x00BBGGRR) for a colour.
pub const fn colorref(c: Rgb) -> u32 {
    (c.r as u32) | ((c.g as u32) << 8) | ((c.b as u32) << 16)
}

/// Layout sizes in 96-DPI pixels; scale with [`Metrics::scale`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metrics {
    /// Space between a window edge and its content.
    pub window_padding: i32,
    /// Space between neighbouring controls.
    pub gap: i32,
    /// Height of buttons, inputs and single-line rows.
    pub control_height: i32,
    /// Focus ring stroke width (never thinner than 2 px).
    pub focus_width: i32,
    /// Radius of buttons, inputs and pills.
    pub radius: i32,
    /// Radius of cards and panels.
    pub radius_large: i32,
    /// Body text size.
    pub font_body: i32,
    /// Secondary labels and status bars.
    pub font_small: i32,
    /// Window and section titles.
    pub font_title: i32,
    /// Icon size in lists and toolbars.
    pub icon: i32,
}

impl Metrics {
    /// The standard LyfeOS sizes, read from the tokens.
    pub fn standard() -> Self {
        let tokens = TokenSet::embedded();
        let px = |pointer: &str, fallback: i32| {
            let mut node = tokens.root();
            for part in pointer.split('.') {
                match node.get(part) {
                    Some(next) => node = next,
                    None => return fallback,
                }
            }
            node.as_str()
                .and_then(|s| s.strip_suffix("px"))
                .and_then(|s| s.parse().ok())
                .unwrap_or(fallback)
        };
        Self {
            window_padding: px("layout.windowPadding", 16),
            gap: px("layout.gap", 8),
            control_height: px("layout.controlHeight", 32),
            focus_width: px("layout.focusWidth", 2),
            radius: px("radii.md", 8),
            radius_large: px("radii.lg", 12),
            font_body: px("typography.fontSize.sm", 14),
            font_small: px("typography.fontSize.xs", 12),
            font_title: px("typography.fontSize.lg", 20),
            icon: px("layout.icon", 20),
        }
    }

    /// Scales a 96-DPI size to `dpi`, rounding to the nearest pixel.
    pub fn scale(value: i32, dpi: u32) -> i32 {
        let dpi = dpi.max(96) as i64;
        ((value as i64 * dpi + 48) / 96) as i32
    }
}
