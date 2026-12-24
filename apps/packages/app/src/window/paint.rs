//! What the shelves and the pages look like.

use super::grid::{rect, Spot, MARGIN};
use super::pictures::Key;
use super::{maker, Entry, Page, State, What, BACK, FILE, GET, GITHUB, MOST_FILES, PAGE_TOP, TAB};
use crate::store::coding;
use crate::store::github;
use crate::store::github::Release;
use crate::store::index::App;
use crate::store::manifest::Details;
use crate::store::shelves::{self, KINDS};
use design_tokens::ui::win32::canvas::{button_face, palette, Canvas, Look, CENTER, LEFT};
use design_tokens::ui::win32::smooth::{inset, mix};
use design_tokens::ui::win32::{self};
use design_tokens::ui::Metrics;
use design_tokens::Rgb;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;

/// In 96-DPI pixels.
pub const CARD_ICON: i32 = 52;
pub const HERO_ICON: i32 = 72;
pub const PAGE_ICON: i32 = 96;
/// Where a page's screenshots start.
const STRIP: i32 = PAGE_TOP + 150;
const FACTS: i32 = 300;
const FACT: i32 = 32;
const FILE_ROW: i32 = 60;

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
            (20, true),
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

fn moved(area: RECT, down: i32) -> RECT {
    RECT {
        top: area.top + down,
        bottom: area.bottom + down,
        ..area
    }
}

/// Our own colour for an app without an icon. It never changes.
fn color_of(name: &str) -> &'static str {
    let sum = name.bytes().fold(7u32, |sum, byte| {
        sum.wrapping_mul(31).wrapping_add(byte.into())
    });
    let colors = ["peach", "sky", "sakura", "butter", "mint", "lilac"];
    colors[sum as usize % colors.len()]
}

impl State {
    fn font(&self, font: Font) -> gdi::HFONT {
        self.fonts.get(font)
    }

    /// The part of the shelves that shows now.
    pub fn draw_wall(&self, area: RECT) -> Option<Canvas> {
        let theme = self.theme;
        let mut paint = Canvas::new(area.right, area.bottom, theme, self.dpi)?;
        paint.fill(paint.all, theme.background);
        if self.grid.first().is_none() {
            let (title, hint) = self.empty_words();
            let (head, body) = (self.font(Font::Head), self.font(Font::Body));
            paint.empty_state(paint.all, (&title, &hint), head, body);
            return Some(paint);
        }
        let ring = self.ring_shows();
        self.draw_hero(&mut paint, ring);
        for (head, shelf) in self.grid.heads.iter().zip(&self.shelves) {
            let head = moved(*head, -self.scroll);
            if head.bottom > 0 && head.top < area.bottom {
                paint.text(&shelf.title, head, self.font(Font::Head), theme.text, LEFT);
            }
        }
        for (index, (card, ..)) in self.grid.cards.iter().enumerate() {
            let card = moved(*card, -self.scroll);
            if card.bottom > 0 && card.top < area.bottom {
                self.draw_card(&mut paint, index, card, ring);
            }
        }
        Some(paint)
    }

