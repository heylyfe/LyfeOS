//! What Launcher's window looks like: tiles, rows, the key hints below, and
//! the icons that Windows has for apps and files.
#![allow(unsafe_code)]

use crate::{Item, ItemKind, LaunchTarget, WindowAction};
use design_tokens::ui::win32::canvas::{Canvas, CENTER, LEFT, RIGHT};
use design_tokens::ui::win32::{create_font, smooth, wide};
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

pub struct Fonts {
    pub search: gdi::HFONT,
    pub answer: gdi::HFONT,
    pub strong: gdi::HFONT,
    pub body: gdi::HFONT,
    pub small: gdi::HFONT,
}

impl Fonts {
    pub fn new(dpi: u32) -> Self {
        Self {
            search: create_font(dpi, 22, false),
            answer: create_font(dpi, 48, true),
            strong: create_font(dpi, 15, true),
            body: create_font(dpi, 14, false),
            small: create_font(dpi, 12, false),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [self.search, self.answer, self.strong, self.body, self.small] {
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
}

impl Drop for Icons {
    fn drop(&mut self) {
        for icon in self.known.values() {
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
        ItemKind::Folder => (
            files::FILE_ATTRIBUTE_DIRECTORY,
            shell::SHGFI_USEFILEATTRIBUTES,
        ),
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
        LaunchTarget::OpenPath(_) => "Open",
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

fn is_today(item: &Item) -> bool {
    item.id.starts_with("daily-")
}

/// Only what the rest of the row does not say already.
fn detail(item: &Item) -> String {
    if is_today(item) {
        return time(item).unwrap_or("All day").into();
    }
    let known = |part: &&str| {
        let hint = part.starts_with("Enter to") || *part == "Installed app";
        !hint && !part.is_empty() && *part != item.kind.label()
    };
    let parts: Vec<_> = item.subtitle.split(" · ").filter(known).collect();
    parts.join(", ")
}

/// The clock time in a line such as "Event · 2026-12-22 09:00 CET".
fn time(item: &Item) -> Option<&str> {
    item.subtitle
        .split(' ')
        .find(|word| word.len() == 5 && word.as_bytes()[2] == b':')
}

fn color(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::CalendarEvent | ItemKind::Jarvis | ItemKind::Sound => "sakura",
        ItemKind::Alarm | ItemKind::Timer | ItemKind::Folder => "butter",
        ItemKind::Note | ItemKind::Calculator | ItemKind::Workspace => "mint",
        ItemKind::File | ItemKind::Screenshot => "sky",
        ItemKind::WindowsApp | ItemKind::LyfeOsApp | ItemKind::Window => "lilac",
    }
}

fn paint_icon(canvas: &mut Canvas, item: &Item, icons: &mut Icons, fonts: &Fonts, place: RECT) {
    if is_today(item) {
        let ink = canvas.pastel(place, 12, color(item.kind));
        return match time(item) {
            Some(time) => canvas.text(time, place, fonts.strong, ink, CENTER),
            None => paint_mark(canvas, item.kind, place, ink),
        };
    }
    let icon = item.target.path().map(|path| icons.get(path, item.kind));
    match icon {
        Some(icon) if !icon.is_null() => canvas.icon(icon, place),
        _ => {
            let ink = canvas.pastel(place, 12, color(item.kind));
            paint_mark(canvas, item.kind, place, ink);
        }
    }
}

/// Plain lines for what has no icon of its own.
fn paint_mark(canvas: &mut Canvas, kind: ItemKind, place: RECT, ink: design_tokens::Rgb) {
    // Drawn on a 32 px square around 0.
    let one = (place.right - place.left) as f32 / 32.0;
    let center = (
        (place.left + place.right) as f32 / 2.0,
        (place.top + place.bottom) as f32 / 2.0,
    );
    let mut line = |points: &[(f32, f32)]| {
        for pair in points.windows(2) {
            let at = |point: (f32, f32)| (center.0 + point.0 * one, center.1 + point.1 * one);
            canvas.stroke(at(pair[0]), at(pair[1]), 1.8 * one, ink);
        }
    };
    let frame = |left: f32, top: f32, right: f32, bottom: f32| {
        [
            (left, top),
            (right, top),
            (right, bottom),
            (left, bottom),
            (left, top),
        ]
    };
    match kind {
        ItemKind::Alarm | ItemKind::Timer => {
            let ring: Vec<_> = (0..=24)
                .map(|step| (step as f32 / 24.0 * std::f32::consts::TAU).sin_cos())
                .map(|(sin, cos)| (cos * 8.0, sin * 8.0))
                .collect();
            line(&ring);
            line(&[(0.0, -4.5), (0.0, 0.0), (3.5, 2.0)]);
        }
        ItemKind::Calculator => {
            line(&[(-6.0, -3.0), (6.0, -3.0)]);
            line(&[(-6.0, 3.0), (6.0, 3.0)]);
        }
        ItemKind::Note | ItemKind::File => {
            line(&frame(-6.0, -8.0, 6.0, 8.0));
            line(&[(-2.5, -3.0), (2.5, -3.0)]);
            line(&[(-2.5, 1.0), (2.5, 1.0)]);
        }
        ItemKind::Folder => line(&[
            (-8.0, 6.0),
            (-8.0, -6.0),
            (-3.0, -6.0),
            (-1.0, -3.0),
            (8.0, -3.0),
            (8.0, 6.0),
            (-8.0, 6.0),
        ]),
        ItemKind::Screenshot => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                line(&[(x * 8.0, y * 3.0), (x * 8.0, y * 7.0), (x * 4.0, y * 7.0)]);
            }
        }
        ItemKind::CalendarEvent => {
            line(&frame(-7.0, -6.0, 7.0, 7.0));
            line(&[(-7.0, -2.0), (7.0, -2.0)]);
            line(&[(-3.5, -8.5), (-3.5, -6.0)]);
            line(&[(3.5, -8.5), (3.5, -6.0)]);
        }
        ItemKind::Window => {
            line(&frame(-8.0, -7.0, 8.0, 7.0));
            line(&[(-8.0, -3.0), (8.0, -3.0)]);
        }
        ItemKind::Sound => {
            line(&[
                (-8.0, -3.0),
                (-4.5, -3.0),
                (0.0, -7.0),
                (0.0, 7.0),
                (-4.5, 3.0),
                (-8.0, 3.0),
                (-8.0, -3.0),
            ]);
            line(&[(4.0, -3.5), (5.5, 0.0), (4.0, 3.5)]);
        }
        ItemKind::Jarvis => {
            line(&[
                (-8.0, -7.0),
                (8.0, -7.0),
                (8.0, 4.0),
                (0.0, 4.0),
                (-4.0, 8.0),
                (-4.0, 4.0),
                (-8.0, 4.0),
                (-8.0, -7.0),
            ]);
            line(&[(-3.5, -1.5), (3.5, -1.5)]);
        }
        ItemKind::Workspace => {
            line(&frame(-8.0, -7.0, -1.0, 7.0));
            line(&frame(3.0, -7.0, 8.0, -1.5));
            line(&frame(3.0, 2.5, 8.0, 7.0));
        }
        ItemKind::WindowsApp | ItemKind::LyfeOsApp => {
            for (x, y) in [(-7.0, -7.0), (1.5, -7.0), (-7.0, 1.5), (1.5, 1.5)] {
                line(&frame(x, y, x + 5.5, y + 5.5));
            }
        }
    }
}

/// The card behind the chosen tile or row.
fn paint_chosen(canvas: &mut Canvas, place: RECT, focused: bool) {
    let theme = canvas.theme;
    let edge = if focused || theme.name == "high-contrast" {
        theme.focus_ring
    } else {
        theme.border
    };
    let (radius, line) = (canvas.px(12), canvas.px(if focused { 2 } else { 1 }));
    canvas.boxed(place, radius, line, theme.surface_raised, edge);
}

/// How the chosen tile or row stands out: it is chosen, and has the keyboard.
#[derive(Clone, Copy)]
pub struct Chosen(pub bool, pub bool);

/// An app on the start page: its icon with its name below.
pub fn paint_tile(
    canvas: &mut Canvas,
    item: &Item,
    icons: &mut Icons,
    fonts: &Fonts,
    Chosen(chosen, focused): Chosen,
) {
    let theme = canvas.theme;
    let place = smooth::inset(canvas.all, canvas.px(3));
    canvas.fill(canvas.all, theme.background);
    if chosen {
        paint_chosen(canvas, place, focused);
    }
    let half = canvas.px(24);
    let middle = (place.left + place.right) / 2;
    let icon = RECT {
        left: middle - half,
        top: place.top + canvas.px(12),
        right: middle + half,
        bottom: place.top + canvas.px(12) + 2 * half,
    };
    paint_icon(canvas, item, icons, fonts, icon);
    let name = RECT {
        left: place.left + canvas.px(6),
        top: icon.bottom + canvas.px(6),
        right: place.right - canvas.px(6),
        bottom: icon.bottom + canvas.px(28),
    };
    canvas.text(&item.title, name, fonts.body, theme.text, CENTER);
}

/// A result: icon, name, what it is.
pub fn paint_row(
    canvas: &mut Canvas,
    item: &Item,
    icons: &mut Icons,
    fonts: &Fonts,
    Chosen(chosen, focused): Chosen,
) {
    let theme = canvas.theme;
    canvas.fill(canvas.all, theme.background);
    let mut place = canvas.all;
    place.top += canvas.px(1);
    place.bottom -= canvas.px(1);
    if chosen {
        paint_chosen(canvas, place, focused);
    }
    let (px, half) = (canvas.px(12), canvas.px(16));
    let middle = (place.top + place.bottom) / 2;
    let icon = RECT {
        left: place.left + px,
        top: middle - half,
        right: place.left + px + 2 * half,
        bottom: middle + half,
    };
    paint_icon(canvas, item, icons, fonts, icon);
    let kind = item.kind.label();
    let right = RECT {
        left: place.right - px - canvas.text_width(kind, fonts.body) - canvas.px(4),
        right: place.right - px,
        ..place
    };
    canvas.text(kind, right, fonts.body, theme.text_muted, RIGHT);
    let mut words = RECT {
        left: icon.right + px,
        right: right.left - px,
        ..place
    };
    canvas.text(&item.title, words, fonts.strong, theme.text, LEFT);
    words.left += canvas.text_width(&item.title, fonts.strong) + px;
    if words.left < words.right {
        let detail = detail(item);
        canvas.text(&detail, words, fonts.body, theme.text_muted, LEFT);
    }
}

/// A sum gets the whole width: what was typed, and the answer in large.
pub fn paint_answer(canvas: &mut Canvas, item: &Item, fonts: &Fonts) {
    let theme = canvas.theme;
    canvas.fill(canvas.all, theme.background);
    let ink = canvas.pastel(canvas.all, 20, color(item.kind));
    let upper = RECT {
        top: canvas.px(20),
        bottom: canvas.px(44),
        ..smooth::inset(canvas.all, canvas.px(16))
    };
    canvas.text(&detail(item), upper, fonts.body, ink, CENTER);
    let lower = RECT {
        top: canvas.px(48),
        bottom: canvas.px(116),
        ..upper
    };
    // An answer starts with "= "; an error is a sentence.
    let (font, title) = match item.title.strip_prefix("= ") {
        Some(answer) => (fonts.answer, answer),
        None => (fonts.strong, item.title.as_str()),
    };
    canvas.text(title, lower, font, ink, CENTER);
}

/// The search line's magnifier, the thin lines, and what the keys do.
pub fn paint_window(
    canvas: &mut Canvas,
    fonts: &Fonts,
    (top, bottom): (i32, i32),
    item: Option<&Item>,
    typed: bool,
) {
    let theme = canvas.theme;
    let all = canvas.all;
    canvas.fill(all, theme.background);
    let one = canvas.px(1);
    let unit = one as f32;
    let center = (28.0 * unit, top as f32 / 2.0 - 2.0 * unit);
    canvas.dot(center, 8.0 * unit, theme.text_muted);
    canvas.dot(center, 6.0 * unit, theme.background);
    let end = |by: f32| (center.0 + by * unit, center.1 + by * unit);
    canvas.stroke(end(5.6), end(11.0), 2.2 * unit, theme.text_muted);
    let thin = |y: i32| RECT {
        top: y,
        bottom: y + one,
        ..all
    };
    canvas.fill(thin(top), theme.border);

    let bar = RECT { top: bottom, ..all };
    canvas.fill(bar, theme.surface);
    canvas.fill(thin(bottom), theme.border);
    let mut right = all.right - canvas.px(16);
    let action = item.map_or("", action);
    for (words, key) in [("Close", "Esc"), (action, "Enter")] {
        if words.is_empty() {
            continue;
        }
        let width = canvas.text_width(key, fonts.small) + canvas.px(14);
        let middle = (bar.top + bar.bottom + one) / 2;
        let cap = RECT {
            left: right - width,
            top: middle - canvas.px(11),
            right,
            bottom: middle + canvas.px(11),
        };
        let (radius, face) = (canvas.px(6), theme.surface_raised);
        canvas.boxed(cap, radius, one, face, theme.border);
        canvas.text(key, cap, fonts.small, theme.text, CENTER);
        let end = cap.left - canvas.px(8);
        let label = RECT {
            left: end - canvas.text_width(words, fonts.body) - canvas.px(4),
            right: end,
            ..bar
        };
        canvas.text(words, label, fonts.body, theme.text, RIGHT);
        right = label.left - canvas.px(16);
    }
    let left = RECT {
        left: canvas.px(20),
        right,
        ..bar
    };
    let hint = match item {
        Some(item) if is_today(item) => match time(item) {
            Some(time) => format!("{}, today at {time}", item.title),
            None => format!("{}, today", item.title),
        },
        Some(item) if !typed => item.title.clone(),
        Some(_) => String::new(),
        None => "Try a sum, “timer 10m tea” or “note buy milk”".into(),
    };
    canvas.text(&hint, left, fonts.body, theme.text_muted, LEFT);
    if item.is_none() {
        let page = RECT {
            top: top + one,
            bottom,
            ..all
        };
        let words = if typed {
            ("Nothing found", "Check the spelling, or try fewer letters.")
        } else {
            ("Nothing here yet", "Your apps show up here.")
        };
        canvas.empty_state(page, words, fonts.search, fonts.body);
    }
}
