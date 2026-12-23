//! What the wall, a game's page and the way between them look like.

use super::covers::{Picture, Size};
use super::wall::{rect, Spot, MARGIN};
use super::{Row, State, ADD, BACK, FAST, FAVOURITE, FILTER, PLAY, QUIET, TOP};
use design_tokens::ui::win32::canvas::{button_face, palette, Canvas, Look, CENTER, LEFT};
use design_tokens::ui::win32::smooth::{inset, mix};
use design_tokens::ui::win32::{self};
use design_tokens::ui::Metrics;
use design_tokens::Rgb;
use game_library_core::library::Filter;
use game_library_core::{file_name, Cover, Game};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;

/// The page, in 96-DPI pixels below the top bar.
pub const PAGE_COVER: (i32, i32) = (222, 333);
const WORDS: i32 = MARGIN + PAGE_COVER.0 + 32;
const MOST_ROWS: i32 = 760;
pub const ROWS: i32 = 188;
pub const ROW: i32 = 64;
/// Around a row that is a button, so that it stays inside the card's corners.
pub const ROW_GAP: i32 = 7;
const COVER_RADIUS: i32 = 14;
/// How far a cover is on its way when the wall behind it is gone.
const TURN: f64 = 0.4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Body,
    Bold,
    Small,
    Head,
    Title,
    /// For a name that is too long for `Title`.
    Long,
}

pub struct Fonts([gdi::HFONT; 6]);

impl Fonts {
    pub fn new(dpi: u32) -> Self {
        let sizes = [
            (14, false),
            (14, true),
            (12, false),
            (18, true),
            (40, true),
            (24, true),
        ];
        Self(sizes.map(|(size, bold)| win32::create_font(dpi, size, bold)))
    }

    pub fn get(&self, font: Font) -> gdi::HFONT {
        self.0[font as usize]
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in self.0 {
            unsafe { gdi::DeleteObject(font) };
        }
    }
}

/// `to` when `way` is 1.
fn between(from: RECT, to: RECT, way: f64) -> RECT {
    let one = |from: i32, to: i32| from + (f64::from(to - from) * way).round() as i32;
    RECT {
        left: one(from.left, to.left),
        top: one(from.top, to.top),
        right: one(from.right, to.right),
        bottom: one(from.bottom, to.bottom),
    }
}

fn moved(area: RECT, down: i32) -> RECT {
    RECT {
        top: area.top + down,
        bottom: area.bottom + down,
        ..area
    }
}

/// A picture with round corners that lets what is behind it show there.
fn round_picture(paint: &mut Canvas, area: RECT, picture: &Picture, radius: i32) {
    let all = paint.all;
    let wide = all.right;
    let corners = [
        (area.left, area.top),
        (area.right - radius, area.top),
        (area.left, area.bottom - radius),
        (area.right - radius, area.bottom - radius),
    ]
    .map(|(left, top)| rect(left, top, radius, radius));
    let places = move |corner: RECT| {
        (corner.top.max(0)..corner.bottom.min(all.bottom))
            .flat_map(move |y| (corner.left.max(0)..corner.right.min(wide)).map(move |x| (x, y)))
    };
    let pixels = paint.pixels();
    let behind: Vec<u32> = corners
        .iter()
        .flat_map(|corner| places(*corner))
        .map(|(x, y)| pixels[(y * wide + x) as usize])
        .collect();
    paint.picture(area, &picture.pixels, picture.width, picture.height);
    let pixels = paint.pixels();
    let round = radius as f32;
    let spots = corners.iter().flat_map(|corner| places(*corner));
    for ((x, y), behind) in spots.zip(behind) {
        let (a, b) = (x as f32 + 0.5, y as f32 + 0.5);
        let near = |at: f32, from: i32, to: i32| {
            (from as f32 + round - at)
                .max(at - to as f32 + round)
                .max(0.0)
        };
        let far = near(a, area.left, area.right).hypot(near(b, area.top, area.bottom));
        let cover = (far - round + 0.5).clamp(0.0, 1.0);
        let pixel = &mut pixels[(y * wide + x) as usize];
        *pixel = blend(*pixel, behind, (cover * 256.0) as u32);
    }
}

/// `b` when `part` is 256.
fn blend(a: u32, b: u32, part: u32) -> u32 {
    let rest = 256 - part;
    let two = |mask: u32| (((a & mask) * rest + (b & mask) * part) >> 8) & mask;
    two(0x00FF_00FF) | two(0x0000_FF00)
}

