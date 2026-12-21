use design_tokens::{Rgb, TokenSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub background: Rgb,
    pub surface: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub accent_text: Rgb,
    pub focus: Rgb,
    pub border: Rgb,
    pub rose: Rgb,
    pub sky: Rgb,
}

impl Theme {
    pub fn light() -> Self {
        Self::from_tokens("light")
    }

    pub fn dark() -> Self {
        Self::from_tokens("dark")
    }

    pub fn high_contrast() -> Self {
        Self::from_tokens("high-contrast")
    }

    fn from_tokens(name: &str) -> Self {
        let tokens = TokenSet::embedded();
        let color = |role: &str| {
            tokens
                .theme_color(name, role)
                .unwrap_or_else(|_| Rgb::from_hex("#F5F5F2").expect("valid fallback"))
        };
        Self {
            background: color("background"),
            surface: color("surface"),
            text: color("text"),
            muted: color("textMuted"),
            accent: color("accent"),
            accent_text: color("accentText"),
            focus: color("focusRing"),
            border: color("border"),
            rose: tokens
                .palette_color("rose")
                .unwrap_or_else(|_| Rgb::from_hex("#D96C8A").expect("valid fallback")),
            sky: tokens
                .palette_color("sky")
                .unwrap_or_else(|_| Rgb::from_hex("#A6C9F5").expect("valid fallback")),
        }
    }

    pub fn colorref(color: Rgb) -> u32 {
        u32::from(color.r) | (u32::from(color.g) << 8) | (u32::from(color.b) << 16)
    }
}
