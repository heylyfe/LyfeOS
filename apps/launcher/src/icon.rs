use crate::ItemKind;
use design_tokens::{Rgb, TokenSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconBitmap {
    pub size: u32,
    pub pixels: Vec<u8>,
}

pub fn icon(kind: ItemKind, size: u32) -> IconBitmap {
    assert!(matches!(size, 16 | 32));
    let tokens = TokenSet::embedded();
    let color = |name| {
        tokens
            .palette_color(name)
            .expect("launcher palette color exists")
    };
    let paper = color("paper");
    let ink = color("ink");
    let cobalt = color("cobalt");
    let background = match kind {
        ItemKind::WindowsApp => cobalt,
        ItemKind::LyfeOsApp => color("lilac"),
        ItemKind::File => color("sky"),
        ItemKind::Folder => color("butter"),
        ItemKind::Workspace => color("mint"),
        ItemKind::Jarvis => color("rose"),
        ItemKind::Calculator => color("butter"),
        ItemKind::Timer => color("sky"),
        ItemKind::Note => color("lavender"),
        ItemKind::Screenshot => color("mint"),
        ItemKind::CalendarEvent => color("sky"),
        ItemKind::Alarm => color("butter"),
        ItemKind::Window => color("lilac"),
        ItemKind::Sound => color("rose"),
    };
    let mut bitmap = IconBitmap {
        size,
        pixels: vec![0; (size * size * 4) as usize],
    };
    bitmap.rect(0, 0, 16, 16, background);
    bitmap.outline(0, 0, 16, 16, ink);
    match kind {
        ItemKind::WindowsApp => {
            for (x, y) in [(3, 3), (9, 3), (3, 9), (9, 9)] {
                bitmap.rect(x, y, 4, 4, paper);
            }
        }
        ItemKind::LyfeOsApp => {
            bitmap.rect(2, 3, 12, 2, paper);
            bitmap.rect(4, 2, 2, 2, paper);
            bitmap.rect(10, 2, 2, 2, paper);
            bitmap.rect(4, 5, 2, 8, paper);
            bitmap.rect(10, 5, 2, 8, paper);
            bitmap.rect(3, 8, 10, 2, paper);
        }
        ItemKind::File => {
            bitmap.rect(4, 2, 8, 12, paper);
            bitmap.rect(9, 2, 3, 3, color("lavender"));
            for y in [6, 8, 10] {
                bitmap.rect(6, y, 5, 1, cobalt);
            }
        }
        ItemKind::Folder => {
            bitmap.rect(2, 4, 6, 3, paper);
            bitmap.rect(2, 6, 12, 7, paper);
            bitmap.outline(2, 6, 12, 7, ink);
        }
        ItemKind::Workspace => {
            bitmap.rect(2, 3, 5, 10, paper);
            bitmap.rect(9, 3, 5, 4, paper);
            bitmap.rect(9, 9, 5, 4, paper);
            bitmap.outline(2, 3, 5, 10, ink);
            bitmap.outline(9, 3, 5, 4, ink);
            bitmap.outline(9, 9, 5, 4, ink);
        }
        ItemKind::Jarvis => {
            bitmap.circle(8, 8, 4, paper);
            bitmap.circle(8, 8, 2, cobalt);
            bitmap.rect(7, 1, 2, 3, paper);
            bitmap.rect(7, 12, 2, 3, paper);
            bitmap.rect(1, 7, 3, 2, paper);
            bitmap.rect(12, 7, 3, 2, paper);
        }
        ItemKind::Calculator => {
            bitmap.rect(3, 2, 10, 12, paper);
            bitmap.outline(3, 2, 10, 12, ink);
            bitmap.rect(5, 4, 6, 2, cobalt);
            for (x, y) in [(5, 8), (8, 8), (11, 8), (5, 11), (8, 11), (11, 11)] {
                bitmap.rect(x, y, 1, 1, ink);
            }
        }
        ItemKind::Timer => {
            bitmap.rect(6, 1, 4, 2, ink);
            bitmap.rect(7, 3, 2, 2, paper);
            bitmap.circle(8, 9, 5, paper);
            bitmap.circle(8, 9, 4, background);
            bitmap.rect(8, 6, 1, 4, ink);
            bitmap.rect(8, 9, 3, 1, ink);
        }
        ItemKind::Note => {
            bitmap.rect(3, 2, 10, 12, paper);
            bitmap.outline(3, 2, 10, 12, ink);
            bitmap.rect(9, 2, 4, 4, color("rose"));
            for y in [7, 9, 11] {
                bitmap.rect(5, y, 6, 1, cobalt);
            }
        }
        ItemKind::Screenshot => {
            bitmap.rect(2, 5, 12, 8, paper);
            bitmap.outline(2, 5, 12, 8, ink);
            bitmap.rect(5, 3, 5, 2, paper);
            bitmap.circle(8, 9, 3, cobalt);
            bitmap.circle(8, 9, 1, paper);
            bitmap.rect(11, 6, 2, 1, ink);
        }
        ItemKind::CalendarEvent => {
            bitmap.rect(2, 3, 12, 11, paper);
            bitmap.rect(2, 3, 12, 3, cobalt);
            bitmap.rect(4, 1, 2, 4, paper);
            bitmap.rect(10, 1, 2, 4, paper);
            bitmap.rect(5, 8, 2, 2, cobalt);
            bitmap.rect(9, 8, 2, 2, cobalt);
        }
        ItemKind::Window => {
            bitmap.rect(2, 3, 12, 10, paper);
            bitmap.outline(2, 3, 12, 10, ink);
            bitmap.rect(3, 4, 10, 2, cobalt);
        }
        ItemKind::Sound => {
            bitmap.rect(2, 6, 3, 4, paper);
            for step in 0..4 {
                bitmap.rect(5 + step, 5 - step, 1, 6 + step * 2, paper);
            }
            bitmap.rect(11, 6, 1, 4, paper);
            bitmap.rect(13, 4, 1, 8, paper);
        }
        ItemKind::Alarm => {
            bitmap.circle(8, 9, 6, paper);
            bitmap.circle(8, 9, 4, cobalt);
            bitmap.rect(7, 5, 2, 5, paper);
            bitmap.rect(8, 8, 4, 2, paper);
            bitmap.rect(2, 1, 4, 2, paper);
            bitmap.rect(10, 1, 4, 2, paper);
        }
    }
    bitmap
}

impl IconBitmap {
    fn set(&mut self, x: u32, y: u32, color: Rgb) {
        if x >= self.size || y >= self.size {
            return;
        }
        let offset = ((y * self.size + x) * 4) as usize;
        self.pixels[offset] = color.b;
        self.pixels[offset + 1] = color.g;
        self.pixels[offset + 2] = color.r;
        self.pixels[offset + 3] = 255;
    }

    fn rect(&mut self, x: u32, y: u32, width: u32, height: u32, color: Rgb) {
        let scale = self.size / 16;
        for py in y * scale..(y + height) * scale {
            for px in x * scale..(x + width) * scale {
                self.set(px, py, color);
            }
        }
    }

    fn outline(&mut self, x: u32, y: u32, width: u32, height: u32, color: Rgb) {
        self.rect(x, y, width, 1, color);
        self.rect(x, y + height - 1, width, 1, color);
        self.rect(x, y, 1, height, color);
        self.rect(x + width - 1, y, 1, height, color);
    }

    fn circle(&mut self, cx: u32, cy: u32, radius: u32, color: Rgb) {
        let scale = self.size / 16;
        for y in 0..self.size {
            for x in 0..self.size {
                let dx = x as i32 - (cx * scale + scale / 2) as i32;
                let dy = y as i32 - (cy * scale + scale / 2) as i32;
                let radius = (radius * scale) as i32;
                if dx * dx + dy * dy <= radius * radius {
                    self.set(x, y, color);
                }
            }
        }
    }
}