fn play_sign(paint: &mut Canvas, center: (f32, f32), size: f32, color: Rgb) {
    // Moved a little to the right: a triangle weighs more on its flat side.
    let (left, right) = (center.0 - size * 0.42, center.0 + size * 0.62);
    let bounds = rect(
        left as i32 - 1,
        (center.1 - size) as i32,
        (size * 1.2) as i32 + 3,
        (size * 2.0) as i32 + 2,
    );
    let slope = 0.6 * size / (right - left);
    paint.shape(bounds, color, |x, y| {
        let top = (y - center.1).abs() - (right - x) * slope;
        (top * 0.86).max(left - x)
    });
}

/// Three lines with a knob each.
fn settings_sign(paint: &mut Canvas, center: (f32, f32), color: Rgb, behind: Rgb) {
    let one = paint.px(1) as f32;
    for (row, knob) in [(-5.0, 3.0), (0.0, -3.5), (5.0, 1.0)] {
        let y = center.1 + row * one;
        let at = |x: f32| (center.0 + x * one, y);
        paint.stroke(at(-7.0), at(7.0), 1.6 * one, color);
        paint.dot(at(knob), 3.2 * one, behind);
        paint.dot(at(knob), 2.2 * one, color);
    }
}

impl State {
    fn font(&self, font: Font) -> gdi::HFONT {
        self.fonts.get(font)
    }

    /// The best picture there is for a game: its large one, else its small one.
    fn cover_of(&self, key: &str) -> Option<&Picture> {
        [Size::Large, Size::Small]
            .into_iter()
            .find_map(|size| self.pictures.get(&(size, key.to_owned())))
    }

    /// The part of the wall that shows now. `without` stays empty.
    pub fn draw_wall(&self, area: RECT, without: Option<usize>) -> Option<Canvas> {
        let theme = self.theme;
        let mut paint = Canvas::new(area.right, area.bottom, theme, self.dpi)?;
        paint.fill(paint.all, theme.background);
        if self.hero.is_none() && self.order.is_empty() {
            let (title, hint) = self.empty_words();
            let (head, body) = (self.font(Font::Head), self.font(Font::Body));
            paint.empty_state(paint.all, (&title, &hint), head, body);
            return Some(paint);
        }
        let ring = self.ring_shows();
        if let Some(hero) = self.hero {
            self.draw_hero(&mut paint, &self.games[hero], ring);
        }
        for index in self.wall.on_screen(self.scroll, area.bottom) {
            if without != Some(index) {
                self.draw_cover(&mut paint, index, ring);
            }
        }
        Some(paint)
    }

    fn ring(&self, paint: &mut Canvas, area: RECT, radius: i32) {
        let (away, line) = (self.px(4), self.px(2));
        let outer = inset(area, -away);
        let theme = self.theme;
        paint.boxed(
            outer,
            radius + away,
            line,
            theme.background,
            theme.focus_ring,
        );
    }

    fn draw_cover(&self, paint: &mut Canvas, index: usize, ring: bool) {
        let theme = self.theme;
        let game = &self.games[self.order[index]];
        let area = moved(self.wall.cover(index), -self.scroll);
        let radius = self.px(COVER_RADIUS);
        if ring && self.current == Some(Spot::Cover(index)) {
            self.ring(paint, area, radius);
        }
        match self.pictures.get(&(Size::Small, game.key.clone())) {
            Some(picture) => round_picture(paint, area, picture, radius),
            None => paint.round(area, radius, theme.surface_raised),
        }
        if theme.name == "high-contrast" {
            // A dark cover would have no edge on black.
            let line = self.px(1) as f32;
            let (w, h) = (area.right - area.left, area.bottom - area.top);
            let half = (w as f32 / 2.0, h as f32 / 2.0);
            let mid = (area.left as f32 + half.0, area.top as f32 + half.1);
            let round = radius as f32;
            paint.shape(area, theme.border, |x, y| {
                let dx = (x - mid.0).abs() - half.0 + round;
                let dy = (y - mid.1).abs() - half.1 + round;
                let edge = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round;
                (edge + line / 2.0).abs() - line / 2.0
            });
        }
        let hot = matches!(self.hot, Some(Spot::Cover(at) | Spot::CoverPlay(at)) if at == index);
        if hot {
            let play = moved(self.wall.cover_play(index), -self.scroll);
            let on_it = self.hot == Some(Spot::CoverPlay(index));
            let color = mix(
                theme.accent_fill,
                theme.accent_text,
                if on_it { 0.16 } else { 0.0 },
            );
            let center = (
                (play.left + play.right) as f32 / 2.0,
                (play.top + play.bottom) as f32 / 2.0,
            );
            let half = (play.right - play.left) as f32 / 2.0;
            // A line of the page around it keeps it apart from any cover.
            paint.dot(center, half + self.px(2) as f32, theme.background);
            paint.dot(center, half, color);
            play_sign(paint, center, self.px(10) as f32, theme.accent_text);
        }
        let line = |top: i32, height: i32| {
            rect(
                area.left + self.px(2),
                area.bottom + self.px(top),
                area.right - area.left - self.px(4),
                self.px(height),
            )
        };
        paint.text(
            &game.name,
            line(8, 20),
            self.font(Font::Bold),
            theme.text,
            LEFT,
        );
        let below = if self.is_starting(&game.key) {
            "Starting…"
        } else {
            game.source.name()
        };
        paint.text(
            below,
            line(27, 18),
            self.font(Font::Small),
            theme.text_muted,
            LEFT,
        );
    }