    fn draw_card(&self, paint: &mut Canvas, index: usize, area: RECT, ring: bool) {
        let spot = Spot::Card(index);
        let Some(entry) = self.entry_at(spot) else {
            return;
        };
        let theme = self.theme;
        let radius = self.px(Metrics::standard().radius_large);
        if ring && self.current == Some(spot) {
            self.ring(paint, area, radius);
        }
        let hot = if self.hot == Some(spot) { 0.06 } else { 0.0 };
        let fill = mix(theme.surface, theme.text, hot);
        paint.boxed(area, radius, self.px(1), fill, theme.border);
        let tool = match entry {
            Entry::App(index) if self.coding => coding::find(&self.catalog.apps[index].id),
            _ => None,
        };
        let (icon, side) = (self.px(CARD_ICON), self.px(16));
        let place = rect(area.left + side, area.top + side, icon, icon);
        let (name, below, here) = match entry {
            Entry::App(index) => {
                let app = &self.catalog.apps[index];
                let words = shelves::words(&app.id).map(str::to_string);
                let below = words.unwrap_or_else(|| maker(&app.id).replace('-', " "));
                match tool {
                    Some(tool) => {
                        let below = self.tool_words(tool.id).into();
                        (tool.name, below, self.has_tool(tool.id))
                    }
                    None => (app.name.as_str(), below, self.is_here(&app.id)),
                }
            }
            Entry::Repo(index) => {
                let repo = &self.repos[index];
                let stars = github::stars(repo.stars);
                let below = if let Some(words) = repo.words() {
                    words.into()
                } else if repo.about.is_empty() {
                    format!("{stars} stars")
                } else {
                    format!("{stars} stars. {}", repo.about)
                };
                (repo.name(), below, false)
            }
            Entry::Coding => return,
        };
        self.draw_icon(paint, place, self.icon_address(entry), name);
        let left = place.right + self.px(14);
        let right = area.right - self.px(if here || tool.is_some() { 48 } else { 16 });
        let line = |top: i32| rect(left, area.top + self.px(top), right - left, self.px(20));
        paint.text(name, line(22), self.font(Font::Bold), theme.text, LEFT);
        let small = self.font(Font::Small);
        paint.text(&below, line(42), small, theme.text_muted, LEFT);
        if here {
            let center = (
                (area.right - self.px(28)) as f32,
                (area.top + area.bottom) as f32 / 2.0,
            );
            self.draw_check(paint, center);
        } else if let Some(tool) = tool {
            self.draw_tick(paint, area, self.is_ticked(tool.id));
        }
    }

    fn draw_check(&self, paint: &mut Canvas, center: (f32, f32)) {
        let one = self.px(1) as f32;
        let (back, front) = if self.theme.name == "high-contrast" {
            (self.theme.text, self.theme.background)
        } else {
            (palette("mint"), palette("ink"))
        };
        paint.dot(center, 11.0 * one, back);
        self.draw_mark(paint, center, front);
    }

    pub fn draw_mark(&self, paint: &mut Canvas, (x, y): (f32, f32), front: Rgb) {
        let one = self.px(1) as f32;
        let low = (x - one, y + 3.5 * one);
        paint.stroke((x - 4.5 * one, y), low, 1.8 * one, front);
        paint.stroke(low, (x + 5.0 * one, y - 3.5 * one), 1.8 * one, front);
    }

    /// An app's own icon, or its first letter on a colour of ours.
    fn draw_icon(&self, paint: &mut Canvas, area: RECT, address: Option<String>, name: &str) {
        let side = area.right - area.left;
        let theme = self.theme;
        let address = address.filter(|address| !address.is_empty());
        let mut none = address.is_none();
        if let Some(address) = address {
            match self.pictures.get(&Key::icon(address, side)) {
                // A photo or another full square.
                Some(Some(pixels)) if pixels.iter().all(|pixel| pixel >> 24 == 0xFF) => {
                    return paint.round_picture(area, pixels, (side, side), side / 4);
                }
                Some(Some(pixels)) => {
                    return paint.see_through(area.left, area.top, pixels, side);
                }
                Some(None) => none = true,
                None => {}
            }
        }
        if !none {
            // An empty place until it arrives, and no letter that changes.
            return paint.round(area, side / 4, theme.surface_raised);
        }
        let ink = paint.pastel(area, 13, color_of(name));
        let letter = name.chars().find(|c| c.is_alphanumeric());
        let letter = letter.map_or("?".into(), |c| c.to_uppercase().to_string());
        let font = if side > self.px(80) {
            Font::Title
        } else {
            Font::Long
        };
        paint.text(&letter, area, self.font(font), ink, CENTER);
    }

