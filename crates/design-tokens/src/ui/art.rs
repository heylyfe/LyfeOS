//! ASCII pictures for empty windows. Made from our own drawings with
//! Grainrad (see `art/README.md`); decoration only, so a window that has no
//! room for one simply leaves it out.

use super::{Metrics, Rect, UiTheme};
use crate::{Rgb, TokenSet};

/// Two layers on the same grid: spaces in one leave room for the other.
#[derive(Debug, Clone, Copy)]
pub struct Art {
    pub ink: &'static str,
    pub rose: &'static str,
}

macro_rules! art {
    ($name:literal) => {
        Art {
            ink: include_str!(concat!("../../art/", $name, ".ink.txt")),
            rose: include_str!(concat!("../../art/", $name, ".rose.txt")),
        }
    };
}

/// A paper crane, for letters.
pub const CRANE: Art = art!("crane");
/// A folding fan with a red sun, for something to unfold and look at.
pub const FAN: Art = art!("fan");
/// A glass wind bell, for sound.
pub const BELL: Art = art!("bell");
/// A sleeping cat, for nothing to do yet.
pub const CAT: Art = art!("cat");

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
        let lines = || self.ink.lines().chain(self.rose.lines());
        let columns = lines().map(str::len).max().unwrap_or(0);
        (columns as i32, self.ink.lines().count() as i32)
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
