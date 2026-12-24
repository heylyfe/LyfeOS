//! Control Centre's own painting, on the shared smooth shapes.

use crate::icons::{distance, Icon};
use control_centre_core::THEMES;
use design_tokens::ui::win32::fill_rect;
pub use design_tokens::ui::win32::smooth::inset;
use design_tokens::ui::win32::smooth::{self, centered, draw_shape, mix, round_box};
use design_tokens::ui::{colorref, Metrics, UiTheme};
use design_tokens::{Rgb, TokenSet};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;
use workspaces_core::{layout_map, Workspace};

pub struct RoundButton {
    pub icon: Icon,
    pub label: &'static str,
    /// The thing it switches is on.
    pub lit: bool,
    pub crossed: bool,
    /// Marked with a small arrow: it opens a Windows page, it does not switch.
    pub opens_settings: bool,
}

pub struct Painter {
    pub theme: UiTheme,
    pub dpi: u32,
}

fn draw_icon(hdc: gdi::HDC, rect: RECT, icon: Icon, crossed: bool, color: Rgb, behind: Rgb) {
    draw_shape(hdc, rect, color, behind, |x, y| {
        distance(icon, crossed, x, y)
    });
}

/// A filled circle over whatever is already there.
fn disc(hdc: gdi::HDC, rect: RECT, color: Rgb) {
    let size = rect.right - rect.left;
    let radius = size as f32 / 2.0;
    for y in 0..size {
        for x in 0..size {
            let from_center = (x as f32 + 0.5 - radius).hypot(y as f32 + 0.5 - radius);
            let cover = (radius - from_center + 0.5).clamp(0.0, 1.0);
            if cover > 0.0 {
                let (px, py) = (rect.left + x, rect.top + y);
                unsafe {
                    let [r, g, b, _] = gdi::GetPixel(hdc, px, py).to_le_bytes();
                    let color = mix(Rgb { r, g, b }, color, cover);
                    gdi::SetPixelV(hdc, px, py, colorref(color));
                }
            }
        }
    }
}

fn window_text(hwnd: HWND) -> ([u16; 256], i32) {
    let mut text = [0u16; 256];
    let length = unsafe { ui::GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32) };
    (text, length)
}

/// How wide the control's own text is in `font`.
pub fn text_width(hwnd: HWND, font: gdi::HFONT) -> i32 {
    let (text, length) = window_text(hwnd);
    let mut size = Default::default();
    unsafe {
        let hdc = gdi::GetDC(hwnd);
        let old = gdi::SelectObject(hdc, font);
        gdi::GetTextExtentPoint32W(hdc, text.as_ptr(), length, &mut size);
        gdi::SelectObject(hdc, old);
        gdi::ReleaseDC(hwnd, hdc);
    }
    size.cx
}

fn draw_label(item: &controls::DRAWITEMSTRUCT, mut rect: RECT, color: Rgb, align: u32) {
    let (text, length) = window_text(item.hwndItem);
    unsafe {
        gdi::SetBkMode(item.hDC, gdi::TRANSPARENT as i32);
        gdi::SetTextColor(item.hDC, colorref(color));
        gdi::DrawTextW(
            item.hDC,
            text.as_ptr(),
            length,
            &mut rect,
            align | gdi::DT_VCENTER | gdi::DT_SINGLELINE | gdi::DT_NOPREFIX | gdi::DT_END_ELLIPSIS,
        );
    }
}

impl Painter {
    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    fn palette(&self, name: &str) -> Rgb {
        TokenSet::embedded()
            .palette_color(name)
            .unwrap_or(self.theme.accent)
    }

    fn high_contrast(&self) -> bool {
        self.theme.name == "high-contrast"
    }

    pub fn card(&self, hdc: gdi::HDC, rect: RECT) {
        smooth::card(hdc, rect, &self.theme, self.dpi);
    }

    /// The box around the name field.
    pub fn field(&self, hdc: gdi::HDC, rect: RECT, focused: bool) {
        let theme = &self.theme;
        let radius = self.px(Metrics::standard().radius);
        smooth::field(hdc, rect, radius, focused, theme.surface, theme, self.dpi);
    }

    /// Filled when online, hollow when not, so it does not rely on colour.
    pub fn dot(&self, hdc: gdi::HDC, rect: RECT, online: bool) {
        let theme = &self.theme;
        let on = TokenSet::embedded()
            .syntax_color(theme.name, "success")
            .unwrap_or(theme.accent);
        let (fill, edge) = if online {
            (on, on)
        } else {
            (theme.background, theme.text_muted)
        };
        let radius = (rect.right - rect.left) / 2;
        round_box(hdc, rect, radius, self.px(2), fill, edge, theme.background);
    }

