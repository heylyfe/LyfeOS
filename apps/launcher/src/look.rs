//! What Launcher looks like: a search bar, and a panel below it with big logos,
//! or one big result and smaller ones. Also the icons Windows has for files.
#![allow(unsafe_code)]

use crate::{Item, ItemKind, LaunchTarget, WindowAction};
use design_tokens::ui::win32::canvas::{self, Canvas, CENTER, LEFT, RIGHT};
use design_tokens::ui::win32::{app_icon, create_font, wide};
use design_tokens::ui::{IconKind, Metrics};
use std::collections::HashMap;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::mpsc::{channel, Sender};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::Storage::FileSystem as files;
use windows_sys::Win32::System::Com as com;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::Shell as shell;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const IID_IMAGE_LIST: GUID = GUID::from_u128(0x46eb5926_582e_4017_9fdf_e8998daa0950);

/// Sizes at 96 DPI.
pub const WIDTH: i32 = 640;
pub const BAR: i32 = 64;
pub const GAP: i32 = 16;
pub const BAR_RADIUS: i32 = 32;
pub const PANEL_RADIUS: i32 = 28;
/// The height of the words below the cat when nothing is found.
pub const NOTHING: i32 = 96;
const PAD: i32 = 16;
/// Room at both ends of a row of logos for the arrow to the next ones.
const SIDE: i32 = 40;
const HERO: i32 = 108;
const TILE: i32 = 80;
const SMALL_TILE: i32 = 92;
const CAPTION: i32 = 28;

pub struct Fonts {
    pub search: gdi::HFONT,
    pub answer: gdi::HFONT,
    pub title: gdi::HFONT,
    pub strong: gdi::HFONT,
    pub body: gdi::HFONT,
    pub small: gdi::HFONT,
}

impl Fonts {
    pub fn new(dpi: u32) -> Self {
        Self {
            search: create_font(dpi, 20, false),
            answer: create_font(dpi, 48, true),
            title: create_font(dpi, 24, true),
            strong: create_font(dpi, 14, true),
            body: create_font(dpi, 14, false),
            small: create_font(dpi, 12, false),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [
            self.search,
            self.answer,
            self.title,
            self.strong,
            self.body,
            self.small,
        ] {
            unsafe {
                gdi::DeleteObject(font);
            }
        }
    }
}

/// Icons from Windows. A file on a slow drive can take a while, so a thread
/// asks for them and posts `message` when one is there.
pub struct Icons {
    known: HashMap<PathBuf, ui::HICON>,
    logos: Vec<(IconKind, i32, ui::HICON)>,
    ask: Sender<(PathBuf, ItemKind)>,
}

impl Icons {
    pub fn new(hwnd: HWND, message: u32) -> Self {
        let (ask, asked) = channel::<(PathBuf, ItemKind)>();
        let hwnd = hwnd as isize;
        std::thread::spawn(move || unsafe {
            com::CoInitializeEx(null_mut(), com::COINIT_APARTMENTTHREADED as u32);
            while let Ok((path, kind)) = asked.recv() {
                let icon = shell_icon(&path, kind);
                let found = Box::into_raw(Box::new((path, icon as isize)));
                if ui::PostMessageW(hwnd as HWND, message, 0, found as isize) == 0 {
                    drop(Box::from_raw(found));
                    ui::DestroyIcon(icon);
                }
            }
            com::CoUninitialize();
        });
        Self {
            known: HashMap::new(),
            logos: Vec::new(),
            ask,
        }
    }

    /// Takes the icon that a message brought.
    ///
    /// # Safety
    /// `found` must be the `lparam` of the message given to `new`.
    pub unsafe fn receive(&mut self, found: isize) {
        let (path, icon) = *Box::from_raw(found as *mut (PathBuf, isize));
        self.known.insert(path, icon as ui::HICON);
    }

    fn get(&mut self, path: &Path, kind: ItemKind) -> ui::HICON {
        if let Some(icon) = self.known.get(path) {
            return *icon;
        }
        self.known.insert(path.to_owned(), null_mut());
        let _ = self.ask.send((path.to_owned(), kind));
        null_mut()
    }

