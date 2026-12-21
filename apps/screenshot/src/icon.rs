use crate::theme::{Bgra, ScreenshotColors};
use crate::Frame;

pub const ICON_SIZE: u32 = 32;

pub fn icon_frame() -> Frame {
    let colors = ScreenshotColors::from_tokens();
    let mut pixels = vec![0; ICON_SIZE as usize * ICON_SIZE as usize * 4];
    for y in 0..ICON_SIZE as i32 {
        for x in 0..ICON_SIZE as i32 {
            let mut color = colors.paper;
            if x < 2 || y < 2 || x >= ICON_SIZE as i32 - 2 || y >= ICON_SIZE as i32 - 2 {
                color = colors.cobalt;
            }
            if corner_mark(x, y) {
                color = colors.sky;
            }
            let dx = x - 16;
            let dy = y - 16;
            if dx * dx + dy * dy <= 20 {
                color = colors.lilac;
            }
            if dx * dx + dy * dy <= 5 {
                color = colors.cobalt;
            }
            set_pixel(&mut pixels, x, y, color);
        }
    }
    Frame::packed_bgra(ICON_SIZE, ICON_SIZE, pixels)
        .expect("the built-in icon has valid dimensions")
}

fn corner_mark(x: i32, y: i32) -> bool {
    let horizontal = matches!(y, 4 | 5 | 26 | 27) && (4..=11).contains(&x)
        || matches!(y, 4 | 5 | 26 | 27) && (20..=27).contains(&x);
    let vertical = matches!(x, 4 | 5 | 26 | 27) && (4..=11).contains(&y)
        || matches!(x, 4 | 5 | 26 | 27) && (20..=27).contains(&y);
    horizontal || vertical
}

fn set_pixel(pixels: &mut [u8], x: i32, y: i32, color: Bgra) {
    let index = (y as usize * ICON_SIZE as usize + x as usize) * 4;
    pixels[index..index + 4].copy_from_slice(&color.channels());
}
