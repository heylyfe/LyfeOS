use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    Add,
    SoftLight,
    HardLight,
    Difference,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl BlendMode {
    pub const ALL: [Self; 16] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Darken,
        Self::Lighten,
        Self::ColorDodge,
        Self::ColorBurn,
        Self::Add,
        Self::SoftLight,
        Self::HardLight,
        Self::Difference,
        Self::Hue,
        Self::Saturation,
        Self::Color,
        Self::Luminosity,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiply => "Multiply",
            Self::Screen => "Screen",
            Self::Overlay => "Overlay",
            Self::Darken => "Darken",
            Self::Lighten => "Lighten",
            Self::ColorDodge => "Color Dodge",
            Self::ColorBurn => "Color Burn",
            Self::Add => "Add",
            Self::SoftLight => "Soft Light",
            Self::HardLight => "Hard Light",
            Self::Difference => "Difference",
            Self::Hue => "Hue",
            Self::Saturation => "Saturation",
            Self::Color => "Color",
            Self::Luminosity => "Luminosity",
        }
    }

    pub fn open_raster_name(self) -> &'static str {
        match self {
            Self::Normal => "svg:src-over",
            Self::Multiply => "svg:multiply",
            Self::Screen => "svg:screen",
            Self::Overlay => "svg:overlay",
            Self::Darken => "svg:darken",
            Self::Lighten => "svg:lighten",
            Self::ColorDodge => "svg:color-dodge",
            Self::ColorBurn => "svg:color-burn",
            Self::Add => "svg:plus",
            Self::SoftLight => "svg:soft-light",
            Self::HardLight => "svg:hard-light",
            Self::Difference => "svg:difference",
            Self::Hue => "svg:hue",
            Self::Saturation => "svg:saturation",
            Self::Color => "svg:color",
            Self::Luminosity => "svg:luminosity",
        }
    }

    pub fn from_open_raster_name(name: &str) -> Self {
        match name {
            "svg:multiply" => Self::Multiply,
            "svg:screen" => Self::Screen,
            "svg:overlay" => Self::Overlay,
            "svg:darken" => Self::Darken,
            "svg:lighten" => Self::Lighten,
            "svg:color-dodge" => Self::ColorDodge,
            "svg:color-burn" => Self::ColorBurn,
            "svg:plus" => Self::Add,
            "svg:soft-light" => Self::SoftLight,
            "svg:hard-light" => Self::HardLight,
            "svg:difference" => Self::Difference,
            "svg:hue" => Self::Hue,
            "svg:saturation" => Self::Saturation,
            "svg:color" => Self::Color,
            "svg:luminosity" => Self::Luminosity,
            _ => Self::Normal,
        }
    }
}

pub fn blend_straight(backdrop: [f64; 3], source: [f64; 3], mode: BlendMode) -> [f64; 3] {
    let mut output = [0.0; 3];
    for (index, channel) in output.iter_mut().enumerate() {
        let b = backdrop[index].clamp(0.0, 1.0);
        let s = source[index].clamp(0.0, 1.0);
        *channel = match mode {
            BlendMode::Normal => s,
            BlendMode::Multiply => b * s,
            BlendMode::Screen => b + s - b * s,
            BlendMode::Overlay => overlay(b, s),
            BlendMode::Darken => b.min(s),
            BlendMode::Lighten => b.max(s),
            BlendMode::ColorDodge => {
                if b == 0.0 {
                    0.0
                } else if s >= 1.0 {
                    1.0
                } else {
                    (b / (1.0 - s)).min(1.0)
                }
            }
            BlendMode::ColorBurn => {
                if b >= 1.0 {
                    1.0
                } else if s <= 0.0 {
                    0.0
                } else {
                    (1.0 - (1.0 - b) / s).max(0.0)
                }
            }
            BlendMode::Add => (b + s).min(1.0),
            BlendMode::SoftLight => soft_light(b, s),
            BlendMode::HardLight => overlay(s, b),
            BlendMode::Difference => (b - s).abs(),
            BlendMode::Hue | BlendMode::Saturation | BlendMode::Color | BlendMode::Luminosity => {
                0.0
            }
        };
    }
    match mode {
        BlendMode::Hue => set_lum(set_sat(source, saturation(backdrop)), luminance(backdrop)),
        BlendMode::Saturation => {
            set_lum(set_sat(backdrop, saturation(source)), luminance(backdrop))
        }
        BlendMode::Color => set_lum(source, luminance(backdrop)),
        BlendMode::Luminosity => set_lum(backdrop, luminance(source)),
        _ => output,
    }
    .map(|channel| channel.clamp(0.0, 1.0))
}