    fn logo(&mut self, logo: IconKind, size: i32) -> ui::HICON {
        let same = |drawn: &&(IconKind, i32, ui::HICON)| (drawn.0, drawn.1) == (logo, size);
        if let Some(drawn) = self.logos.iter().find(same) {
            return drawn.2;
        }
        let icon = app_icon(logo, size);
        self.logos.push((logo, size, icon));
        icon
    }
}

impl Drop for Icons {
    fn drop(&mut self) {
        let logos = self.logos.iter().map(|(_, _, icon)| icon);
        for icon in self.known.values().chain(logos) {
            unsafe {
                ui::DestroyIcon(*icon);
            }
        }
    }
}

/// The 48 px icon, larger on a sharper screen.
unsafe fn shell_icon(path: &Path, kind: ItemKind) -> ui::HICON {
    // Every file of a type looks the same, so the file itself is not opened.
    let (attributes, by_type) = match kind {
        ItemKind::File => (files::FILE_ATTRIBUTE_NORMAL, shell::SHGFI_USEFILEATTRIBUTES),
        _ => (0, 0),
    };
    let path = wide(&path.to_string_lossy());
    let mut info: shell::SHFILEINFOW = zeroed();
    let size = size_of::<shell::SHFILEINFOW>() as u32;
    let how = shell::SHGFI_SYSICONINDEX | by_type;
    if shell::SHGetFileInfoW(path.as_ptr(), attributes, &mut info, size, how) == 0 {
        return null_mut();
    }
    let mut list = null_mut();
    let large = shell::SHIL_EXTRALARGE as i32;
    if shell::SHGetImageList(large, &IID_IMAGE_LIST, &mut list) < 0 {
        return null_mut();
    }
    // Windows documents that this list also works as a plain image list. It is
    // the system's own, so it is not released.
    controls::ImageList_GetIcon(list as _, info.iIcon, controls::ILD_TRANSPARENT)
}

/// What Enter does with this item.
pub fn action(item: &Item) -> &'static str {
    match &item.target {
        LaunchTarget::OpenPath(_) | LaunchTarget::OpenSetup(_) => "Open",
        LaunchTarget::Inline => "",
        LaunchTarget::Timer { .. } => "Start timer",
        LaunchTarget::Note { .. } => "Save note",
        LaunchTarget::Event { .. } => "Add event",
        LaunchTarget::Window { action, .. } => match action {
            WindowAction::Switch => "Switch",
            WindowAction::Minimize => "Minimize",
            WindowAction::Close => "Close window",
        },
        LaunchTarget::Mute { muted: true, .. } => "Mute",
        LaunchTarget::Mute { .. } => "Unmute",
        LaunchTarget::AskJarvis(_) => "Ask",
        LaunchTarget::JarvisConfirm { approve: true, .. } => "Yes",
        LaunchTarget::JarvisConfirm { .. } => "No",
    }
}

pub fn is_today(item: &Item) -> bool {
    item.id.starts_with("daily-")
}

/// Only what the rest of the row does not say already.
fn detail(item: &Item) -> String {
    if is_today(item) {
        return time(item).unwrap_or("All day").into();
    }
    let known = |part: &&str| {
        let hint = part.starts_with("Enter to") || *part == "Installed app";
        let said = part.eq_ignore_ascii_case(&item.title) || *part == item.kind.label();
        !hint && !part.is_empty() && !said
    };
    let parts: Vec<_> = item.subtitle.split(" · ").filter(known).collect();
    parts.join(", ")
}

/// The clock time in a line such as "Event · 2026-12-22 09:00 CET".
pub fn time(item: &Item) -> Option<&str> {
    item.subtitle
        .split(' ')
        .find(|word| word.len() == 5 && word.as_bytes()[2] == b':')
}

/// What the panel below the search bar shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// Nothing is typed: the logos of your apps.
    Home,
    /// The best match in large, the others small.
    Results,
    /// One sum.
    Answer,
    /// The cat.
    Empty,
}

