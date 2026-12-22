//! ASCII pictures for empty windows. Made from our own drawings with
//! Grainrad (see `art/README.md`); decoration only, so a window that has no
//! room for one simply leaves it out.

use super::{Metrics, Rect, UiTheme};
use crate::{Rgb, TokenSet};

/// Two layers on the same grid: spaces in one leave room for the other.
/// Each file holds a few frames of the same size.
#[derive(Debug, Clone, Copy)]
pub struct Art {
    ink: &'static str,
    rose: &'static str,
    /// The frames in playing order. The last one is the picture at rest.
    order: &'static [usize],
}

/// How long one step of a movement stays on screen.
pub const STEP_MS: u32 = 120;

macro_rules! art {
    ($name:literal, $order:expr) => {
        Art {
            ink: include_str!(concat!("../../art/", $name, ".ink.txt")),
            rose: include_str!(concat!("../../art/", $name, ".rose.txt")),
            order: &$order,
        }
    };
}

/// Mail: a stamped letter slides out of its envelope.
pub const ENVELOPE: Art = art!("envelope", [0, 0, 1, 2, 3, 4]);
/// Preview: the sun comes up in a framed picture of Mount Fuji.
pub const PICTURE: Art = art!("picture", [0, 0, 1, 1, 2, 2, 3, 3, 4]);
/// Media: a record turns.
pub const RECORD: Art = art!("record", [0, 1, 2, 3, 4, 5, 0, 1, 2, 3, 4, 5, 0]);
/// Launcher, nothing found: a cat looks out of the empty box and blinks.
pub const CAT: Art = art!("cat", [0, 0, 0, 1, 2, 2, 2, 2, 2, 3, 2, 2, 2, 3, 2]);

/// Row heights at 96 DPI: smaller is mush, larger is a poster.
const LINE: std::ops::RangeInclusive<i32> = 8..=12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArtLayout {
    pub rect: Rect,
    pub line: i32,
    pub cell: i32,
}

impl Art {
    /// Columns and rows.
    pub fn size(&self) -> (i32, i32) {
        let lines = self.ink.lines().chain(self.rose.lines());
        let columns = lines.map(str::len).max().unwrap_or(0);
        (columns as i32, self.layers(None).0.lines().count() as i32)
    }

    /// Ink and rose at a step of the movement; at rest for `None` and past the end.
    pub fn layers(&self, step: Option<usize>) -> (&'static str, &'static str) {
        let last = self.order[self.order.len() - 1];
        let frame = step.and_then(|step| self.order.get(step)).copied();
        let part = |layer: &'static str| layer.split("~\n").nth(frame.unwrap_or(last));
        (part(self.ink).unwrap_or(""), part(self.rose).unwrap_or(""))
    }

    pub fn steps(&self) -> usize {
        self.order.len()
    }

    /// The largest size that fits, centred in `area`, or `None` without room.
    pub fn layout(&self, area: Rect, dpi: u32) -> Option<ArtLayout> {
        let (columns, rows) = self.size();
        let (wide, high) = (area.right - area.left, area.bottom - area.top);
        let (least, most) = (
            Metrics::scale(*LINE.start(), dpi),
            Metrics::scale(*LINE.end(), dpi),
        );
        // Grainrad's cells are 0.6 as wide as they are high.
        let cell = |line: i32| (line * 3 + 2) / 5;
        let line = (least..=most)
            .rev()
            .find(|&line| cell(line) * columns <= wide && line * rows <= high)?;
        let cell = cell(line);
        let left = area.left + (wide - cell * columns) / 2;
        let top = area.top + (high - line * rows) / 2;
        Some(ArtLayout {
            rect: Rect {
                left,
                top,
                right: left + cell * columns,
                bottom: top + line * rows,
            },
            line,
            cell,
        })
    }
}

/// Ink and rose for a theme. High contrast keeps to the text colour.
pub fn art_colors(theme: UiTheme) -> (Rgb, Rgb) {
    if theme.name == "high-contrast" {
        return (theme.text, theme.text);
    }
    let rose = TokenSet::embedded().palette_color("rose");
    (theme.text_muted, rose.unwrap_or(theme.text_muted))
}
