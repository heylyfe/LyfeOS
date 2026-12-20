//! Explorer colors in Win32 COLORREF order.
const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}
pub const SAKURA: u32 = rgb(0xEB, 0xC9, 0xDD);
pub const LAVENDER: u32 = rgb(0xD8, 0xCE, 0xF4);
pub const SKY: u32 = rgb(0xC3, 0xDD, 0xF8);
pub const MINT: u32 = rgb(0xC8, 0xE7, 0xD8);
pub const PEACH: u32 = rgb(0xF5, 0xD5, 0xC2);
pub const BUTTER: u32 = rgb(0xF6, 0xE8, 0xB4);
pub const PERIWINKLE: u32 = rgb(0xBF, 0xC8, 0xF2);
pub const PAPER: u32 = rgb(0xF7, 0xF5, 0xFA);
pub const COBALT: u32 = rgb(0x18, 0x45, 0xF5);
pub const INK: u32 = rgb(0x24, 0x25, 0x36);
pub const SLATE: u32 = rgb(0x74, 0x7B, 0x91);
pub const ROSE: u32 = rgb(0xCB, 0x75, 0x8D);
const WHITE: u32 = 0xffffff;
const CARDS: [u32; 6] = [SAKURA, LAVENDER, SKY, MINT, PEACH, BUTTER];