    /// Each kind has its own, on its tab and its large panel.
    fn tab_color(&self) -> &'static str {
        let kind = self.tab.checked_sub(1).and_then(|kind| KINDS.get(kind));
        kind.map_or("sky", |kind| kind.pick.color)
    }

    fn ring(&self, paint: &mut Canvas, area: RECT, radius: i32) {
        let (away, line) = (self.px(4), self.px(2));
        let theme = self.theme;
        paint.boxed(
            inset(area, -away),
            radius + away,
            line,
            theme.background,
            theme.focus_ring,
        );
    }

    /// A name as large as its place allows, in one line or two.
    fn draw_name(&self, paint: &mut Canvas, name: &str, area: RECT, color: Rgb) {
        let room = area.right - area.left;
        for font in [Font::Title, Font::Long] {
            if paint.text_width(name, self.font(font)) <= room {
                return paint.text(name, area, self.font(font), color, LEFT);
            }
        }
        // Two lines of 24 need a little more than one of 40.
        let area = RECT {
            top: area.top - self.px(10),
            bottom: area.bottom + self.px(6),
            ..area
        };
        paint.lines(name, area, self.font(Font::Long), color);
    }

    /// Where the picture at the top is: the right part of its panel.
    fn hero_picture(&self, hero: RECT) -> RECT {
        let away = self.px(16);
        RECT {
            left: hero.left + (hero.right - hero.left) * 52 / 100,
            top: hero.top + away,
            right: hero.right - away,
            bottom: hero.bottom - away,
        }
    }

    pub fn hero_screen(&self) -> Option<Key> {
        let (_, app) = self.hero()?;
        let area = self.hero_picture(self.grid.hero?);
        Some(Key {
            address: self.album.screens(&app.id).first()?.to_string(),
            width: area.right - area.left,
            height: area.bottom - area.top,
        })
    }

    fn draw_hero(&self, paint: &mut Canvas, ring: bool) {
        let Some(area) = self.grid.hero else {
            return;
        };
        let app = self.hero();
        let color = app.map_or(self.tab_color(), |(pick, _)| pick.color);
        let up = moved(area, -self.scroll);
        if up.bottom <= 0 {
            return;
        }
        let theme = self.theme;
        let radius = Metrics::standard().radius_large;
        if ring && self.current == Some(Spot::Hero) {
            self.ring(paint, up, self.px(radius));
        }
        let ink = paint.pastel(up, radius, color);
        let picture = self.hero_picture(up);
        let screen = self.hero_screen();
        let screen = screen.and_then(|key| Some((self.pictures.get(&key)?.as_ref()?, key)));
        if let Some((pixels, key)) = screen {
            paint.round_picture(picture, pixels, (key.width, key.height), self.px(12));
        }
        let left = up.left + self.px(30);
        let room = picture.left - left - self.px(24);
        let line = |top: i32, height: i32| rect(left, up.top + self.px(top), room, self.px(height));
        let action = if let Some((pick, app)) = app {
            let icon = self.px(HERO_ICON);
            let place = rect(left, up.top + self.px(28), icon, icon);
            self.draw_icon(paint, place, self.app_icon(&app.id), &app.name);
            self.draw_name(paint, &app.name, line(108, 48), ink);
            paint.lines(pick.words, line(162, 44), self.font(Font::Body), ink);
            "Have a look"
        } else {
            for (id, tile) in self.face_places(picture) {
                paint.round(tile, self.px(18), theme.surface);
                let name = coding::find(id).map_or("", |tool| tool.name);
                self.draw_icon(paint, inset(tile, self.px(16)), self.app_icon(id), name);
            }
            self.draw_name(paint, "Set up coding in one go", line(56, 48), ink);
            let words = "An editor, languages and AI helpers. Tick what you want.";
            paint.lines(words, line(116, 44), self.font(Font::Body), ink);
            "Choose tools"
        };
        let button = rect(left, up.top + self.px(210), self.px(124), self.px(38));
        let (fill, text) = if theme.name == "high-contrast" {
            (theme.accent_fill, theme.accent_text)
        } else {
            (palette("ink"), palette("paper"))
        };
        let hot = if self.hot == Some(Spot::Hero) {
            0.16
        } else {
            0.0
        };
        paint.round(button, self.px(12), mix(fill, text, hot));
        let bold = self.font(Font::Bold);
        paint.text(action, button, bold, text, CENTER);
    }

    // The pages. Their tops are in the window, not on the shelves.

    /// The screenshots of an app's page and their places: a large one, and a
    /// small one under the facts.
    pub fn page_screens(&self, id: &str, client: RECT) -> Vec<(Key, RECT)> {
        // On a low window the words matter more.
        if client.bottom < self.px(640) {
            return Vec::new();
        }
        let (side, gap, top) = (self.px(MARGIN), self.px(16), self.px(STRIP));
        let facts = self.px(FACTS);
        let right = client.right - side - facts;
        // Room for the words below.
        let height = client.bottom - top - self.px(170);
        let large = rect(side, top, right - gap - side, height.min(self.px(560)));
        let above = self.px(5 * FACT + 20) + gap;
        let small = RECT {
            top: top + above,
            bottom: large.bottom.min(top + above + self.px(240)),
            left: right,
            right: right + facts,
        };
        let small = Some(small).filter(|small| small.bottom - small.top >= self.px(130));
        let mut places = [Some(large), small].into_iter().flatten().peekable();
        let mut all = Vec::new();
        for address in self.album.screens(id) {
            let Some(area) = places.peek().copied() else {
                break;
            };
            let key = Key {
                address: address.into(),
                width: area.right - area.left,
                height: area.bottom - area.top,
            };
            // The next one takes its place.
            if !matches!(self.pictures.get(&key), Some(None)) {
                all.push((key, area));
                places.next();
            }
        }
        all
    }

    /// Where a file of a release is.
    pub fn file_row(&self, client: RECT, index: i32) -> RECT {
        let side = self.px(MARGIN);
        let top = self.px(PAGE_TOP + 258) + index * self.px(FILE_ROW);
        rect(side, top, client.right - 2 * side, self.px(FILE_ROW))
    }

    pub fn draw_page(&self, paint: &mut Canvas) {
        let Some(page) = &self.page else {
            return;
        };
        let theme = self.theme;
        let side = self.px(MARGIN);
        let icon = self.px(PAGE_ICON);
        let place = rect(side, self.px(PAGE_TOP), icon, icon);
        let (name, address, below) = match &page.what {
            What::App(app, details) => {
                let by = details.as_ref().map(|about| about.maker.as_str());
                let by = by.filter(|by| !by.is_empty()).unwrap_or(maker(&app.id));
                (
                    app.name.as_str(),
                    self.app_icon(&app.id),
                    format!("By {by}"),
                )
            }
            What::Repo(repo, _) => {
                let stars = github::stars(repo.stars);
                let below = format!("By {} on GitHub, {stars} stars", repo.owner());
                (repo.name(), Some(repo.icon(&self.album)), below)
            }
        };
        self.draw_icon(paint, place, address, name);
        let left = place.right + self.px(22);
        let buttons = self.page_places().into_iter().skip(1);
        let buttons = buttons.filter(|(id, _)| *id < FILE);
        let end = buttons.map(|(_, area)| area.left).min();
        let room = end.unwrap_or(paint.all.right) - left - self.px(20);
        let name_area = rect(left, self.px(PAGE_TOP + 12), room, self.px(48));
        self.draw_name(paint, name, name_area, theme.text);
        let below_area = rect(left, self.px(PAGE_TOP + 66), room, self.px(22));
        let body = self.font(Font::Body);
        paint.text(&below, below_area, body, theme.text_muted, LEFT);
        if let Some((words, bad)) = &page.note {
            let color = if *bad { theme.danger } else { theme.text };
            let width = paint.all.right - 2 * side;
            let line = rect(side, self.px(PAGE_TOP + 112), width, self.px(24));
            paint.text(words, line, self.font(Font::Bold), color, LEFT);
        }
        match &page.what {
            What::App(app, details) => self.draw_app(paint, app, details.as_ref()),
            What::Repo(repo, release) => {
                self.draw_repo(paint, &repo.about, release.as_ref(), page);
            }
        }
    }

    fn draw_app(&self, paint: &mut Canvas, app: &App, details: Option<&Details>) {
        let theme = self.theme;
        let side = self.px(MARGIN);
        let top = self.px(STRIP);
        let facts = self.px(FACTS);
        let screens = self.page_screens(&app.id, paint.all);
        for (key, area) in &screens {
            match self.pictures.get(key) {
                Some(Some(pixels)) => {
                    paint.round_picture(*area, pixels, (key.width, key.height), self.px(14));
                }
                _ => paint.round(*area, self.px(14), theme.surface),
            }
        }
        // Beside the facts, or under the large picture.
        let words = match screens.first() {
            Some((_, large)) => RECT {
                top: large.bottom + self.px(20),
                bottom: paint.all.bottom - self.px(16),
                ..*large
            },
            None => RECT {
                left: side,
                top,
                right: paint.all.right - side - facts - self.px(32),
                bottom: paint.all.bottom - self.px(20),
            },
        };
        let body = self.font(Font::Body);
        match details {
            Some(about) => paint.lines(&about.about, words, body, theme.text),
            None if self.page.as_ref().is_some_and(|page| page.note.is_none()) => {
                paint.lines("Reading about it…", words, body, theme.text_muted);
            }
            None => {}
        }
        let mut rows = vec![("Version", app.version.clone())];
        if let Some(about) = details {
            let ask = if about.admin { "Yes" } else { "No" };
            rows.extend([
                ("Licence", about.licence.clone()),
                ("Comes from", about.from.clone()),
                ("Needs administrator", ask.to_string()),
            ]);
        }
        rows.push(("Listed by", "WinGet".into()));
        rows.retain(|(_, value)| !value.is_empty());
        let height = rows.len() as i32 * self.px(FACT) + self.px(20);
        let card = rect(paint.all.right - side - facts, top, facts, height);
        let radius = self.px(Metrics::standard().radius_large);
        paint.boxed(card, radius, self.px(1), theme.surface, theme.border);
        for (index, (label, value)) in (0..).zip(&rows) {
            let line = rect(
                card.left + self.px(18),
                card.top + self.px(10) + index * self.px(FACT),
                facts - self.px(36),
                self.px(FACT),
            );
            let small = self.font(Font::Small);
            let taken = paint.text_width(label, small) + self.px(14);
            paint.text(label, line, small, theme.text_muted, LEFT);
            let bold = self.font(Font::Bold);
            let room = facts - self.px(36) - taken;
            let wide = paint.text_width(value, bold).min(room);
            let line = RECT {
                left: line.right - wide,
                ..line
            };
            paint.text(value, line, bold, theme.text, LEFT);
        }
    }

    fn draw_repo(&self, paint: &mut Canvas, about: &str, release: Option<&Release>, page: &Page) {
        let theme = self.theme;
        let side = self.px(MARGIN);
        let width = paint.all.right - 2 * side;
        let line =
            |top: i32, height: i32| rect(side, self.px(PAGE_TOP + top), width, self.px(height));
        let body = self.font(Font::Body);
        paint.lines(about, line(146, 42), body, theme.text);
        let Some(release) = release else {
            if page.note.is_none() {
                let words = "Looking for files…";
                paint.text(words, line(212, 34), body, theme.text_muted, LEFT);
            }
            return;
        };
        let head = self.font(Font::Head);
        if release.files.is_empty() {
            paint.text(
                "No files for Windows",
                line(212, 34),
                head,
                theme.text,
                LEFT,
            );
            let words = "The people who make it have not put a Windows program here. \
                         Their page on GitHub may say how to get it.";
            paint.lines(words, line(252, 44), body, theme.text_muted);
            return;
        }
        let title = format!(
            "For Windows, version {}",
            release.version.trim_start_matches('v')
        );
        paint.text(&title, line(212, 34), head, theme.text, LEFT);
        let count = release.files.len().min(MOST_FILES) as i32;
        let first = self.file_row(paint.all, 0);
        let card = RECT {
            bottom: self.file_row(paint.all, count - 1).bottom,
            ..first
        };
        let radius = self.px(Metrics::standard().radius_large);
        paint.boxed(card, radius, self.px(1), theme.surface, theme.border);
        for (index, file) in (0..count).zip(&release.files) {
            let row = self.file_row(paint.all, index);
            let left = row.left + self.px(20);
            let room = row.right - left - self.px(150);
            if index > 0 {
                let thin = rect(left, row.top, width - self.px(40), self.px(1));
                paint.fill(thin, theme.border);
            }
            let part =
                |top: i32, height: i32| rect(left, row.top + self.px(top), room, self.px(height));
            let bold = self.font(Font::Bold);
            paint.text(&file.name, part(10, 20), bold, theme.text, LEFT);
            let mut words = github::size(file.size);
            if index == 0 && count > 1 {
                words += ". The best one for most PCs";
            }
            let saving = self.saving.as_ref();
            if let Some(saving) =
                saving.filter(|one| one.name == file.name && one.repo == page.key())
            {
                let whole = saving.whole.unwrap_or(file.size).max(1);
                let done = (saving.got as f64 / whole as f64).min(1.0);
                words = format!("{:.0}% of {}", done * 100.0, github::size(whole));
                let high = self.px(4);
                let bar = rect(
                    left + self.px(110),
                    row.top + self.px(38),
                    room - self.px(110),
                    high,
                );
                paint.round(bar, high / 2, theme.surface_raised);
                let width = ((bar.right - bar.left) as f64 * done) as i32;
                let bar = rect(bar.left, bar.top, width.max(high), high);
                paint.round(bar, high / 2, theme.accent);
            }
            let small = self.font(Font::Small);
            paint.text(&words, part(31, 18), small, theme.text_muted, LEFT);
        }
        let words = "Files on GitHub come straight from whoever made them, and nobody has checked \
                     them for you. Get only what you trust. Windows still scans them.";
        let below = rect(side, card.bottom + self.px(14), width, self.px(44));
        paint.lines(words, below, body, theme.text_muted);
    }

    /// The face of one of the window's own buttons.
    pub fn face(&self, item: &controls::DRAWITEMSTRUCT) -> Option<Canvas> {
        let theme = self.theme;
        let id = item.CtlID as i32;
        let radius = Metrics::standard().radius;
        let tab = id - TAB;
        let on = tab >= 0 && tab as usize == self.tab;
        // While a search shows, no kind is chosen.
        let on = on && (self.query.is_empty() || self.tab == GITHUB);
        let (look, radius, behind) = match id {
            GET => (Look::Primary, radius, theme.background),
            BACK => (Look::Quiet, radius, theme.background),
            FILE => (Look::Primary, radius, theme.surface),
            _ if tab >= 0 => match (on, theme.name) {
                (true, "high-contrast") => (Look::Primary, 18, theme.background),
                (true, _) => (Look::Pastel(self.tab_color()), 18, theme.background),
                _ => (Look::Quiet, 18, theme.background),
            },
            _ if id > FILE => (Look::Soft, radius, theme.surface),
            _ => (Look::Soft, radius, theme.background),
        };
        let (mut paint, color) = button_face(item, look, radius, behind, theme, self.dpi)?;
        let all = paint.all;
        if id == BACK {
            let one = self.px(1) as f32;
            let (tip, far) = ((13.0 * one, all.bottom as f32 / 2.0), 5.0 * one);
            paint.stroke(tip, (tip.0 + far, tip.1 - far), 1.8 * one, color);
            paint.stroke(tip, (tip.0 + far, tip.1 + far), 1.8 * one, color);
            let words = RECT {
                left: self.px(30),
                ..all
            };
            paint.text("Back", words, self.font(Font::Bold), color, LEFT);
            return Some(paint);
        }
        let (words, font) = if tab >= 0 {
            let font = if on { Font::Bold } else { Font::Body };
            (super::tab_name(tab as usize).to_string(), font)
        } else {
            (self.words_on(id), Font::Bold)
        };
        paint.text(&words, all, self.font(font), color, CENTER);
        Some(paint)
    }

    pub fn empty_words(&self) -> (String, String) {
        let words = |title: &str, hint: &str| (title.to_owned(), hint.to_owned());
        if self.tab == GITHUB {
            if github::linked(&self.query).is_some() {
                words("That is a GitHub project", "Press Enter to open it.")
            } else if let Some(problem) = &self.repos_problem {
                words("No answer from GitHub", problem)
            } else if self.answered {
                words("GitHub found no such project", "Try fewer words.")
            } else {
                words("Asking GitHub", "This takes a moment.")
            }
        } else if let Some(problem) = self.problem.as_ref().filter(|_| !self.has_list()) {
            let hint = "Packages needs the internet the first time. It tries again when you come back to this window.";
            words(problem, hint)
        } else if !self.has_list() {
            words(
                "Getting the list of apps",
                "This takes a moment the first time.",
            )
        } else {
            let title = format!("No app called “{}”", self.query);
            (title, "Try fewer letters, or look on GitHub.".into())
        }
    }

    fn has_list(&self) -> bool {
        !self.catalog.apps.is_empty()
    }
}