    /// The face of a button or tile. Returns its colour.
    fn face(&self, item: &controls::DRAWITEMSTRUCT, primary: bool, active: bool) -> Rgb {
        let theme = &self.theme;
        let pressed = item.itemState & controls::ODS_SELECTED != 0;
        let focused = item.itemState & controls::ODS_FOCUS != 0;
        let fill = if primary {
            theme.accent_fill
        } else if pressed {
            theme.surface
        } else {
            theme.surface_raised
        };
        let edge = if active {
            theme.accent
        } else if primary {
            fill
        } else {
            theme.border
        };
        fill_rect(item.hDC, &item.rcItem, theme.surface);
        smooth::ringed(
            item.hDC,
            item.rcItem,
            self.px(Metrics::standard().radius),
            focused,
            fill,
            edge,
            theme.surface,
            theme.focus_ring,
            self.dpi,
        );
        fill
    }

    pub fn button(&self, item: &controls::DRAWITEMSTRUCT, primary: bool) {
        self.face(item, primary, false);
        let color = if primary {
            self.theme.accent_text
        } else {
            self.theme.text
        };
        draw_label(item, item.rcItem, color, gdi::DT_CENTER);
    }

    /// A circle with an icon, and its name below when it has one.
    pub fn round_button(&self, item: &controls::DRAWITEMSTRUCT, button: &RoundButton) {
        let (hdc, theme, all) = (item.hDC, &self.theme, item.rcItem);
        fill_rect(hdc, &all, theme.background);
        let named = !button.label.is_empty();
        let size = if named {
            self.px(48)
        } else {
            all.bottom - all.top
        };
        let circle = RECT {
            bottom: all.top + size,
            ..all
        };
        let circle = centered(circle, size);
        let pressed = item.itemState & controls::ODS_SELECTED != 0;
        let focused = item.itemState & controls::ODS_FOCUS != 0;
        let (fill, color) = if button.lit {
            (theme.accent_fill, theme.accent_text)
        } else if pressed {
            (theme.surface, theme.text)
        } else {
            (theme.surface_raised, theme.text)
        };
        let edge = if button.lit { fill } else { theme.border };
        let behind = if focused {
            // A ring with a gap, so it shows on a lit button too.
            let (ring, gap) = (theme.focus_ring, theme.background);
            round_box(hdc, circle, size / 2, self.px(2), gap, ring, gap);
            gap
        } else {
            theme.background
        };
        let face = inset(circle, if focused { self.px(4) } else { 0 });
        round_box(hdc, face, size / 2, self.px(1), fill, edge, behind);
        let place = centered(circle, self.px(22));
        draw_icon(hdc, place, button.icon, button.crossed, color, fill);
        if button.opens_settings {
            self.arrow_badge(hdc, circle);
        }
        if named {
            let label = RECT {
                top: circle.bottom + self.px(4),
                ..all
            };
            let (text, length) = window_text(item.hwndItem);
            let mut label = label;
            unsafe {
                gdi::SetBkMode(hdc, gdi::TRANSPARENT as i32);
                gdi::SetTextColor(hdc, colorref(theme.text));
                let align = gdi::DT_CENTER | gdi::DT_WORDBREAK | gdi::DT_NOPREFIX;
                gdi::DrawTextW(hdc, text.as_ptr(), length, &mut label, align);
            }
        }
    }

    /// Beside the brightness slider, in line with the mute button above it.
    pub fn sun(&self, hdc: gdi::HDC, rect: RECT) {
        if rect.left < rect.right {
            let (color, behind) = (self.theme.text, self.theme.background);
            let place = centered(rect, self.px(24));
            draw_icon(hdc, place, Icon::Sun, false, color, behind);
        }
    }

    /// "Opens elsewhere", at the lower right of a round button.
    fn arrow_badge(&self, hdc: gdi::HDC, circle: RECT) {
        let theme = &self.theme;
        let size = self.px(22);
        let badge = RECT {
            left: circle.right - size + self.px(4),
            top: circle.bottom - size + self.px(4),
            right: circle.right + self.px(4),
            bottom: circle.bottom + self.px(4),
        };
        let fill = theme.surface;
        // A gap in the window's colour sets it apart from the circle.
        disc(hdc, badge, theme.background);
        disc(hdc, inset(badge, self.px(2)), fill);
        let place = centered(badge, self.px(13));
        draw_icon(hdc, place, Icon::Arrow, false, theme.accent, fill);
    }

