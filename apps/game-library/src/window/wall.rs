//! Where everything is on the wall. Only sums; nothing is drawn here.

use windows_sys::Win32::Foundation::RECT;

/// In 96-DPI pixels. A cover is at least this large, and grows until its row
/// is full.
const COVER: (i32, i32) = (164, 246);
pub const MARGIN: i32 = 28;
const HERO: i32 = 216;
const NAMES: i32 = 48;
const GAP: i32 = 24;

/// What can be pointed at, or reached with the arrow keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Play, for the game at the top.
    HeroPlay,
    HeroSettings,
    /// A cover, by its place on the wall.
    Cover(usize),
    /// The round button on a cover.
    CoverPlay(usize),
}

pub struct Wall {
    width: i32,
    dpi: u32,
    pub hero: bool,
    /// Covers below the hero.
    pub count: usize,
}

pub fn rect(left: i32, top: i32, width: i32, height: i32) -> RECT {
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

pub fn holds(area: &RECT, x: i32, y: i32) -> bool {
    (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
}

impl Wall {
    pub fn new(width: i32, dpi: u32, hero: bool, count: usize) -> Self {
        Self {
            width,
            dpi,
            hero,
            count,
        }
    }

    fn px(&self, value: i32) -> i32 {
        design_tokens::ui::Metrics::scale(value, self.dpi)
    }

    pub fn columns(&self) -> usize {
        let room = self.width - 2 * self.px(MARGIN) + self.px(GAP);
        (room / self.px(COVER.0 + GAP)).max(1) as usize
    }

    pub fn hero_area(&self) -> RECT {
        let side = self.px(MARGIN);
        let width = (self.width - 2 * side).max(self.px(COVER.0));
        rect(side, self.px(4), width, self.px(HERO))
    }

    /// The dark part with the words, and the picture beside it.
    pub fn hero_parts(&self) -> (RECT, RECT) {
        let all = self.hero_area();
        let middle = (all.left + self.px(440)).min(all.right);
        (
            RECT {
                right: middle,
                ..all
            },
            RECT {
                left: middle,
                ..all
            },
        )
    }

    pub fn hero_buttons(&self) -> (RECT, RECT) {
        let all = self.hero_area();
        let (left, top) = (all.left + self.px(30), all.top + self.px(128));
        let high = self.px(44);
        let play = rect(left, top, self.px(104), high);
        let settings = rect(play.right + self.px(12), top, self.px(172), high);
        (play, settings)
    }

    pub fn cover_size(&self) -> (i32, i32) {
        let columns = self.columns() as i32;
        let room = self.width - 2 * self.px(MARGIN) - (columns - 1) * self.px(GAP);
        let width = (room / columns).max(1);
        (width, width * COVER.1 / COVER.0)
    }

    pub fn row_height(&self) -> i32 {
        self.cover_size().1 + self.px(NAMES + GAP)
    }

    fn covers_top(&self) -> i32 {
        self.px(4 + if self.hero { HERO + 24 } else { 0 })
    }

    pub fn cover(&self, index: usize) -> RECT {
        let columns = self.columns();
        let (width, height) = self.cover_size();
        let room = self.width - 2 * self.px(MARGIN) - width;
        let column = (index % columns) as i32;
        // Pixels that cannot be shared evenly go between the covers.
        let left = match columns as i32 - 1 {
            0 => 0,
            last => room * column / last,
        };
        let top = self.covers_top() + (index / columns) as i32 * self.row_height();
        rect(self.px(MARGIN) + left, top, width, height)
    }

    pub fn cover_play(&self, index: usize) -> RECT {
        let cover = self.cover(index);
        let side = self.px(44);
        let away = self.px(10);
        rect(
            cover.right - side - away,
            cover.bottom - side - away,
            side,
            side,
        )
    }

    pub fn height(&self) -> i32 {
        let rows = self.count.div_ceil(self.columns()) as i32;
        self.covers_top() + rows * self.row_height()
    }

    /// The covers that show in a window `height` tall, scrolled to `scroll`.
    pub fn on_screen(&self, scroll: i32, height: i32) -> std::ops::Range<usize> {
        let row = self.row_height();
        let above = ((scroll - self.covers_top()) / row).max(0) as usize;
        let below = ((scroll + height - self.covers_top()) / row + 1).max(0) as usize;
        let columns = self.columns();
        (above * columns).min(self.count)..(below * columns).min(self.count)
    }

    pub fn at(&self, x: i32, y: i32) -> Option<Spot> {
        if self.hero {
            let (play, settings) = self.hero_buttons();
            if holds(&play, x, y) {
                return Some(Spot::HeroPlay);
            }
            if holds(&settings, x, y) {
                return Some(Spot::HeroSettings);
            }
        }
        (0..self.count).find_map(|index| {
            // The name below belongs to the cover.
            let mut area = self.cover(index);
            area.bottom += self.px(NAMES);
            if !holds(&area, x, y) {
                None
            } else if holds(&self.cover_play(index), x, y) {
                Some(Spot::CoverPlay(index))
            } else {
                Some(Spot::Cover(index))
            }
        })
    }

    pub fn area(&self, spot: Spot) -> RECT {
        match spot {
            Spot::HeroPlay => self.hero_buttons().0,
            Spot::HeroSettings => self.hero_buttons().1,
            Spot::Cover(index) | Spot::CoverPlay(index) => {
                let mut area = self.cover(index);
                area.bottom += self.px(NAMES);
                area
            }
        }
    }

    pub fn first(&self) -> Option<Spot> {
        if self.hero {
            Some(Spot::HeroPlay)
        } else {
            (self.count > 0).then_some(Spot::Cover(0))
        }
    }

    /// Where an arrow key goes from `spot`: `across` and `down` are -1, 0 or 1.
    pub fn next(&self, spot: Spot, across: i32, down: i32) -> Spot {
        let columns = self.columns();
        let last = self.count.wrapping_sub(1);
        let to = match (spot, across, down) {
            (Spot::HeroPlay, 1, _) => Spot::HeroSettings,
            (Spot::HeroSettings, -1, _) => Spot::HeroPlay,
            (Spot::HeroPlay, _, 1) | (Spot::HeroSettings, 1, _) => Spot::Cover(0),
            (Spot::HeroSettings, _, 1) => Spot::Cover(1.min(last)),
            (Spot::Cover(0), -1, _) if self.hero => Spot::HeroSettings,
            (Spot::Cover(index), _, -1) if index < columns && self.hero => Spot::HeroPlay,
            (Spot::Cover(index), -1, _) => Spot::Cover(index.saturating_sub(1)),
            (Spot::Cover(index), 1, _) => Spot::Cover((index + 1).min(last)),
            (Spot::Cover(index), _, -1) if index >= columns => Spot::Cover(index - columns),
            // From a full row to a shorter last one: its end.
            (Spot::Cover(index), _, 1) if index / columns < last / columns => {
                Spot::Cover((index + columns).min(last))
            }
            (spot, ..) => spot,
        };
        match to {
            Spot::Cover(_) if self.count == 0 => spot,
            to => to,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_fill_the_width_and_can_be_hit() {
        for width in [500, 1088, 1700] {
            let wall = Wall::new(width, 96, true, 20);
            let last = wall.cover(wall.columns() - 1);
            assert_eq!(last.right, width - MARGIN, "{width}");
            for index in 0..20 {
                let area = wall.cover(index);
                let found = wall.at(area.left + 5, area.top + 5);
                assert_eq!(found, Some(Spot::Cover(index)));
            }
            assert_eq!(wall.on_screen(0, wall.height()), 0..20);
            let second = wall.cover(wall.columns()).top;
            assert_eq!(
                wall.on_screen(second, 10),
                wall.columns()..2 * wall.columns()
            );
            let play = wall.cover_play(3);
            assert_eq!(
                wall.at(play.left + 1, play.top + 1),
                Some(Spot::CoverPlay(3))
            );
        }
    }

    #[test]
    fn arrow_keys_reach_everything_and_never_leave() {
        // Five beside each other, then two.
        let wall = Wall::new(1000, 96, true, 7);
        assert_eq!(wall.columns(), 5);
        let go = |from, across, down| wall.next(from, across, down);
        assert_eq!(go(Spot::HeroPlay, 0, 1), Spot::Cover(0));
        assert_eq!(go(Spot::Cover(0), -1, 0), Spot::HeroSettings);
        assert_eq!(go(Spot::Cover(4), 0, 1), Spot::Cover(6));
        assert_eq!(go(Spot::Cover(6), 0, 1), Spot::Cover(6));
        assert_eq!(go(Spot::Cover(6), 1, 0), Spot::Cover(6));
        assert_eq!(go(Spot::Cover(6), 0, -1), Spot::Cover(1));
        let bare = Wall::new(1000, 96, true, 0);
        assert_eq!(bare.next(Spot::HeroPlay, 0, 1), Spot::HeroPlay);
        assert_eq!(bare.next(Spot::HeroSettings, 0, 1), Spot::HeroSettings);
    }
}