/// Where everything in the panel is.
pub struct Places {
    pub height: i32,
    pub hero: Option<RECT>,
    /// The item's number and its tile.
    pub tiles: Vec<(usize, RECT)>,
    /// The arrows, and the item that each one goes to.
    pub back: Option<(usize, RECT)>,
    pub next: Option<(usize, RECT)>,
}

impl Places {
    pub fn new(view: View, items: &[Item], chosen: usize, width: i32, dpi: u32) -> Self {
        let px = |value| Metrics::scale(value, dpi);
        let pad = px(PAD);
        let mut places = Self {
            height: 2 * pad + px(HERO),
            hero: None,
            tiles: Vec::new(),
            back: None,
            next: None,
        };
        let hero = |tall: i32| RECT {
            left: pad,
            top: pad,
            right: width - pad,
            bottom: pad + tall,
        };
        // The first item of the row, how many fit, and the size of one.
        let (first, fit, top, tall) = match view {
            View::Empty => {
                // The cat needs 270 at a good size.
                places.height = px(400);
                return places;
            }
            View::Answer => {
                places.hero = Some(hero(px(HERO + 32)));
                places.height += px(32);
                return places;
            }
            View::Home => (0, 7, pad, px(TILE)),
            View::Results => {
                let tall = px(HERO) + if long(items) { px(56) } else { 0 };
                places.hero = Some(hero(tall));
                places.height = 2 * pad + tall;
                (1, 4, pad + tall + px(8), px(SMALL_TILE))
            }
        };
        let count = items.len().saturating_sub(first);
        if count == 0 {
            return places;
        }
        places.height = top + tall + px(CAPTION) + px(if view == View::Home { 8 } else { 16 });
        let page = chosen.saturating_sub(first) / fit;
        let start = page * fit;
        let shown = fit.min(count - start.min(count - 1));
        let wide = (width - 2 * px(SIDE)) / fit as i32;
        // A row that is not full sits in the middle, except on later pages.
        let used = if page == 0 { shown } else { fit } as i32;
        let left = (width - used * wide) / 2;
        for index in 0..shown {
            let left = left + index as i32 * wide;
            let place = RECT {
                left,
                top,
                right: left + wide,
                bottom: top + tall,
            };
            places.tiles.push((first + start + index, place));
        }
        let arrow = |left: i32| RECT {
            left,
            top,
            right: left + px(SIDE),
            bottom: top + tall,
        };
        if page > 0 {
            places.back = Some((first + start - fit, arrow(0)));
        }
        if start + fit < count {
            places.next = Some((first + start + fit, arrow(width - px(SIDE))));
        }
        places
    }

    /// The item to choose when the mouse is at this point.
    pub fn at(&self, x: i32, y: i32) -> Option<usize> {
        let here = |place: &RECT| {
            (place.left..place.right).contains(&x) && (place.top..place.bottom).contains(&y)
        };
        if self.hero.as_ref().is_some_and(here) {
            return Some(0);
        }
        let tile = self.tiles.iter().find(|(_, place)| here(place));
        tile.map(|(index, _)| *index)
    }

    /// The item that a click on an arrow goes to.
    pub fn turn(&self, x: i32, y: i32) -> Option<usize> {
        let arrows = [&self.back, &self.next].into_iter().flatten();
        let mut hit = arrows.filter(|(_, place)| {
            (place.left..place.right).contains(&x) && (place.top..place.bottom).contains(&y)
        });
        hit.next().map(|(index, _)| *index)
    }
}

/// JARVIS can answer in more sentences than the usual height has room for.
fn long(items: &[Item]) -> bool {
    let asks = items.get(1).map_or(0, |item| item.subtitle.len());
    let mut first = items.iter().take(1);
    first.any(|item| is_reply(item) && item.title.len() + asks > 160)
}

fn is_reply(item: &Item) -> bool {
    item.kind == ItemKind::Jarvis && item.target == LaunchTarget::Inline
}

