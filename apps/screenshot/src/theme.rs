use design_tokens::ui::UiTheme;
use design_tokens::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bgra {
    pub blue: u8,
    pub green: u8,
    pub red: u8,
    pub alpha: u8,
}

impl Bgra {
    pub const fn from_rgb(rgb: Rgb) -> Self {
        Self {
            blue: rgb.b,
            green: rgb.g,
            red: rgb.r,
            alpha: 255,
        }
    }

    pub const fn channels(self) -> [u8; 4] {
        [self.blue, self.green, self.red, self.alpha]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ScreenshotColors {
    pub cobalt: Bgra,
    pub sky: Bgra,
    pub paper: Bgra,
    pub lilac: Bgra,
    pub ink: Bgra,
    pub on_accent: Bgra,
}

impl ScreenshotColors {
    pub fn from_theme(theme: UiTheme) -> Self {
        Self {
            cobalt: Bgra::from_rgb(theme.accent_fill),
            sky: Bgra::from_rgb(theme.focus_ring),
            paper: Bgra::from_rgb(theme.surface),
            lilac: Bgra::from_rgb(theme.surface_raised),
            ink: Bgra::from_rgb(theme.text),
            on_accent: Bgra::from_rgb(theme.accent_text),
        }
    }

    #[cfg(windows)]
    pub fn system() -> Self {
        Self::from_theme(design_tokens::ui::win32::system_theme())
    }

    pub fn win32_rgb(self) -> (u32, u32, u32, u32, u32) {
        let channel = |color: Bgra| {
            u32::from(color.red) | (u32::from(color.green) << 8) | (u32::from(color.blue) << 16)
        };
        (
            channel(self.cobalt),
            channel(self.sky),
            channel(self.paper),
            channel(self.lilac),
            channel(self.ink),
        )
    }
}

impl Default for ScreenshotColors {
    fn default() -> Self {
        Self::from_theme(UiTheme::dark())
    }
}