pub fn blend_pixel(backdrop: [u8; 4], source: [u8; 4], mode: BlendMode, opacity: f32) -> [u8; 4] {
    let source_alpha = f64::from(source[3]) / 255.0;
    let sa = source_alpha * f64::from(opacity.clamp(0.0, 1.0));
    let ba = f64::from(backdrop[3]) / 255.0;
    if sa <= 0.0 {
        return backdrop;
    }
    if source_alpha <= 0.0 {
        return backdrop;
    }
    let backdrop_straight = if ba > 0.0 {
        [
            f64::from(backdrop[0]) / 255.0 / ba,
            f64::from(backdrop[1]) / 255.0 / ba,
            f64::from(backdrop[2]) / 255.0 / ba,
        ]
    } else {
        [0.0; 3]
    };
    let source_straight = [
        f64::from(source[0]) / 255.0 / source_alpha,
        f64::from(source[1]) / 255.0 / source_alpha,
        f64::from(source[2]) / 255.0 / source_alpha,
    ];
    let blended = blend_straight(backdrop_straight, source_straight, mode);
    let alpha = sa + ba * (1.0 - sa);
    let mut output = [0; 4];
    for index in 0..3 {
        let value = sa * (1.0 - ba) * source_straight[index]
            + sa * ba * blended[index]
            + (1.0 - sa) * ba * backdrop_straight[index];
        output[index] = (value * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    output[3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    output
}

fn overlay(backdrop: f64, source: f64) -> f64 {
    if backdrop <= 0.5 {
        2.0 * backdrop * source
    } else {
        1.0 - 2.0 * (1.0 - backdrop) * (1.0 - source)
    }
}

fn soft_light(backdrop: f64, source: f64) -> f64 {
    if source <= 0.5 {
        backdrop - (1.0 - 2.0 * source) * backdrop * (1.0 - backdrop)
    } else {
        let d = if backdrop <= 0.25 {
            ((16.0 * backdrop - 12.0) * backdrop + 4.0) * backdrop
        } else {
            backdrop.sqrt()
        };
        backdrop + (2.0 * source - 1.0) * (d - backdrop)
    }
}

fn luminance(color: [f64; 3]) -> f64 {
    0.3 * color[0] + 0.59 * color[1] + 0.11 * color[2]
}

fn saturation(color: [f64; 3]) -> f64 {
    color[0].max(color[1]).max(color[2]) - color[0].min(color[1]).min(color[2])
}

fn set_lum(color: [f64; 3], target: f64) -> [f64; 3] {
    let delta = target - luminance(color);
    clip_lum([color[0] + delta, color[1] + delta, color[2] + delta])
}

fn clip_lum(color: [f64; 3]) -> [f64; 3] {
    let minimum = color[0].min(color[1]).min(color[2]);
    let lum = luminance(color);
    let mut output = color;
    if minimum < 0.0 {
        let scale = lum / (lum - minimum);
        for channel in &mut output {
            *channel = lum + (*channel - lum) * scale;
        }
    }
    let maximum = output[0].max(output[1]).max(output[2]);
    if maximum > 1.0 {
        let lum = luminance(output);
        let scale = (1.0 - lum) / (maximum - lum);
        for channel in &mut output {
            *channel = lum + (*channel - lum) * scale;
        }
    }
    output
}

fn set_sat(color: [f64; 3], target: f64) -> [f64; 3] {
    let mut indices = [0, 1, 2];
    indices.sort_by(|a, b| color[*a].total_cmp(&color[*b]));
    let (minimum, middle, maximum) = (indices[0], indices[1], indices[2]);
    let mut output = color;
    if color[maximum] > color[minimum] {
        output[middle] =
            (color[middle] - color[minimum]) / (color[maximum] - color[minimum]) * target;
        output[maximum] = target;
    } else {
        output[middle] = 0.0;
        output[maximum] = 0.0;
    }
    output[minimum] = 0.0;
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opaque(channels: [u8; 3]) -> [u8; 4] {
        [channels[0], channels[1], channels[2], 255]
    }

    fn blended(backdrop: [u8; 3], source: [u8; 3], mode: BlendMode) -> [u8; 4] {
        blend_pixel(opaque(backdrop), opaque(source), mode, 1.0)
    }

    #[test]
    fn normal_uses_hand_computed_source_over() {
        assert_eq!(
            blend_pixel([0, 0, 255, 255], [255, 0, 0, 128], BlendMode::Normal, 1.0),
            [128, 0, 127, 255]
        );
        assert_eq!(
            blend_pixel([10, 20, 30, 255], [255, 0, 0, 128], BlendMode::Normal, 0.5),
            [71, 15, 22, 255]
        );
    }

    #[test]
    fn separable_modes_match_hand_computed_pixels() {
        let cases = [
            (
                BlendMode::Multiply,
                [128, 64, 32],
                [64, 128, 255],
                [32, 32, 32, 255],
            ),
            (
                BlendMode::Screen,
                [0, 128, 255],
                [255, 128, 0],
                [255, 192, 255, 255],
            ),
            (
                BlendMode::Overlay,
                [64, 128, 192],
                [128, 64, 128],
                [64, 65, 192, 255],
            ),
            (
                BlendMode::Darken,
                [20, 200, 100],
                [30, 150, 100],
                [20, 150, 100, 255],
            ),
            (
                BlendMode::Lighten,
                [20, 200, 100],
                [30, 150, 100],
                [30, 200, 100, 255],
            ),
            (
                BlendMode::ColorDodge,
                [64, 128, 0],
                [128, 64, 255],
                [129, 171, 0, 255],
            ),
            (
                BlendMode::ColorBurn,
                [64, 128, 255],
                [128, 192, 255],
                [0, 86, 255, 255],
            ),
            (
                BlendMode::Add,
                [250, 100, 0],
                [10, 200, 255],
                [255, 255, 255, 255],
            ),
            (
                BlendMode::SoftLight,
                [64, 128, 192],
                [64, 192, 128],
                [40, 155, 192, 255],
            ),
            (
                BlendMode::HardLight,
                [64, 128, 192],
                [128, 64, 128],
                [65, 64, 192, 255],
            ),
            (
                BlendMode::Difference,
                [250, 100, 20],
                [10, 130, 20],
                [240, 30, 0, 255],
            ),
        ];
        for (mode, backdrop, source, expected) in cases {
            assert_eq!(blended(backdrop, source, mode), expected, "{mode:?}");
        }
    }

    #[test]
    fn non_separable_modes_match_hand_computed_pixels() {
        let gray = [128, 128, 128];
        let red = [255, 0, 0];
        let black = [0, 0, 0];
        assert_eq!(blended(gray, red, BlendMode::Hue), opaque(gray));
        assert_eq!(blended(gray, red, BlendMode::Saturation), opaque(gray));
        assert_eq!(blended(black, red, BlendMode::Color), opaque(black));
        assert_eq!(
            blended(black, red, BlendMode::Luminosity),
            opaque([77, 77, 77])
        );
    }

    #[test]
    fn alpha_is_preserved_for_transparent_backdrops() {
        assert_eq!(
            blend_pixel([0, 0, 0, 0], [255, 0, 0, 128], BlendMode::Multiply, 1.0),
            [255, 0, 0, 128]
        );
        assert_eq!(
            blend_pixel([1, 2, 3, 4], [255, 0, 0, 255], BlendMode::Screen, 0.0),
            [1, 2, 3, 4]
        );
    }
}