/// The middle part of `place`, as a square of this size at 96 DPI.
fn middle(canvas: &Canvas, place: RECT, size: i32) -> RECT {
    let size = canvas.px(size);
    let left = (place.left + place.right - size) / 2;
    let top = (place.top + place.bottom - size) / 2;
    RECT {
        left,
        top,
        right: left + size,
        bottom: top + size,
    }
}

fn paint_icon(canvas: &mut Canvas, item: &Item, icons: &mut Icons, place: RECT) {
    // Windows knows the icons of its own apps and of files.
    let theirs = match item.kind {
        ItemKind::WindowsApp | ItemKind::File => item.target.path(),
        _ => None,
    };
    let icon = theirs.map_or(null_mut(), |path| icons.get(path, item.kind));
    if !icon.is_null() {
        // Theirs fill the whole square, and are only sharp at this size.
        return canvas.icon(icon, middle(canvas, place, 48));
    }
    let logo = icons.logo(item.logo(), place.right - place.left);
    canvas.icon(logo, place);
}

/// The soft square behind the chosen result.
fn paint_chosen(canvas: &mut Canvas, place: RECT, radius: i32, focused: bool) {
    let theme = canvas.theme;
    let (radius, contrast) = (canvas.px(radius), theme.name == "high-contrast");
    if focused || contrast {
        let line = canvas.px(if focused { 2 } else { 1 });
        canvas.boxed(place, radius, line, theme.surface, theme.focus_ring);
    } else {
        canvas.round(place, radius, theme.surface_raised);
    }
}

/// What Enter does, and the key itself, up to `right`. Returns where it starts.
fn paint_key(canvas: &mut Canvas, words: &str, right: i32, middle: i32, fonts: &Fonts) -> i32 {
    let theme = canvas.theme;
    let width = canvas.text_width("Enter", fonts.small) + canvas.px(16);
    let cap = RECT {
        left: right - width,
        top: middle - canvas.px(12),
        right,
        bottom: middle + canvas.px(12),
    };
    let (radius, line) = (canvas.px(8), canvas.px(1));
    canvas.boxed(cap, radius, line, theme.background, theme.border);
    canvas.text("Enter", cap, fonts.small, theme.text_muted, CENTER);
    let end = cap.left - canvas.px(8);
    let label = RECT {
        left: end - canvas.text_width(words, fonts.body) - canvas.px(4),
        right: end,
        ..cap
    };
    canvas.text(words, label, fonts.body, theme.text, RIGHT);
    label.left
}

fn paint_hero(
    canvas: &mut Canvas,
    items: &[Item],
    icons: &mut Icons,
    fonts: &Fonts,
    place: RECT,
    (chosen, focused): (bool, bool),
) {
    let Some(item) = items.first() else {
        return;
    };
    let theme = canvas.theme;
    paint_chosen(canvas, place, 20, chosen && focused);
    let square = canvas.px(72);
    let center = (place.top + place.bottom) / 2;
    let left = place.left + canvas.px(20);
    let icon = RECT {
        left,
        top: center - square / 2,
        right: left + square,
        bottom: center + square / 2,
    };
    paint_icon(canvas, item, icons, icon);
    let mut words = RECT {
        left: icon.right + canvas.px(20),
        right: place.right - canvas.px(20),
        ..place
    };
    let action = action(item);
    if chosen && !action.is_empty() {
        words.right = paint_key(canvas, action, words.right, center, fonts) - canvas.px(12);
    }
    if is_reply(item) {
        // What a yes would do matters as much as the answer.
        let ask = items.get(1).map(detail).unwrap_or_default();
        let answer = item.title.trim_start_matches("JARVIS: ");
        words.top += canvas.px(16);
        words.bottom -= canvas.px(16);
        let text = format!("{answer}\n{ask}");
        return canvas.lines(text.trim_end(), words, fonts.body, theme.text);
    }
    let detail = match detail(item) {
        detail if detail.is_empty() => item.kind.label().to_string(),
        detail => detail,
    };
    let upper = RECT {
        top: center - canvas.px(28),
        bottom: center + canvas.px(4),
        ..words
    };
    let lower = RECT {
        top: center + canvas.px(5),
        bottom: center + canvas.px(27),
        ..words
    };
    canvas.text(&item.title, upper, fonts.title, theme.text, LEFT);
    canvas.text(&detail, lower, fonts.body, theme.text_muted, LEFT);
}