    /// A name as large as its place allows.
    fn draw_name(&self, paint: &mut Canvas, name: &str, area: RECT, color: Rgb) {
        let title = self.font(Font::Title);
        if paint.text_width(name, title) <= area.right - area.left {
            paint.text(name, area, title, color, LEFT);
        } else {
            let long = self.font(Font::Long);
            // Two lines of 24 need a little more than one of 40.
            let area = RECT {
                top: area.top - self.px(8),
                bottom: area.bottom + self.px(6),
                ..area
            };
            let one = paint.text_width(name, long) <= area.right - area.left;
            if one {
                paint.text(name, area, long, color, LEFT);
            } else {
                paint.lines(name, area, long, color);
            }
        }
    }

    fn draw_hero(&self, paint: &mut Canvas, game: &Game, ring: bool) {
        let theme = self.theme;
        let up = |area: RECT| moved(area, -self.scroll);
        let all = up(self.wall.hero_area());
        let (words, picture) = self.wall.hero_parts();
        let (words, picture) = (up(words), up(picture));
        let radius = self.px(Metrics::standard().radius_large);
        // Ink on the light page; on the dark one the panel is a lighter sheet.
        let (panel, text, muted) = if theme.name == "light" {
            let (ink, paper) = (palette("ink"), palette("paper"));
            (ink, paper, mix(ink, paper, 0.72))
        } else {
            (theme.surface_raised, theme.text, theme.text_muted)
        };
        let line = if theme.name == "high-contrast" {
            theme.border
        } else {
            panel
        };
        // The panel has the round corners on its left, the picture on its right.
        paint.boxed(all, radius, self.px(1), panel, line);
        if picture.right - picture.left > self.px(40) {
            match self.pictures.get(&(Size::Wide, game.key.clone())) {
                Some(wide) => {
                    round_picture(paint, picture, wide, radius);
                    // Its left side is straight: it meets the panel there.
                    let strip = RECT {
                        right: picture.left + radius,
                        ..picture
                    };
                    straight_left(paint, strip, wide, picture);
                }
                None => {
                    let soft = mix(panel, text, 0.08);
                    paint.round(picture, radius, soft);
                    let left = RECT {
                        right: picture.left + radius,
                        ..picture
                    };
                    paint.fill(left, soft);
                }
            }
        }
        let left = all.left + self.px(30);
        let room = words.right - left - self.px(24);
        let name = rect(left, all.top + self.px(28), room, self.px(52));
        self.draw_name(paint, &game.name, name, text);
        let about = rect(left, all.top + self.px(88), room, self.px(22));
        paint.text(&self.about(game), about, self.font(Font::Body), muted, LEFT);

        let (play, settings) = self.wall.hero_buttons();
        let round = self.px(Metrics::standard().radius);
        for (spot, area) in [
            (Spot::HeroPlay, up(play)),
            (Spot::HeroSettings, up(settings)),
        ] {
            let main = spot == Spot::HeroPlay;
            let (fill, on) = if main {
                (theme.accent_fill, theme.accent_text)
            } else {
                (mix(panel, text, 0.12), text)
            };
            let hot = self.hot == Some(spot);
            let fill = mix(fill, on, if hot { 0.1 } else { 0.0 });
            if ring && self.current == Some(spot) {
                let away = self.px(4);
                paint.boxed(
                    inset(area, -away),
                    round + away,
                    self.px(2),
                    panel,
                    theme.focus_ring,
                );
            }
            let edge = if theme.name == "high-contrast" {
                theme.border
            } else {
                fill
            };
            paint.boxed(area, round, self.px(1), fill, edge);
            let words = if main { "Play" } else { "Game settings" };
            self.sign_and_words(paint, area, main, words, on, fill);
        }
    }