    /// Words only: the quiet actions beside a heading.
    pub fn link(&self, item: &controls::DRAWITEMSTRUCT, behind: Rgb) {
        fill_rect(item.hDC, &item.rcItem, behind);
        if item.itemState & controls::ODS_FOCUS != 0 {
            let (radius, ring) = (self.px(6), self.theme.focus_ring);
            round_box(
                item.hDC,
                item.rcItem,
                radius,
                self.px(2),
                behind,
                ring,
                behind,
            );
        }
        let color = if item.itemState & controls::ODS_DISABLED != 0 {
            self.theme.text_muted
        } else {
            self.theme.accent
        };
        draw_label(item, item.rcItem, color, gdi::DT_CENTER);
    }

    /// The bookmark of the chosen tile. It hangs at the right, clear of the name
    /// and picture. Returns where it starts.
    fn shiori(&self, hdc: gdi::HDC, rect: RECT, behind: Rgb) -> i32 {
        let right = rect.right - self.px(12);
        let ribbon = RECT {
            left: right - self.px(8),
            top: rect.top,
            right,
            bottom: rect.top + self.px(16),
        };
        fill_rect(hdc, &ribbon, self.palette("rose"));
        // The notch cut into a bookmark's end.
        let half = self.px(4);
        for row in 0..half {
            let line = RECT {
                left: ribbon.left + half - row - 1,
                top: ribbon.bottom - half + row,
                right: ribbon.right - half + row + 1,
                bottom: ribbon.bottom - half + row + 1,
            };
            fill_rect(hdc, &line, behind);
        }
        ribbon.left
    }

    /// A name above a picture. Returns where the picture goes and the colour
    /// behind it.
    fn tile(&self, item: &controls::DRAWITEMSTRUCT, active: bool) -> (RECT, Rgb) {
        let face = self.face(item, false, active);
        let rect = item.rcItem;
        let mut label = RECT {
            left: rect.left + self.px(12),
            top: rect.top + self.px(2),
            right: rect.right - self.px(12),
            bottom: rect.top + self.px(30),
        };
        if active {
            label.right = self.shiori(item.hDC, rect, face) - self.px(4);
        }
        let color = if active {
            self.theme.accent
        } else {
            self.theme.text
        };
        draw_label(item, label, color, gdi::DT_LEFT);
        let mut picture = inset(rect, self.px(8));
        picture.top = label.bottom;
        (picture, face)
    }

    /// A performance mode: its icon above its name.
    pub fn mode_tile(&self, item: &controls::DRAWITEMSTRUCT, icon: Icon, active: bool) {
        let face = self.face(item, false, active);
        let rect = item.rcItem;
        let color = if active {
            self.theme.accent
        } else {
            self.theme.text
        };
        let label = RECT {
            top: rect.bottom - self.px(28),
            bottom: rect.bottom - self.px(4),
            ..rect
        };
        let picture = RECT {
            top: rect.top + self.px(4),
            bottom: label.top,
            ..rect
        };
        draw_icon(
            item.hDC,
            centered(picture, self.px(24)),
            icon,
            false,
            color,
            face,
        );
        draw_label(item, label, color, gdi::DT_CENTER);
        if active {
            self.shiori(item.hDC, rect, face);
        }
    }

    /// A theme, shown as a small window in its real colours.
    pub fn theme_tile(&self, item: &controls::DRAWITEMSTRUCT, index: usize, active: bool) {
        let (picture, face) = self.tile(item, active);
        if THEMES[index].0 != "system" {
            self.small_window(item.hDC, picture, face, UiTheme::named(THEMES[index].0));
            return;
        }
        // "Windows" can be either, so it is half of each.
        self.small_window(item.hDC, picture, face, UiTheme::dark());
        let middle = (picture.left + picture.right) / 2;
        unsafe {
            let saved = gdi::SaveDC(item.hDC);
            let (left, top) = (picture.left, picture.top);
            gdi::IntersectClipRect(item.hDC, left, top, middle, picture.bottom);
            self.small_window(item.hDC, picture, face, UiTheme::light());
            gdi::RestoreDC(item.hDC, saved);
        }
    }