/// A sum gets the whole panel: what was typed, and the answer in large.
fn paint_answer(canvas: &mut Canvas, item: &Item, fonts: &Fonts, place: RECT) {
    let ink = canvas.pastel(place, 20, "mint");
    let line = |from: i32, to: i32| RECT {
        left: place.left + canvas.px(16),
        top: place.top + canvas.px(from),
        right: place.right - canvas.px(16),
        bottom: place.top + canvas.px(to),
    };
    let (upper, lower) = (line(20, 44), line(48, 116));
    canvas.text(&detail(item), upper, fonts.body, ink, CENTER);
    // An answer starts with "= "; an error is a sentence.
    let (font, title) = match item.title.strip_prefix("= ") {
        Some(answer) => (fonts.answer, answer),
        None => (fonts.title, item.title.as_str()),
    };
    canvas.text(title, lower, font, ink, CENTER);
}

/// `back` points to the left.
fn paint_arrow(canvas: &mut Canvas, place: RECT, back: bool) {
    let unit = canvas.px(1) as f32;
    let x = (place.left + place.right) as f32 / 2.0;
    let y = (place.top + place.bottom) as f32 / 2.0;
    let side = if back { -3.0 * unit } else { 3.0 * unit };
    let color = canvas.theme.text_muted;
    for end in [y - 6.0 * unit, y + 6.0 * unit] {
        canvas.stroke((x - side, end), (x + side, y), 2.0 * unit, color);
    }
}

/// Everything in the panel, except the cat.
pub fn paint_panel(
    canvas: &mut Canvas,
    (view, items): (View, &[Item]),
    places: &Places,
    icons: &mut Icons,
    fonts: &Fonts,
    (chosen, focused): (usize, bool),
) {
    let theme = canvas.theme;
    canvas.fill(canvas.all, theme.background);
    if let Some(hero) = places.hero {
        if view == View::Answer {
            return paint_answer(canvas, &items[0], fonts, hero);
        }
        paint_hero(canvas, items, icons, fonts, hero, (chosen == 0, focused));
    }
    for (index, place) in &places.tiles {
        let item = &items[*index];
        let (index, place) = (*index, *place);
        if view == View::Home {
            if index == chosen {
                let square = middle(canvas, place, TILE - 2);
                paint_chosen(canvas, square, 18, focused);
                paint_name(canvas, item, fonts, place);
            }
            let icon = middle(canvas, place, 56);
            paint_icon(canvas, item, icons, icon);
            continue;
        }
        if index == chosen {
            let inside = RECT {
                left: place.left + canvas.px(2),
                right: place.right - canvas.px(2),
                ..place
            };
            paint_chosen(canvas, inside, 16, focused);
            paint_caption(canvas, item, fonts, place.bottom);
        }
        let upper = RECT {
            bottom: place.top + canvas.px(64),
            ..place
        };
        let icon = middle(canvas, upper, 44);
        paint_icon(canvas, item, icons, icon);
        let name = RECT {
            left: place.left + canvas.px(10),
            top: upper.bottom - canvas.px(4),
            right: place.right - canvas.px(10),
            bottom: upper.bottom + canvas.px(20),
        };
        let title = match item.target {
            LaunchTarget::JarvisConfirm { .. } => action(item),
            _ => &item.title,
        };
        canvas.text(title, name, fonts.body, theme.text, CENTER);
    }
    for (arrow, back) in [(&places.back, true), (&places.next, false)] {
        if let Some((_, place)) = arrow {
            paint_arrow(canvas, *place, back);
        }
    }
}