    fn sign_and_words(
        &self,
        paint: &mut Canvas,
        area: RECT,
        play: bool,
        words: &str,
        color: Rgb,
        behind: Rgb,
    ) {
        let font = self.font(Font::Bold);
        let (sign, gap) = (self.px(16), self.px(8));
        let whole = sign + gap + paint.text_width(words, font);
        let left = (area.left + area.right - whole) / 2;
        let center = (
            (left + sign / 2) as f32,
            (area.top + area.bottom) as f32 / 2.0,
        );
        if play {
            play_sign(paint, center, self.px(9) as f32, color);
        } else {
            settings_sign(paint, center, color, behind);
        }
        let words_area = RECT {
            left: left + sign + gap,
            ..area
        };
        paint.text(words, words_area, font, color, LEFT);
    }

    /// Where the large cover is, below the top bar.
    pub fn page_cover(&self) -> RECT {
        let (width, height) = (self.px(PAGE_COVER.0), self.px(PAGE_COVER.1));
        rect(self.px(MARGIN), self.px(14), width, height)
    }

    /// The left side and the width of the words on a page.
    pub fn page_words(&self, width: i32) -> (i32, i32) {
        let left = self.px(WORDS);
        (
            left,
            (width - left - self.px(MARGIN)).min(self.px(MOST_ROWS)),
        )
    }

    /// The page without its buttons. `down` is where the top bar ends.
    pub fn draw_page(&self, paint: &mut Canvas, down: i32, with_cover: bool) {
        let theme = self.theme;
        paint.fill(paint.all, theme.background);
        let Some((page, game)) = self.open_game() else {
            return;
        };
        if with_cover {
            let area = moved(self.page_cover(), down);
            let radius = self.px(COVER_RADIUS);
            match self.cover_of(&game.key) {
                Some(picture) => round_picture(paint, area, picture, radius),
                None => paint.round(area, radius, theme.surface_raised),
            }
        }
        let (left, room) = self.page_words(paint.all.right);
        let line = |top: i32, height: i32| rect(left, down + self.px(top), room, self.px(height));
        self.draw_name(paint, &game.name, line(8, 52), theme.text);
        let about = self.about(game);
        paint.text(
            &about,
            line(66, 22),
            self.font(Font::Body),
            theme.text_muted,
            LEFT,
        );
        if let Some(error) = &page.error {
            paint.text(
                error,
                line(156, 24),
                self.font(Font::Body),
                theme.danger,
                LEFT,
            );
        }
        let rows = self.rows();
        let height = rows.len() as i32 * ROW;
        let card = line(ROWS, height);
        let radius = self.px(Metrics::standard().radius_large);
        let thin = self.px(1);
        paint.boxed(card, radius, thin, theme.surface, theme.border);
        for (index, row) in (0..).zip(&rows) {
            let area = line(ROWS + index * ROW, ROW);
            if index > 0 {
                let side = self.px(20);
                paint.fill(
                    rect(left + side, area.top, room - 2 * side, thin),
                    theme.border,
                );
            }
            // The switches paint their own words: the whole row is the button.
            if matches!(row, Row::Cover | Row::Place) {
                let words = match row {
                    Row::Cover => 220,
                    _ => 160,
                };
                let area = RECT {
                    right: area.right - self.px(words),
                    ..area
                };
                self.row_words(paint, *row, area);
            }
        }
    }