    fn small_window(&self, hdc: gdi::HDC, rect: RECT, behind: Rgb, theme: UiTheme) {
        let px = |value| self.px(value);
        let (back, edge) = (theme.background, theme.border);
        round_box(hdc, rect, px(8), px(1), back, edge, behind);
        let bar = |left: i32, top: i32, width: i32, color: Rgb, behind: Rgb| {
            let rect = RECT {
                left,
                top,
                right: left + width,
                bottom: top + px(4),
            };
            round_box(hdc, rect, px(2), 0, color, color, behind);
        };
        let whole = rect.right - rect.left;
        bar(
            rect.left + px(8),
            rect.top + px(7),
            whole / 3,
            theme.text,
            back,
        );
        let card = RECT {
            left: rect.left + px(7),
            top: rect.top + px(16),
            right: rect.right - px(7),
            bottom: rect.bottom - px(7),
        };
        round_box(hdc, card, px(5), px(1), theme.surface, edge, back);
        let middle = (card.top + card.bottom) / 2 - px(2);
        let left = card.left + px(6);
        bar(left, middle, whole / 4, theme.text_muted, theme.surface);
        let accent = px(14);
        let left = card.right - px(6) - accent;
        bar(left, middle, accent, theme.accent_fill, theme.surface);
    }

    /// A saved layout, shown as a map of its screens and windows.
    pub fn layout_tile(&self, item: &controls::DRAWITEMSTRUCT, layout: &Workspace) {
        let (picture, face) = self.tile(item, false);
        let map = layout_map(layout);
        let (width, height) = (map.bounds.width().max(1), map.bounds.height().max(1));
        let room = (picture.right - picture.left, picture.bottom - picture.top);
        let ratio = f64::min(
            f64::from(room.0) / f64::from(width),
            f64::from(room.1) / f64::from(height),
        );
        let size = |value: i32| (f64::from(value) * ratio).round() as i32;
        let left = picture.left + (room.0 - size(width)) / 2;
        let top = picture.top + (room.1 - size(height)) / 2;
        let place = |rect: &workspaces_core::Rect| RECT {
            left: left + size(rect.left - map.bounds.left),
            top: top + size(rect.top - map.bounds.top),
            right: left + size(rect.right - map.bounds.left),
            bottom: top + size(rect.bottom - map.bounds.top),
        };
        let theme = &self.theme;
        let line = self.px(1);
        for screen in &map.screens {
            let (back, edge) = (theme.background, theme.border);
            round_box(item.hDC, place(screen), self.px(6), line, back, edge, face);
        }
        let colors = ["sky", "sakura", "mint", "butter", "lilac", "peach"];
        for (index, window) in map.windows.iter().enumerate() {
            let color = self.palette(colors[index % colors.len()]);
            let (fill, edge) = if self.high_contrast() {
                (theme.background, theme.text)
            } else {
                (color, theme.background)
            };
            // Far enough in to stay clear of the screen's round corners.
            let rect = inset(place(window), 2 * line);
            round_box(
                item.hDC,
                rect,
                self.px(5),
                line,
                fill,
                edge,
                theme.background,
            );
        }
    }

    /// The app's own icon, or its first letter when it has none.
    pub fn app_icon(
        &self,
        hdc: gdi::HDC,
        mut rect: RECT,
        icon: ui::HICON,
        name: &str,
        font: gdi::HFONT,
    ) {
        let size = rect.right - rect.left;
        if !icon.is_null() {
            let (left, top) = (rect.left, rect.top);
            unsafe {
                ui::DrawIconEx(
                    hdc,
                    left,
                    top,
                    icon,
                    size,
                    size,
                    0,
                    null_mut(),
                    ui::DI_NORMAL,
                );
            }
            return;
        }
        let theme = &self.theme;
        let (fill, edge) = (theme.surface_raised, theme.border);
        round_box(hdc, rect, self.px(6), self.px(1), fill, edge, theme.surface);
        let letter: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
        let letter: Vec<u16> = letter.encode_utf16().collect();
        let (length, align) = (letter.len() as i32, gdi::DT_CENTER | gdi::DT_VCENTER);
        unsafe {
            let old = gdi::SelectObject(hdc, font);
            gdi::SetBkMode(hdc, gdi::TRANSPARENT as i32);
            gdi::SetTextColor(hdc, colorref(theme.text_muted));
            let align = align | gdi::DT_SINGLELINE | gdi::DT_NOPREFIX;
            gdi::DrawTextW(hdc, letter.as_ptr(), length, &mut rect, align);
            gdi::SelectObject(hdc, old);
        }
    }