fn mix(a: u32, b: u32, percent: u32) -> u32 {
    let channel = |shift: u32| {
        ((((a >> shift) & 255) * (100 - percent) + ((b >> shift) & 255) * percent + 50) / 100) as u8
    };
    rgb(channel(0), channel(8), channel(16))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    Cobalt,
    Rose,
    Periwinkle,
    Slate,
}
impl Accent {
    pub const ALL: [Self; 4] = [Self::Cobalt, Self::Rose, Self::Periwinkle, Self::Slate];
    pub const fn accent_color(self) -> u32 {
        match self {
            Self::Cobalt => COBALT,
            Self::Rose => ROSE,
            Self::Periwinkle => PERIWINKLE,
            Self::Slate => SLATE,
        }
    }
    pub fn soft_tint(self, surface: u32) -> u32 {
        mix(surface, self.accent_color(), 15)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub surface: u32,
    pub surface_alt: u32,
    pub surface_sunken: u32,
    pub text: u32,
    pub text_muted: u32,
    pub text_on_accent: u32,
    pub accent: u32,
    pub accent_soft: u32,
    pub selection: u32,
    pub selection_text: u32,
    pub border: u32,
    pub border_strong: u32,
    pub danger: u32,
    pub periwinkle: u32,
    pub categories: [u32; 6],
}
impl Palette {
    /// Apply to a light or dark theme. High contrast has a fixed system of colors.
    pub fn with_accent(mut self, accent: Accent) -> Self {
        self.accent = accent.accent_color();
        self.text_on_accent = match accent {
            Accent::Cobalt => WHITE,
            Accent::Slate => 0,
            Accent::Rose | Accent::Periwinkle => INK,
        };
        self.accent_soft = accent.soft_tint(self.surface);
        self.selection = mix(self.surface, self.accent, 28);
        self.selection_text = self.text;
        self
    }
}

pub fn light() -> Palette {
    Palette {
        surface: PAPER,
        surface_alt: WHITE,
        surface_sunken: mix(PAPER, SLATE, 9),
        text: INK,
        text_muted: mix(SLATE, INK, 18),
        text_on_accent: WHITE,
        accent: COBALT,
        accent_soft: Accent::Cobalt.soft_tint(PAPER),
        selection: SKY,
        selection_text: INK,
        border: mix(PAPER, SLATE, 29),
        border_strong: SLATE,
        danger: mix(ROSE, INK, 32),
        categories: CARDS,
        periwinkle: PERIWINKLE,
    }
}
pub fn dark() -> Palette {
    let surface = rgb(22, 22, 28);
    Palette {
        surface,
        surface_alt: INK,
        surface_sunken: rgb(15, 15, 21),
        text: PAPER,
        text_muted: mix(SLATE, PAPER, 52),
        text_on_accent: INK,
        accent: PERIWINKLE,
        accent_soft: Accent::Periwinkle.soft_tint(surface),
        selection: mix(surface, PERIWINKLE, 30),
        selection_text: WHITE,
        border: mix(INK, SLATE, 42),
        border_strong: SLATE,
        danger: ROSE,
        categories: CARDS.map(|c| mix(surface, c, 25)),
        periwinkle: PERIWINKLE,
    }
}
pub fn high_contrast() -> Palette {
    let accent = rgb(0, 255, 255);
    Palette {
        surface: 0,
        surface_alt: rgb(12, 12, 12),
        surface_sunken: 0,
        text: WHITE,
        text_muted: WHITE,
        text_on_accent: 0,
        accent,
        accent_soft: rgb(0, 64, 64),
        selection: accent,
        selection_text: 0,
        border: WHITE,
        border_strong: WHITE,
        danger: rgb(255, 150, 150),
        categories: [0; 6],
        periwinkle: PERIWINKLE,
    }
}

fn luminance(color: u32) -> f32 {
    let linear = |shift: u32| {
        let c = ((color >> shift) & 255) as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(0) + 0.7152 * linear(8) + 0.0722 * linear(16)
}
pub fn contrast_ratio(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
pub fn validate(p: &Palette) -> Vec<String> {
    let mut failures = Vec::new();
    for (name, a, b, min) in [
        ("text/surface", p.text, p.surface, 4.5),
        ("text_muted/surface", p.text_muted, p.surface, 4.5),
        ("text_on_accent/accent", p.text_on_accent, p.accent, 4.5),
        (
            "selection_text/selection",
            p.selection_text,
            p.selection,
            4.5,
        ),
        ("text/surface_alt", p.text, p.surface_alt, 4.5),
        ("danger/surface", p.danger, p.surface, 4.5),
        ("border_strong/surface", p.border_strong, p.surface, 3.0),
    ] {
        let ratio = contrast_ratio(a, b);
        if ratio < min {
            failures.push(format!("{name} {ratio:.3}:1 below {min}:1"));
        }
    }
    failures
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn approved_colorrefs() {
        assert_eq!(SAKURA, 0xDDC9EB);
        assert_eq!(LAVENDER, 0xF4CED8);
        assert_eq!(SKY, 0xF8DDC3);
        assert_eq!(MINT, 0xD8E7C8);
        assert_eq!(PEACH, 0xC2D5F5);
        assert_eq!(BUTTER, 0xB4E8F6);
        assert_eq!(PERIWINKLE, 0xF2C8BF);
        assert_eq!(PAPER, 0xFAF5F7);
        assert_eq!(COBALT, 0xF54518);
        assert_eq!(INK, 0x362524);
        assert_eq!(SLATE, 0x917B74);
        assert_eq!(ROSE, 0x8D75CB);
    }
    #[test]
    fn contrast_endpoints() {
        assert!((contrast_ratio(0, WHITE) - 21.0).abs() < 0.0001);
        assert_eq!(contrast_ratio(SKY, SKY), 1.0);
    }
    #[test]
    fn themes() {
        for p in [light(), dark(), high_contrast()] {
            assert_eq!(validate(&p), Vec::<String>::new());
            for c in p.categories {
                assert!(contrast_ratio(p.text, c) >= 4.5);
            }
        }
        let mut bad = light();
        bad.text_muted = SLATE;
        assert_eq!(validate(&bad).len(), 1);
    }
    #[test]
    fn accents() {
        for theme in [light(), dark()] {
            for a in Accent::ALL {
                let p = theme.with_accent(a);
                assert!(contrast_ratio(a.accent_color(), p.text_on_accent) >= 4.5);
                assert_eq!(validate(&p), Vec::<String>::new());
            }
        }
    }
    #[test]
    fn dark_surfaces() {
        let p = dark();
        for c in [p.surface, p.surface_alt, p.surface_sunken] {
            assert!(luminance(c) < 0.2);
        }
        assert!(luminance(p.text) > 0.8);
    }
}