    fn row_words(&self, paint: &mut Canvas, row: Row, area: RECT) {
        let Some((page, game)) = self.open_game() else {
            return;
        };
        let (title, hint) = match row {
            Row::Fast => {
                let hint = match page.exe.as_deref().map(file_name) {
                    Some(exe) => format!("Windows runs {exe} on it every time."),
                    None => "Looking for the game's program…".to_owned(),
                };
                ("Fast graphics card", hint)
            }
            Row::Quiet => {
                let hint = "Notifications and background work wait until you stop.";
                ("Quiet while playing", hint.to_owned())
            }
            Row::Cover => {
                let hint = match self.saved.about(&game.key).cover {
                    Some(file) => format!("Your picture, {}.", file_name(&file)),
                    None if game.cover == Cover::None => {
                        "No cover found, so this one is drawn.".to_owned()
                    }
                    None => "Found automatically.".to_owned(),
                };
                ("Cover picture", hint)
            }
            Row::Place => ("On this PC", game.folder.clone()),
        };
        let left = area.left + self.px(20);
        let width = area.right - left;
        let line =
            |top: i32, height: i32| rect(left, area.top + self.px(top), width, self.px(height));
        let theme = self.theme;
        paint.text(title, line(12, 20), self.font(Font::Bold), theme.text, LEFT);
        paint.text(
            &hint,
            line(33, 18),
            self.font(Font::Small),
            theme.text_muted,
            LEFT,
        );
    }

    /// The face of one of the window's own buttons.
    pub fn face(&self, item: &controls::DRAWITEMSTRUCT) -> Option<Canvas> {
        let theme = self.theme;
        let id = item.CtlID as i32;
        let radius = Metrics::standard().radius;
        if [FAST, QUIET].contains(&id) {
            let look = Look::Quiet;
            let (mut paint, _) = button_face(item, look, radius, theme.surface, theme, self.dpi)?;
            let on = if id == FAST {
                self.open_game()?.0.fast
            } else {
                !self.saved.about(&self.open_game()?.1.key).loud
            };
            let row = if id == FAST { Row::Fast } else { Row::Quiet };
            let all = paint.all;
            // The button is a little smaller than its row.
            let area = RECT {
                left: -self.px(ROW_GAP),
                top: -self.px(ROW_GAP),
                right: all.right - self.px(77),
                ..all
            };
            self.row_words(&mut paint, row, area);
            paint.switch((all.right - self.px(33), all.bottom / 2), on);
            return Some(paint);
        }
        let about = self
            .open_game()
            .map(|(_, game)| self.saved.about(&game.key))
            .unwrap_or_default();
        let (look, radius, behind) = match id {
            PLAY => (Look::Primary, radius, theme.background),
            FAVOURITE if about.favourite => (Look::Pastel("butter"), radius, theme.background),
            BACK => (Look::Quiet, radius, theme.background),
            _ if id >= FILTER => {
                let on = self.filters.get((id - FILTER) as usize);
                let on = on.is_some_and(|(filter, _)| *filter == self.filter);
                let look = match (on, theme.name) {
                    (true, "high-contrast") => Look::Primary,
                    (true, _) => Look::Pastel("sky"),
                    _ => Look::Quiet,
                };
                (look, 18, theme.background)
            }
            super::PICK | super::UNPICK | super::PLACE => (Look::Soft, radius, theme.surface),
            _ => (Look::Soft, radius, theme.background),
        };
        let (mut paint, color) = button_face(item, look, radius, behind, theme, self.dpi)?;
        let all = paint.all;
        match id {
            PLAY => {
                let fill = theme.accent_fill;
                self.sign_and_words(&mut paint, all, true, "Play", color, fill);
            }
            BACK => {
                let one = self.px(1) as f32;
                let (x, y) = (16.0 * one, all.bottom as f32 / 2.0);
                let (tip, far) = ((x - 3.0 * one, y), 5.0 * one);
                paint.stroke(tip, (tip.0 + far, y - far), 1.8 * one, color);
                paint.stroke(tip, (tip.0 + far, y + far), 1.8 * one, color);
                let words = RECT {
                    left: self.px(30),
                    ..all
                };
                paint.text("All games", words, self.font(Font::Bold), color, LEFT);
            }
            ADD => paint.text("Add a game", all, self.font(Font::Bold), color, CENTER),
            _ => {
                let words = match self.filters.get((id - FILTER) as usize) {
                    Some((_, words)) if id >= FILTER => words.clone(),
                    _ => self.words_on(id),
                };
                let on = look == Look::Pastel("sky") || look == Look::Primary;
                let font = if on || id < FILTER {
                    Font::Bold
                } else {
                    Font::Body
                };
                paint.text(&words, all, self.font(font), color, CENTER);
            }
        }
        Some(paint)
    }

