//! Automation's own painting: icons, rows, the map of where a macro goes on
//! screen, its tape of clicks and keys, and the pill.

#![allow(unsafe_code)]

use automation_macros::{Macro, Step};
use design_tokens::ui::win32::smooth::{
    centered, dot, draw_shape, inset, line, path, round_box, PEN,
};
use design_tokens::ui::win32::{create_font, fill_rect, system_theme};
use design_tokens::ui::{colorref, Metrics, UiTheme};
use design_tokens::{Rgb, TokenSet};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::Graphics::GdiPlus as plus;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;

/// Softer than the shared 12 and 8 px, like Control Centre and Mail.
const CARD_RADIUS: i32 = 20;
const RADIUS: i32 = 12;
/// More than this many numbers on the map would hide each other.
const NUMBERED: usize = 20;

pub const LEFT: u32 = gdi::DT_LEFT;
pub const RIGHT: u32 = gdi::DT_RIGHT;
pub const CENTER: u32 = gdi::DT_CENTER;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Record,
    Stop,
    Play,
    Tape,
    Steps,
    Plus,
}

impl Icon {
    fn distance(self, x: f32, y: f32) -> f32 {
        let at = (x, y);
        let ring = |center, radius: f32| dot(at, center, radius).abs() - PEN;
        match self {
            Self::Record => ring((12.0, 12.0), 8.0).min(dot(at, (12.0, 12.0), 4.5)),
            Self::Stop => (x - 12.0).abs().max((y - 12.0).abs()) - 6.0,
            Self::Play => {
                // Inside all three sides, with the corners a little rounded.
                let side = |nx: f32, ny: f32, off: f32| x * nx + y * ny - off;
                side(-1.0, 0.0, -7.5)
                    .max(side(0.5, 0.866, 19.9))
                    .max(side(0.5, -0.866, -0.9))
            }
            Self::Tape => {
                let edge = [
                    (3.5, 6.0),
                    (20.5, 6.0),
                    (20.5, 18.5),
                    (3.5, 18.5),
                    (3.5, 6.0),
                ];
                path(at, &edge)
                    .min(ring((8.5, 11.5), 2.0))
                    .min(ring((15.5, 11.5), 2.0))
                    .min(line(at, (8.0, 15.8), (16.0, 15.8), 0.6))
            }
            Self::Steps => [6.0, 12.0, 18.0]
                .into_iter()
                .map(|row| dot(at, (5.0, row), 1.6).min(line(at, (9.5, row), (20.0, row), PEN)))
                .fold(f32::MAX, f32::min),
            Self::Plus => {
                path(at, &[(12.0, 5.0), (12.0, 19.0)]).min(path(at, &[(5.0, 12.0), (19.0, 12.0)]))
            }
        }
    }
}

pub struct Fonts {
    pub body: gdi::HFONT,
    pub bold: gdi::HFONT,
    pub small: gdi::HFONT,
    pub title: gdi::HFONT,
}

impl Fonts {
    pub fn new(dpi: u32) -> Self {
        let metrics = Metrics::standard();
        Self {
            body: create_font(dpi, metrics.font_body, false),
            bold: create_font(dpi, metrics.font_body, true),
            small: create_font(dpi, metrics.font_small, false),
            title: create_font(dpi, metrics.font_title, true),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [self.body, self.bold, self.small, self.title] {
            unsafe {
                gdi::DeleteObject(font);
            }
        }
    }
}

/// GDI+ draws the slanted lines of the map, which plain GDI leaves jagged.
pub fn start_smooth_lines() {
    let input = plus::GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    let mut token = 0;
    unsafe {
        plus::GdiplusStartup(&mut token, &input, null_mut());
    }
}

pub struct Painter<'a> {
    pub theme: UiTheme,
    pub dpi: u32,
    pub fonts: &'a Fonts,
}

fn between(left: i32, right: i32, rect: RECT) -> RECT {
    RECT {
        left,
        right,
        ..rect
    }
}

