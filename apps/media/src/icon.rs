use crate::Theme;
use design_tokens::TokenSet;

pub const ICON_SIZE: u32 = 32;

pub fn icon_rgba(size: u32, theme: Theme) -> Vec<u8> {
    let size = size.clamp(16, 256);
    let rose = TokenSet::embedded()
        .palette_color("rose")
        .unwrap_or(theme.accent_fill);
    let mut pixels = vec![0_u8; size as usize * size as usize * 4];
    for y in 0..size {
        for x in 0..size {
            let nx = (x as f64 + 0.5) / size as f64;
            let ny = (y as f64 + 0.5) / size as f64;
            let sun = (nx - 0.70).powi(2) + (ny - 0.30).powi(2) < 0.12_f64.powi(2);
            let mountain = ny > 0.86 - (nx - 0.40).abs() * 0.85 && ny < 0.84;
            let color = if sun {
                rose
            } else if mountain {
                theme.accent
            } else {
                theme.surface
            };
            let index = (y as usize * size as usize + x as usize) * 4;
            pixels[index..index + 4].copy_from_slice(&[color.r, color.g, color.b, 255]);
        }
    }
    pixels
}
