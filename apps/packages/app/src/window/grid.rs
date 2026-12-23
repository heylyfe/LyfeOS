//! Where everything is on the shelves. Only sums; nothing is drawn here.

use design_tokens::ui::Metrics;
use windows_sys::Win32::Foundation::RECT;

/// In 96-DPI pixels.
pub const MARGIN: i32 = 28;
const HERO: i32 = 264;
const CARD: (i32, i32) = (300, 84);
const GAP: i32 = 12;
const HEAD: i32 = 44;
/// Between two shelves.
const APART: i32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Hero,
    /// By its place in [`Grid::cards`].
    Card(usize),
}

#[derive(Default)]
pub struct Grid {
    pub hero: Option<RECT>,
    /// Each shelf's name.
    pub heads: Vec<RECT>,
    /// Each card with its shelf and its place there.
    pub cards: Vec<(RECT, usize, usize)>,
    pub height: i32,
    columns: usize,
}

pub fn rect(left: i32, top: i32, width: i32, height: i32) -> RECT {
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

fn holds(area: &RECT, x: i32, y: i32) -> bool {
    (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
}

impl Grid {
    /// `shelves` has how many cards each shelf has. With `short`, a shelf has
    /// two rows at most.
    pub fn new(width: i32, dpi: u32, hero: bool, shelves: &[usize], short: bool) -> Self {
        let px = |value: i32| Metrics::scale(value, dpi);
        let room = (width - 2 * px(MARGIN)).max(px(CARD.0));
        let columns = ((room + px(GAP)) / px(CARD.0 + GAP)).max(1);
        let mut top = px(4);
        let hero = hero.then(|| {
            let area = rect(px(MARGIN), top, room, px(HERO));
            top = area.bottom + px(APART);
            area
        });
        let (mut heads, mut cards) = (Vec::new(), Vec::new());
        for (shelf, count) in shelves.iter().enumerate() {
            heads.push(rect(px(MARGIN), top, room, px(HEAD)));
            top += px(HEAD);
            let most = if short { 2 * columns as usize } else { *count };
            let count = (*count).min(most) as i32;
            for index in 0..count {
                // Pixels that cannot be shared evenly go between the cards.
                let edge = |column: i32| column * (room + px(GAP)) / columns;
                let (column, row) = (index % columns, index / columns);
                let left = px(MARGIN) + edge(column);
                let width = edge(column + 1) - edge(column) - px(GAP);
                let area = rect(left, top + row * px(CARD.1 + GAP), width, px(CARD.1));
                cards.push((area, shelf, index as usize));
            }
            top += (count + columns - 1) / columns * px(CARD.1 + GAP) + px(APART);
        }
        Self {
            hero,
            heads,
            cards,
            height: top,
            columns: columns as usize,
        }
    }

    pub fn at(&self, x: i32, y: i32) -> Option<Spot> {
        if self.hero.is_some_and(|hero| holds(&hero, x, y)) {
            return Some(Spot::Hero);
        }
        let index = self.cards.iter().position(|(area, ..)| holds(area, x, y));
        index.map(Spot::Card)
    }

    pub fn area(&self, spot: Spot) -> RECT {
        match spot {
            Spot::Hero => self.hero,
            Spot::Card(index) => self.cards.get(index).map(|(area, ..)| *area),
        }
        .unwrap_or_default()
    }

    pub fn first(&self) -> Option<Spot> {
        let card = (!self.cards.is_empty()).then_some(Spot::Card(0));
        self.hero.map(|_| Spot::Hero).or(card)
    }

    pub fn last(&self) -> Option<Spot> {
        let last = self.cards.len().checked_sub(1).map(Spot::Card);
        last.or(self.first())
    }

    /// Where an arrow key goes: `across` and `down` are -1, 0 or 1.
    pub fn next(&self, spot: Spot, across: i32, down: i32) -> Spot {
        let Spot::Card(index) = spot else {
            let on = across + down > 0 && !self.cards.is_empty();
            return if on { Spot::Card(0) } else { spot };
        };
        let to = if across != 0 {
            index.checked_add_signed(across as isize)
        } else {
            let (_, _, place) = self.cards[index];
            let column = place % self.columns;
            let row = |index: &usize| self.cards[*index].0.top;
            let here = row(&index);
            // The nearest card in the row above or below, on any shelf.
            let all = 0..self.cards.len();
            let near = if down > 0 {
                all.clone().find(|other| row(other) > here)
            } else {
                all.clone().rev().find(|other| row(other) < here)
            };
            near.and_then(|near| {
                let same = all.filter(|other| row(other) == row(&near));
                same.min_by_key(|other| (self.cards[*other].2 % self.columns).abs_diff(column))
            })
        };
        match to {
            Some(to) if to < self.cards.len() => Spot::Card(to),
            None if self.hero.is_some() && across + down < 0 => Spot::Hero,
            _ => spot,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_fill_the_width_and_keys_reach_all_of_them() {
        for width in [500, 1088, 1700] {
            let grid = Grid::new(width, 96, true, &[7, 0, 30], true);
            let right = grid.cards.iter().map(|(area, ..)| area.right).max();
            assert_eq!(right, Some(width - MARGIN), "{width}");
            for (index, (area, ..)) in grid.cards.iter().enumerate() {
                assert_eq!(grid.at(area.left, area.top), Some(Spot::Card(index)));
            }
        }
        // Three beside each other: 7 cards end in a row of one.
        let grid = Grid::new(1000, 96, true, &[7, 5], false);
        assert_eq!(grid.next(Spot::Hero, 0, 1), Spot::Card(0));
        assert_eq!(grid.next(Spot::Card(1), 0, -1), Spot::Hero);
        assert_eq!(grid.next(Spot::Card(0), -1, 0), Spot::Hero);
        assert_eq!(grid.next(Spot::Card(5), 0, 1), Spot::Card(6));
        assert_eq!(grid.next(Spot::Card(6), 0, 1), Spot::Card(7));
        assert_eq!(grid.next(Spot::Card(9), 0, -1), Spot::Card(6));
        assert_eq!(grid.next(Spot::Card(11), 1, 0), Spot::Card(11));
        assert_eq!(grid.next(Spot::Card(11), 0, 1), Spot::Card(11));
        assert_eq!(Grid::new(1000, 96, false, &[0], false).first(), None);
    }
}