    /// The page as it will be, buttons and all, for the way there and back.
    fn whole_page(&self, area: RECT, with_cover: bool) -> Option<Canvas> {
        let mut paint = Canvas::new(area.right, area.bottom, self.theme, self.dpi)?;
        self.draw_page(&mut paint, 0, with_cover);
        for (hwnd, id, place) in self.page_places(area.right) {
            if id == BACK {
                continue;
            }
            let (width, height) = (place.right - place.left, place.bottom - place.top);
            let item = still_button(hwnd, id, width, height);
            if let Some(mut face) = self.face(&item) {
                let place = moved(place, -self.px(TOP));
                paint.picture(place, face.pixels(), width, height);
            }
        }
        Some(paint)
    }

    /// Both ends of the way between the wall and a page.
    pub fn flight_ends(&self, area: RECT, cover: Option<usize>) -> Option<Flight> {
        let from = cover.map(|index| moved(self.wall.cover(index), -self.scroll));
        let wall = self.draw_wall(area, cover)?.pixels().to_vec();
        let page = self.whole_page(area, cover.is_none())?.pixels().to_vec();
        Some(Flight {
            area,
            cover: from,
            wall,
            page,
        })
    }

    /// One picture on the way: `way` is 0 at the wall and 1 at the page.
    pub fn draw_flight(&self, flight: &Flight, way: f64) -> Option<Canvas> {
        let area = flight.area;
        let mut paint = Canvas::new(area.right, area.bottom, self.theme, self.dpi)?;
        // The wall goes first and the page comes after it: both at once would
        // be two texts on top of each other.
        let (ends, part) = if way < TURN {
            (&flight.wall, 1.0 - way / TURN)
        } else {
            (&flight.page, (way - TURN) / (1.0 - TURN))
        };
        let part = (part * 256.0) as u32;
        paint.fill(paint.all, self.theme.background);
        for (pixel, end) in paint.pixels().iter_mut().zip(ends) {
            *pixel = blend(*pixel, *end, part);
        }
        if let (Some(from), Some((_, game))) = (flight.cover, self.open_game()) {
            if let Some(picture) = self.cover_of(&game.key) {
                let place = between(from, self.page_cover(), way);
                round_picture(&mut paint, place, picture, self.px(COVER_RADIUS));
            }
        }
        Some(paint)
    }

    fn empty_words(&self) -> (String, String) {
        let words = |title: &str, hint: &str| (title.to_owned(), hint.to_owned());
        if self.games.is_empty() && self.scanning {
            words("Looking for your games", "This takes a moment.")
        } else if !self.query.is_empty() {
            let title = format!("No game called “{}”", self.query);
            (title, "Try fewer letters, or another button above.".into())
        } else if self.filter != Filter::All {
            words("Nothing here now", "Your other games are under All.")
        } else {
            words(
                "No games yet",
                "Install one with any launcher, or press “Add a game” for a program of your own.",
            )
        }
    }
}

/// The pixels of a picture's left strip again, without round corners.
fn straight_left(paint: &mut Canvas, strip: RECT, picture: &Picture, whole: RECT) {
    let wide = paint.all.right;
    let bottom = paint.all.bottom;
    let (w, h) = (whole.right - whole.left, whole.bottom - whole.top);
    let pixels = paint.pixels();
    for y in strip.top.max(0)..strip.bottom.min(bottom) {
        for x in strip.left.max(0)..strip.right.min(wide) {
            let from_x = (x - whole.left) * picture.width / w;
            let from_y = (y - whole.top) * picture.height / h;
            let at = (from_y * picture.width + from_x) as usize;
            pixels[(y * wide + x) as usize] = picture.pixels[at];
        }
    }
}

pub struct Flight {
    area: RECT,
    /// `None` when the game has no cover on the wall now.
    cover: Option<RECT>,
    wall: Vec<u32>,
    page: Vec<u32>,
}

fn still_button(hwnd: HWND, id: i32, width: i32, height: i32) -> controls::DRAWITEMSTRUCT {
    controls::DRAWITEMSTRUCT {
        CtlType: controls::ODT_BUTTON,
        CtlID: id as u32,
        itemID: 0,
        itemAction: 0,
        itemState: 0,
        hwndItem: hwnd,
        hDC: std::ptr::null_mut(),
        rcItem: rect(0, 0, width, height),
        itemData: 0,
    }
}
