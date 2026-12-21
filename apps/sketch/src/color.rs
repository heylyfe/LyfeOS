use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_hex_alpha(self) -> String {
        format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
    }

    pub fn premultiplied(self) -> [u8; 4] {
        let a = u16::from(self.a);
        [
            ((u16::from(self.r) * a + 127) / 255) as u8,
            ((u16::from(self.g) * a + 127) / 255) as u8,
            ((u16::from(self.b) * a + 127) / 255) as u8,
            self.a,
        ]
    }

    pub fn from_premultiplied(pixel: [u8; 4]) -> Self {
        let a = pixel[3];
        if a == 0 {
            return Self::TRANSPARENT;
        }
        let channel =
            |value: u8| ((u16::from(value) * 255 + u16::from(a) / 2) / u16::from(a)).min(255) as u8;
        Self::rgba(channel(pixel[0]), channel(pixel[1]), channel(pixel[2]), a)
    }

    pub fn distance(self, other: Self) -> f64 {
        let dr = f64::from(self.r) - f64::from(other.r);
        let dg = f64::from(self.g) - f64::from(other.g);
        let db = f64::from(self.b) - f64::from(other.b);
        let da = f64::from(self.a) - f64::from(other.a);
        (dr * dr + dg * dg + db * db + da * da).sqrt()
    }

    pub fn to_hsv(self) -> Hsv {
        Hsv::from_color(self)
    }
}

impl fmt::Display for Color {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

impl FromStr for Color {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let hex = value.trim().strip_prefix('#').unwrap_or(value.trim());
        if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("colour must be RRGGBB or RRGGBBAA hex".to_owned());
        }
        let channel = |index| {
            u8::from_str_radix(&hex[index..index + 2], 16)
                .map_err(|_| "invalid hexadecimal colour".to_owned())
        };
        Ok(Self::rgba(
            channel(0)?,
            channel(2)?,
            channel(4)?,
            if hex.len() == 8 { channel(6)? } else { 255 },
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub h: f64,
    pub s: f64,
    pub v: f64,
}

impl Hsv {
    pub fn new(h: f64, s: f64, v: f64) -> Self {
        Self {
            h: h.rem_euclid(360.0),
            s: s.clamp(0.0, 1.0),
            v: v.clamp(0.0, 1.0),
        }
    }

    pub fn from_color(color: Color) -> Self {
        let r = f64::from(color.r) / 255.0;
        let g = f64::from(color.g) / 255.0;
        let b = f64::from(color.b) / 255.0;
        let maximum = r.max(g).max(b);
        let minimum = r.min(g).min(b);
        let delta = maximum - minimum;
        let h = if delta == 0.0 {
            0.0
        } else if maximum == r {
            60.0 * (((g - b) / delta) % 6.0)
        } else if maximum == g {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };
        Self::new(
            h,
            if maximum == 0.0 { 0.0 } else { delta / maximum },
            maximum,
        )
    }

    pub fn to_color(self, alpha: u8) -> Color {
        let h = self.h.rem_euclid(360.0);
        let chroma = self.v * self.s;
        let x = chroma * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = self.v - chroma;
        let (r, g, b) = match (h / 60.0) as u32 {
            0 => (chroma, x, 0.0),
            1 => (x, chroma, 0.0),
            2 => (0.0, chroma, x),
            3 => (0.0, x, chroma),
            4 => (x, 0.0, chroma),
            _ => (chroma, 0.0, x),
        };
        let channel = |value: f64| ((value + m) * 255.0).round().clamp(0.0, 255.0) as u8;
        Color::rgba(channel(r), channel(g), channel(b), alpha)
    }
}

#[derive(Clone, Debug)]
pub struct ColourState {
    pub foreground: Color,
    pub background: Color,
    pub recent: Vec<Color>,
    pub palettes: Vec<crate::Palette>,
}

impl Default for ColourState {
    fn default() -> Self {
        Self {
            foreground: Color::rgb(23, 23, 27),
            background: Color::WHITE,
            recent: Vec::new(),
            palettes: vec![crate::Palette::default()],
        }
    }
}

impl ColourState {
    pub fn swap(&mut self) {
        std::mem::swap(&mut self.foreground, &mut self.background);
    }

    pub fn use_foreground(&mut self, color: Color) {
        self.foreground = color;
        self.recent.retain(|recent| *recent != color);
        self.recent.insert(0, color);
        self.recent.truncate(16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_hsv_round_trip() {
        let color = Color::from_str("#1845F5").unwrap();
        assert_eq!(color.to_hex(), "#1845F5");
        let hsv = color.to_hsv();
        let round = hsv.to_color(255);
        assert!(round.distance(color) <= 2.0, "{color:?} {hsv:?} {round:?}");
        assert_eq!(Color::from_str("#11223344").unwrap().a, 0x44);
        assert!(Color::from_str("red").is_err());
    }

    #[test]
    fn premultiplied_round_trip() {
        let color = Color::rgba(201, 100, 50, 128);
        let decoded = Color::from_premultiplied(color.premultiplied());
        assert!(decoded.distance(color) <= 3.0);
        assert_eq!(Color::from_premultiplied([0, 0, 0, 0]), Color::TRANSPARENT);
    }

    #[test]
    fn recent_colours_are_bounded_and_swappable() {
        let mut colours = ColourState::default();
        let old = colours.background;
        colours.swap();
        assert_eq!(colours.foreground, old);
        for value in 0..20 {
            colours.use_foreground(Color::rgb(value, 0, 0));
        }
        assert_eq!(colours.recent.len(), 16);
        assert_eq!(colours.recent[0], Color::rgb(19, 0, 0));
    }
}