impl Painter<'_> {
    pub fn for_pill(draw: impl FnOnce(&Painter)) {
        let dpi = unsafe { GetDpiForSystem() }.max(96);
        let fonts = Fonts::new(dpi);
        draw(&Painter {
            theme: system_theme(),
            dpi,
            fonts: &fonts,
        });
    }

    pub fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    fn rose(&self) -> Rgb {
        TokenSet::embedded()
            .palette_color("rose")
            .unwrap_or(self.theme.accent)
    }

    pub fn text(
        &self,
        hdc: gdi::HDC,
        text: &str,
        mut rect: RECT,
        font: gdi::HFONT,
        color: Rgb,
        align: u32,
    ) {
        if text.is_empty() {
            return;
        }
        let text: Vec<u16> = text.encode_utf16().collect();
        let how =
            align | gdi::DT_VCENTER | gdi::DT_SINGLELINE | gdi::DT_NOPREFIX | gdi::DT_END_ELLIPSIS;
        unsafe {
            let old = gdi::SelectObject(hdc, font);
            gdi::SetBkMode(hdc, gdi::TRANSPARENT as i32);
            gdi::SetTextColor(hdc, colorref(color));
            gdi::DrawTextW(hdc, text.as_ptr(), text.len() as i32, &mut rect, how);
            gdi::SelectObject(hdc, old);
        }
    }

    fn width(&self, hdc: gdi::HDC, text: &str, font: gdi::HFONT) -> i32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = Default::default();
        unsafe {
            let old = gdi::SelectObject(hdc, font);
            gdi::GetTextExtentPoint32W(hdc, text.as_ptr(), text.len() as i32, &mut size);
            gdi::SelectObject(hdc, old);
        }
        size.cx
    }

    fn icon(&self, hdc: gdi::HDC, rect: RECT, icon: Icon, color: Rgb, behind: Rgb) {
        draw_shape(hdc, rect, color, behind, |x, y| icon.distance(x, y));
    }

    pub fn card(&self, hdc: gdi::HDC, rect: RECT) {
        let theme = &self.theme;
        let radius = self.px(CARD_RADIUS);
        let (fill, edge) = (theme.surface, theme.border);
        round_box(hdc, rect, radius, self.px(1), fill, edge, theme.background);
    }

    /// The box around something to type in.
    pub fn field(&self, hdc: gdi::HDC, rect: RECT, focused: bool) {
        let theme = &self.theme;
        let (edge, width) = if focused {
            (theme.focus_ring, 2)
        } else {
            (theme.border, 1)
        };
        let (radius, fill) = (self.px(RADIUS), theme.surface_raised);
        round_box(hdc, rect, radius, self.px(width), fill, edge, theme.surface);
    }

    /// A button; `chosen` marks the picked one of a few.
    pub fn button(
        &self,
        item: &controls::DRAWITEMSTRUCT,
        label: &str,
        icon: Option<Icon>,
        primary: bool,
        chosen: bool,
        behind: Rgb,
    ) {
        let theme = &self.theme;
        let on = |state| item.itemState & state != 0;
        let disabled = on(controls::ODS_DISABLED);
        let filled = (primary || chosen) && !disabled;
        let (fill, color) = if filled {
            (theme.accent_fill, theme.accent_text)
        } else if disabled {
            (theme.surface_raised, theme.text_muted)
        } else if on(controls::ODS_SELECTED) {
            (theme.surface, theme.text)
        } else {
            (theme.surface_raised, theme.text)
        };
        let edge = if filled { fill } else { theme.border };
        let (hdc, rect) = (item.hDC, item.rcItem);
        fill_rect(hdc, &rect, behind);
        let mut face = rect;
        let mut radius = RADIUS;
        if on(controls::ODS_FOCUS) {
            // A ring with a gap, so it shows on a filled button too.
            let ring = theme.focus_ring;
            round_box(hdc, rect, self.px(radius), self.px(2), behind, ring, behind);
            face = inset(rect, self.px(3));
            radius -= 3;
        }
        round_box(hdc, face, self.px(radius), self.px(1), fill, edge, behind);
        let font = if filled {
            self.fonts.bold
        } else {
            self.fonts.body
        };
        let Some(icon) = icon else {
            return self.text(hdc, label, rect, font, color, CENTER);
        };
        let (size, gap) = (self.px(18), self.px(8));
        let words = self.width(hdc, label, font);
        let left = (rect.left + rect.right - size - gap - words) / 2;
        let place = centered(between(left, left + size, rect), size);
        self.icon(hdc, place, icon, color, fill);
        let place = between(left + size + gap, rect.right, rect);
        self.text(hdc, label, place, font, color, LEFT);
    }

    /// Words only, for quiet actions.
    pub fn link(&self, item: &controls::DRAWITEMSTRUCT, label: &str, behind: Rgb) {
        let (hdc, rect) = (item.hDC, item.rcItem);
        fill_rect(hdc, &rect, behind);
        if item.itemState & controls::ODS_FOCUS != 0 {
            let ring = self.theme.focus_ring;
            round_box(hdc, rect, self.px(6), self.px(2), behind, ring, behind);
        }
        self.text(hdc, label, rect, self.fonts.body, self.theme.accent, CENTER);
    }

    /// The highlighted box of a list row; returns the colour behind the words.
    fn row_back(&self, item: &controls::DRAWITEMSTRUCT, behind: Rgb) -> Rgb {
        let theme = &self.theme;
        fill_rect(item.hDC, &item.rcItem, behind);
        if item.itemState & controls::ODS_SELECTED == 0 {
            return behind;
        }
        let (edge, width) = if item.itemState & controls::ODS_FOCUS != 0 {
            (theme.focus_ring, 2)
        } else {
            (theme.border, 1)
        };
        let rect = inset(item.rcItem, self.px(1));
        let (radius, fill) = (self.px(RADIUS), theme.surface_raised);
        round_box(item.hDC, rect, radius, self.px(width), fill, edge, behind);
        fill
    }

    /// A macro or routine in the list at the left.
    pub fn entry(&self, item: &controls::DRAWITEMSTRUCT, icon: Icon, name: &str, about: &str) {
        let theme = &self.theme;
        let back = self.row_back(item, theme.background);
        let (hdc, rect) = (item.hDC, item.rcItem);
        let selected = item.itemState & controls::ODS_SELECTED != 0;
        let mark = between(rect.left + self.px(12), rect.left + self.px(36), rect);
        let color = if selected {
            theme.accent
        } else {
            theme.text_muted
        };
        self.icon(hdc, centered(mark, self.px(24)), icon, color, back);
        let words = between(rect.left + self.px(48), rect.right - self.px(28), rect);
        let middle = (rect.top + rect.bottom) / 2;
        let above = RECT {
            top: middle - self.px(20),
            bottom: middle + self.px(1),
            ..words
        };
        let below = RECT {
            top: middle + self.px(1),
            bottom: middle + self.px(19),
            ..words
        };
        let (font, color) = if selected {
            (self.fonts.bold, theme.accent)
        } else {
            (self.fonts.body, theme.text)
        };
        self.text(hdc, name, above, font, color, LEFT);
        self.text(hdc, about, below, self.fonts.small, theme.text_muted, LEFT);
        if selected {
            // The shiori hangs at the right, where no text comes.
            let right = rect.right - self.px(14);
            let ribbon = RECT {
                left: right - self.px(4),
                top: rect.top + self.px(1),
                right,
                bottom: rect.top + self.px(13),
            };
            fill_rect(hdc, &ribbon, self.rose());
        }
    }

    /// A step of a routine, with how it went.
    pub fn task(&self, item: &controls::DRAWITEMSTRUCT, number: usize, text: &str, went: &str) {
        let theme = &self.theme;
        let back = self.row_back(item, theme.surface);
        let (hdc, rect) = (item.hDC, item.rcItem);
        let mark = between(rect.left + self.px(12), rect.left + self.px(36), rect);
        self.number(hdc, centered(mark, self.px(24)), number, back);
        let end = rect.right - self.px(16);
        let color = if went.starts_with("Failed") {
            theme.danger
        } else {
            theme.text_muted
        };
        let wide = self.width(hdc, went, self.fonts.small);
        let side = between(end - wide, end, rect);
        self.text(hdc, went, side, self.fonts.small, color, RIGHT);
        let words = between(rect.left + self.px(48), side.left - self.px(12), rect);
        self.text(hdc, text, words, self.fonts.body, theme.text, LEFT);
    }

    fn number(&self, hdc: gdi::HDC, rect: RECT, number: usize, behind: Rgb) {
        let theme = &self.theme;
        let radius = (rect.right - rect.left) / 2;
        let fill = theme.accent_fill;
        round_box(hdc, rect, radius, 0, fill, fill, behind);
        let small = self.fonts.small;
        self.text(
            hdc,
            &number.to_string(),
            rect,
            small,
            theme.accent_text,
            CENTER,
        );
    }

    /// The screens as one small sheet, with the way of the mouse and its clicks.
    pub fn map(&self, hdc: gdi::HDC, room: RECT, what: &Macro) {
        let theme = &self.theme;
        let screen = what.screen;
        let (width, height) = (room.right - room.left, room.bottom - room.top);
        if width <= 0 || height <= 0 || screen.width <= 0 || screen.height <= 0 {
            return;
        }
        let ratio = f64::min(
            f64::from(width) / f64::from(screen.width),
            f64::from(height) / f64::from(screen.height),
        );
        let size = |value: i32| (f64::from(value) * ratio).round() as i32;
        let left = room.left + (width - size(screen.width)) / 2;
        let top = room.top + (height - size(screen.height)) / 2;
        let sheet = RECT {
            left,
            top,
            right: left + size(screen.width),
            bottom: top + size(screen.height),
        };
        let back = theme.background;
        round_box(
            hdc,
            sheet,
            self.px(RADIUS),
            self.px(1),
            back,
            theme.border,
            theme.surface,
        );
        // Clear of the edge, also for a number in the corner.
        let disc = self.px(20);
        let at = |(x, y): (i32, i32)| {
            let half = disc / 2 + self.px(2);
            plus::Point {
                X: (left + size(x - screen.left)).clamp(sheet.left + half, sheet.right - half),
                Y: (top + size(y - screen.top)).clamp(sheet.top + half, sheet.bottom - half),
            }
        };
        let mut way: Vec<plus::Point> = Vec::new();
        let mut clicks = Vec::new();
        for event in &what.events {
            let Some(place) = event.step.place().map(at) else {
                continue;
            };
            let new = way
                .last()
                .is_none_or(|last| (last.X, last.Y) != (place.X, place.Y));
            if new {
                way.push(place);
            }
            if matches!(event.step, Step::Button { down: true, .. }) {
                clicks.push(place);
            }
        }
        self.way(hdc, &way);
        // The first ones on top.
        for (index, place) in clicks.iter().enumerate().rev() {
            let size = if index < NUMBERED { disc } else { self.px(6) };
            let rect = RECT {
                left: place.X - size / 2,
                top: place.Y - size / 2,
                right: place.X - size / 2 + size,
                bottom: place.Y - size / 2 + size,
            };
            if index < NUMBERED {
                self.number(hdc, rect, index + 1, back);
            } else {
                round_box(hdc, rect, size / 2, 0, theme.accent, theme.accent, back);
            }
        }
        if way.is_empty() {
            let muted = theme.text_muted;
            self.text(
                hdc,
                "Only keys, no mouse",
                sheet,
                self.fonts.body,
                muted,
                CENTER,
            );
        }
    }

    fn way(&self, hdc: gdi::HDC, way: &[plus::Point]) {
        if way.len() < 2 {
            return;
        }
        let color = self.theme.text_muted;
        let color =
            0xFF00_0000 | u32::from(color.r) << 16 | u32::from(color.g) << 8 | u32::from(color.b);
        unsafe {
            let (mut graphics, mut pen) = (null_mut(), null_mut());
            plus::GdipCreateFromHDC(hdc, &mut graphics);
            plus::GdipSetSmoothingMode(graphics, plus::SmoothingModeAntiAlias);
            let wide = self.px(3) as f32 / 2.0;
            plus::GdipCreatePen1(color, wide, plus::UnitPixel, &mut pen);
            plus::GdipSetPenLineJoin(pen, plus::LineJoinRound);
            plus::GdipDrawLinesI(graphics, pen, way.as_ptr(), way.len() as i32);
            plus::GdipDeletePen(pen);
            plus::GdipDeleteGraphics(graphics);
        }
    }

    /// The macro in time: a dot for each click, a tick for each key.
    pub fn tape(&self, hdc: gdi::HDC, rect: RECT, what: &Macro) {
        let theme = &self.theme;
        let middle = (rect.top + rect.bottom) / 2;
        let rail = RECT {
            top: middle,
            bottom: middle + self.px(1),
            ..rect
        };
        fill_rect(hdc, &rail, theme.border);
        let length = f64::from(what.length_ms().max(1));
        let room = f64::from(rect.right - rect.left - self.px(10));
        for event in &what.events {
            let x = rect.left + self.px(5) + (f64::from(event.at) / length * room) as i32;
            match event.step {
                Step::Key { down: true, .. } => {
                    let tick = RECT {
                        left: x,
                        right: x + self.px(1).max(1),
                        top: middle - self.px(8),
                        bottom: middle + self.px(9),
                    };
                    fill_rect(hdc, &tick, theme.text_muted);
                }
                Step::Button { down: true, .. } => {
                    let size = self.px(10);
                    let place = between(x - size / 2, x - size / 2 + size, rect);
                    let (fill, behind) = (theme.accent, theme.surface);
                    round_box(hdc, centered(place, size), size / 2, 0, fill, fill, behind);
                }
                _ => {}
            }
        }
    }

    /// `text` is what goes on, a line break, and how to stop it.
    pub fn pill(&self, hdc: gdi::HDC, rect: RECT, text: &str) {
        let theme = &self.theme;
        fill_rect(hdc, &rect, theme.surface);
        unsafe {
            let brush = gdi::CreateSolidBrush(colorref(self.rose()));
            let edge = self.px(1);
            for by in 0..edge {
                gdi::FrameRect(hdc, &inset(rect, by), brush);
            }
            gdi::DeleteObject(brush);
        }
        let mark = between(rect.left + self.px(16), rect.left + self.px(40), rect);
        let icon = if text.starts_with("Recording") {
            Icon::Record
        } else {
            Icon::Play
        };
        let size = self.px(24);
        self.icon(hdc, centered(mark, size), icon, self.rose(), theme.surface);
        let (going, how) = text.split_once('\n').unwrap_or((text, ""));
        let button = between(rect.right - self.px(48), rect.right - self.px(12), rect);
        let words = between(mark.right + self.px(12), button.left - self.px(8), rect);
        let middle = (rect.top + rect.bottom) / 2;
        let above = RECT {
            top: middle - self.px(20),
            bottom: middle + self.px(1),
            ..words
        };
        let below = RECT {
            top: middle + self.px(1),
            bottom: middle + self.px(19),
            ..words
        };
        self.text(hdc, going, above, self.fonts.bold, theme.text, LEFT);
        self.text(hdc, how, below, self.fonts.small, theme.text_muted, LEFT);
        let button = centered(button, self.px(32));
        let fill = theme.accent_fill;
        round_box(hdc, button, self.px(16), 0, fill, fill, theme.surface);
        let size = self.px(18);
        self.icon(
            hdc,
            centered(button, size),
            Icon::Stop,
            theme.accent_text,
            fill,
        );
    }

    /// Redraws a control's rectangle without flicker.
    pub fn buffered(hdc: gdi::HDC, rect: RECT, draw: impl FnOnce(gdi::HDC)) {
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        unsafe {
            let memory = gdi::CreateCompatibleDC(hdc);
            let bitmap = gdi::CreateCompatibleBitmap(hdc, width, height);
            let old = gdi::SelectObject(memory, bitmap);
            gdi::SetViewportOrgEx(memory, -rect.left, -rect.top, null_mut());
            draw(memory);
            gdi::SetViewportOrgEx(memory, 0, 0, null_mut());
            gdi::BitBlt(
                hdc,
                rect.left,
                rect.top,
                width,
                height,
                memory,
                0,
                0,
                gdi::SRCCOPY,
            );
            gdi::SelectObject(memory, old);
            gdi::DeleteObject(bitmap);
            gdi::DeleteDC(memory);
        }
    }
}

pub fn redraw(hwnd: windows_sys::Win32::Foundation::HWND) {
    unsafe {
        gdi::InvalidateRect(hwnd, null(), 0);
    }
}