/// The name of the chosen logo, below it. It can be wider than the logo.
fn paint_name(canvas: &mut Canvas, item: &Item, fonts: &Fonts, tile: RECT) {
    let edge = canvas.px(PAD);
    let width = canvas.text_width(&item.title, fonts.strong) + canvas.px(8);
    let width = width.min(canvas.all.right - 2 * edge);
    let left = (tile.left + tile.right - width) / 2;
    let left = left.clamp(edge, canvas.all.right - edge - width);
    let place = RECT {
        left,
        top: tile.bottom + canvas.px(2),
        right: left + width,
        bottom: tile.bottom + canvas.px(CAPTION),
    };
    canvas.text(&item.title, place, fonts.strong, canvas.theme.text, CENTER);
}

/// More about a small result than its tile has room for.
fn paint_caption(canvas: &mut Canvas, item: &Item, fonts: &Fonts, top: i32) {
    let theme = canvas.theme;
    let place = RECT {
        left: canvas.px(PAD + 20),
        top: top + canvas.px(6),
        right: canvas.all.right - canvas.px(PAD + 20),
        bottom: top + canvas.px(CAPTION + 6),
    };
    let mut words = place;
    let action = action(item);
    if !action.is_empty() {
        let center = (place.top + place.bottom) / 2;
        words.right = paint_key(canvas, action, place.right, center, fonts) - canvas.px(12);
    }
    let detail = match detail(item) {
        detail if detail.is_empty() => item.title.clone(),
        detail => format!("{}, {detail}", item.title),
    };
    canvas.text(&detail, words, fonts.body, theme.text_muted, LEFT);
}

/// Where the next event is written in the search bar.
pub fn chip(canvas: &Canvas, item: &Item, fonts: &Fonts) -> RECT {
    let words = canvas.text_width(&chip_text(item), fonts.strong);
    let width = (words + canvas.px(32)).min(canvas.px(260));
    let right = canvas.all.right - canvas.px(14);
    let (top, tall) = (canvas.px(14), canvas.px(36));
    RECT {
        left: right - width,
        top,
        right,
        bottom: top + tall,
    }
}

fn chip_text(item: &Item) -> String {
    format!("{} {}", time(item).unwrap_or("Today"), item.title)
}

/// The search bar, and the words below the cat.
pub fn paint_window(
    canvas: &mut Canvas,
    fonts: &Fonts,
    next: Option<(&Item, bool)>,
    empty: Option<bool>,
) {
    let theme = canvas.theme;
    let all = canvas.all;
    canvas.fill(all, theme.background);
    let unit = canvas.px(1) as f32;
    let center = (32.0 * unit, canvas.px(BAR) as f32 / 2.0 - 1.0 * unit);
    canvas.dot(center, 8.0 * unit, theme.text_muted);
    canvas.dot(center, 6.0 * unit, theme.background);
    let end = |by: f32| (center.0 + by * unit, center.1 + by * unit);
    canvas.stroke(end(5.6), end(11.0), 2.2 * unit, theme.text_muted);
    if let Some((item, chosen)) = next {
        let place = chip(canvas, item, fonts);
        let ink = canvas.pastel(place, 18, "sakura");
        if chosen {
            // A ring in the words' own colour shows on every pastel.
            let line = canvas.px(2);
            let face = if theme.name == "high-contrast" {
                theme.background
            } else {
                canvas::palette("sakura")
            };
            canvas.boxed(place, canvas.px(18), line, face, ink);
        }
        let words = RECT {
            left: place.left + canvas.px(12),
            right: place.right - canvas.px(12),
            ..place
        };
        canvas.text(&chip_text(item), words, fonts.strong, ink, CENTER);
    }
    if let Some(typed) = empty {
        let words = if typed {
            ("Nothing found", "Check the spelling, or try fewer letters.")
        } else {
            ("Nothing here yet", "Your apps show up here.")
        };
        let line = |top: i32, height: i32| RECT {
            top: all.bottom - canvas.px(top),
            bottom: all.bottom - canvas.px(top - height),
            ..all
        };
        let (title, hint) = (line(NOTHING, 36), line(NOTHING - 36, 24));
        canvas.text(words.0, title, fonts.title, theme.text, CENTER);
        canvas.text(words.1, hint, fonts.body, theme.text_muted, CENTER);
    }
}