    /// The big one: a bar that fills up, with the level written in it.
    /// `level` is the percentage and whether it is muted, if there is sound.
    pub fn main_slider(
        &self,
        hdc: gdi::HDC,
        slider: HWND,
        level: Option<(i32, bool)>,
        focused: bool,
        font: gdi::HFONT,
    ) {
        let theme = &self.theme;
        let mut all = RECT::default();
        unsafe {
            ui::GetClientRect(slider, &mut all);
        }
        fill_rect(hdc, &all, theme.background);
        let bar = inset(all, self.px(if focused { 4 } else { 2 }));
        let radius = (bar.bottom - bar.top) / 2;
        if focused {
            let (ring, gap) = (theme.focus_ring, theme.background);
            round_box(hdc, all, radius + self.px(4), self.px(2), gap, ring, gap);
        }
        let (percent, muted) = level.unwrap_or((0, true));
        let text = match level {
            None => "No sound output".to_owned(),
            Some((percent, true)) => format!("{percent}%, muted"),
            Some((percent, false)) => format!("{percent}%"),
        };
        let text: Vec<u16> = text.encode_utf16().collect();
        let split = bar.left + (bar.right - bar.left) * percent / 100;
        let done = if muted {
            (theme.text_muted, theme.background)
        } else {
            (theme.accent_fill, theme.accent_text)
        };
        let rest = (theme.surface_raised, theme.text);
        for (from, to, (fill, color)) in [(all.left, split, done), (split, all.right, rest)] {
            if from >= to {
                continue;
            }
            let edge = if fill == theme.surface_raised {
                theme.border
            } else {
                fill
            };
            let mut words = RECT {
                right: bar.right - self.px(16),
                ..bar
            };
            unsafe {
                let saved = gdi::SaveDC(hdc);
                gdi::IntersectClipRect(hdc, from, all.top, to, all.bottom);
                round_box(hdc, bar, radius, self.px(1), fill, edge, theme.background);
                gdi::SelectObject(hdc, font);
                gdi::SetBkMode(hdc, gdi::TRANSPARENT as i32);
                gdi::SetTextColor(hdc, colorref(color));
                let align = gdi::DT_RIGHT | gdi::DT_VCENTER | gdi::DT_SINGLELINE;
                gdi::DrawTextW(hdc, text.as_ptr(), text.len() as i32, &mut words, align);
                gdi::RestoreDC(hdc, saved);
            }
        }
    }

    pub fn slider(&self, hdc: gdi::HDC, slider: HWND, muted: bool, focused: bool) {
        let theme = &self.theme;
        let (mut all, mut thumb) = (RECT::default(), RECT::default());
        unsafe {
            ui::GetClientRect(slider, &mut all);
            let thumb = &mut thumb as *mut RECT as isize;
            ui::SendMessageW(slider, controls::TBM_GETTHUMBRECT, 0, thumb);
        }
        fill_rect(hdc, &all, theme.surface);
        let radius = self.px(8);
        let x = (thumb.left + thumb.right) / 2;
        let y = (all.top + all.bottom) / 2;
        let half = self.px(2);
        let fill = if muted {
            theme.text_muted
        } else {
            theme.accent
        };
        let track = RECT {
            left: all.left + self.px(4),
            top: y - half,
            right: all.right - self.px(4),
            bottom: y + half,
        };
        let rest = if self.high_contrast() {
            theme.background
        } else {
            theme.border
        };
        let edge = theme.border;
        round_box(hdc, track, half, self.px(1), rest, edge, theme.surface);
        let done = RECT { right: x, ..track };
        round_box(hdc, done, half, 0, fill, fill, theme.surface);
        let knob = RECT {
            left: x - radius,
            top: y - radius,
            right: x + radius,
            bottom: y + radius,
        };
        let (edge, width) = if focused {
            (theme.focus_ring, 2)
        } else {
            (fill, 5)
        };
        let middle = if focused { fill } else { theme.surface };
        fill_rect(hdc, &knob, theme.surface);
        // Redraw the track under the knob's corners.
        for (left, right, color) in [(knob.left, x, fill), (x, knob.right, rest)] {
            let part = RECT {
                left: left.max(track.left),
                right: right.min(track.right),
                ..track
            };
            fill_rect(hdc, &part, color);
        }
        round_box(
            hdc,
            knob,
            radius,
            self.px(width),
            middle,
            edge,
            theme.surface,
        );
    }
}
