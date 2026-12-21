use design_tokens::{Rgb, TokenSet};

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
}

impl ScreenshotColors {
    pub fn from_tokens() -> Self {
        let tokens = TokenSet::embedded();
        let color = |name| {
            Bgra::from_rgb(
                tokens
                    .palette_color(name)
                    .unwrap_or_else(|error| panic!("missing Screenshot token {name}: {error}")),
            )
        };
        Self {
            cobalt: color("cobalt"),
            sky: color("sky"),
            paper: color("paper"),
            lilac: color("lilac"),
            ink: color("ink"),
        }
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
        Self::from_tokens()
    }
}
