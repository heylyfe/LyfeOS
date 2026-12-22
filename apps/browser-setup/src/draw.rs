//! Everything this window paints itself: cards, switches, line icons and the
//! small picture of Brave.

use crate::EXTRAS;
use design_tokens::ui::win32::fill_rect;
use design_tokens::ui::win32::smooth::{
    arc, centered, dot, draw_shape, inset, line, mix, path, round_box, Point, PEN,
};
use design_tokens::ui::{colorref, Metrics, UiTheme};
use design_tokens::{Rgb, TokenSet};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;

const CARD_RADIUS: i32 = 20;
const RADIUS: i32 = 12;
const CENTER: u32 = gdi::DT_CENTER;
const LEFT: u32 = gdi::DT_LEFT;

#[derive(Clone, Copy)]
pub struct Fonts {
    pub body: gdi::HFONT,
    pub bold: gdi::HFONT,
    pub small: gdi::HFONT,
    pub title: gdi::HFONT,
}

pub struct Painter {
    pub theme: UiTheme,
    pub dpi: u32,
    pub fonts: Fonts,
}

/// The line icon of an extra, as a distance on a 24 by 24 grid.
fn icon(id: &str, at: Point) -> f32 {
    let ring = |center, radius| dot(at, center, radius).abs() - PEN;
    let lines = |points: &[Point]| path(at, points);
    match id {
        // A coin.
        "rewards" => ring((12.0, 12.0), 8.5).min(lines(&[(12.0, 8.5), (12.0, 15.5)])),
        "wallet" => lines(&[
            (17.0, 7.5),
            (17.0, 4.5),
            (5.5, 4.5),
            (3.5, 6.0),
            (3.5, 19.0),
            (20.5, 19.0),
            (20.5, 7.5),
            (4.5, 7.5),
        ])
        .min(dot(at, (16.5, 13.25), 1.5)),
        // A key.
        "vpn" => ring((8.0, 15.5), 4.2)
            .min(lines(&[(11.0, 12.5), (19.5, 4.0)]))
            .min(lines(&[(16.0, 7.5), (19.0, 10.5)])),
        // A speech bubble.
        "leo" => lines(&[
            (4.0, 5.0),
            (20.0, 5.0),
            (20.0, 16.0),
            (11.0, 16.0),
            (7.0, 19.8),
            (7.0, 16.0),
            (4.0, 16.0),
            (4.0, 5.0),
        ]),
        "news" => lines(&[
            (4.0, 4.5),
            (20.0, 4.5),
            (20.0, 19.5),
            (4.0, 19.5),
            (4.0, 4.5),
        ])
        .min(lines(&[(8.0, 9.0), (16.0, 9.0)]))
        .min(lines(&[(8.0, 12.5), (16.0, 12.5)]))
        .min(lines(&[(8.0, 16.0), (12.5, 16.0)])),
        // A camera.
        "talk" => lines(&[
            (3.5, 6.5),
            (14.5, 6.5),
            (14.5, 17.5),
            (3.5, 17.5),
            (3.5, 6.5),
        ])
        .min(lines(&[
            (14.5, 11.0),
            (20.5, 7.5),
            (20.5, 16.5),
            (14.5, 13.0),
        ])),
        // Something sent away.
        "reports" => lines(&[(4.0, 15.0), (4.0, 19.5), (20.0, 19.5), (20.0, 15.0)])
            .min(lines(&[(12.0, 15.0), (12.0, 4.5)]))
            .min(lines(&[(7.5, 9.0), (12.0, 4.5), (16.5, 9.0)])),
        // A sleeping tab.
        "memory-saver" => {
            let moon = dot(at, (12.0, 12.0), 8.5).max(-dot(at, (16.0, 8.5), 7.0));
            moon.abs() - PEN
        }
        // A power button.
        _ => arc(at, (12.0, 13.0), 7.5, (0.0, 1.0), 2.45).min(line(
            at,
            (12.0, 4.0),
            (12.0, 11.5),
            PEN,
        )),
    }
}

fn palette(name: &str) -> Rgb {
    let missing = Rgb {
        r: 128,
        g: 128,
        b: 128,
    };
    TokenSet::embedded().palette_color(name).unwrap_or(missing)
}

/// Paints a colour for every pixel at once; one call per pixel is too slow
/// for something this large.
fn pixels(hdc: gdi::HDC, rect: RECT, color: impl Fn(f32, f32) -> Rgb) {
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    if width <= 0 || height <= 0 {
        return;
    }
    let mut bits = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let Rgb { r, g, b } = color(x as f32 + 0.5, y as f32 + 0.5);
            bits.push(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b));
        }
    }
    let info = gdi::BITMAPINFO {
        bmiHeader: gdi::BITMAPINFOHEADER {
            biSize: size_of::<gdi::BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Rows from top to bottom.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        gdi::SetDIBitsToDevice(
            hdc,
            rect.left,
            rect.top,
            width as u32,
            height as u32,
            0,
            0,
            0,
            height as u32,
            bits.as_ptr().cast(),
            &info,
            gdi::DIB_RGB_COLORS,
        );
    }
}

/// A round box on top of a picture, where `round_box` needs one colour behind.
fn round_over(hdc: gdi::HDC, rect: RECT, radius: i32, fill: Rgb) {
    let r = radius as f32;
    for y in 0..radius {
        for x in 0..radius {
            let cover = (r - (r - x as f32 - 0.5).hypot(r - y as f32 - 0.5) + 0.5).clamp(0.0, 1.0);
            for px in [rect.left + x, rect.right - 1 - x] {
                for py in [rect.top + y, rect.bottom - 1 - y] {
                    unsafe {
                        let [r, g, b, _] = gdi::GetPixel(hdc, px, py).to_le_bytes();
                        let color = mix(Rgb { r, g, b }, fill, cover);
                        gdi::SetPixelV(hdc, px, py, colorref(color));
                    }
                }
            }
        }
    }
    let (left, right) = (rect.left + radius, rect.right - radius);
    let (top, bottom) = (rect.top + radius, rect.bottom - radius);
    fill_rect(
        hdc,
        &RECT {
            left,
            right,
            ..rect
        },
        fill,
    );
    fill_rect(
        hdc,
        &RECT {
            top,
            bottom,
            ..rect
        },
        fill,
    );
}

/// Paints into memory first, so nothing flickers.
pub fn buffered(hdc: gdi::HDC, rect: RECT, paint: impl FnOnce(gdi::HDC)) {
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    unsafe {
        let memory = gdi::CreateCompatibleDC(hdc);
        let bitmap = gdi::CreateCompatibleBitmap(hdc, width, height);
        let old = gdi::SelectObject(memory, bitmap);
        gdi::SetViewportOrgEx(memory, -rect.left, -rect.top, null_mut());
        paint(memory);
        let (left, top) = (rect.left, rect.top);
        gdi::BitBlt(
            hdc,
            left,
            top,
            width,
            height,
            memory,
            left,
            top,
            gdi::SRCCOPY,
        );
        gdi::SelectObject(memory, old);
        gdi::DeleteObject(bitmap);
        gdi::DeleteDC(memory);
    }
}

impl Painter {
    pub fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    /// A box in 96-DPI pixels, counted from the corner of `from`.
    fn part(&self, from: RECT, left: i32, top: i32, width: i32, height: i32) -> RECT {
        let (left, top) = (from.left + self.px(left), from.top + self.px(top));
        RECT {
            left,
            top,
            right: left + self.px(width),
            bottom: top + self.px(height),
        }
    }

    fn text(
        &self,
        hdc: gdi::HDC,
        text: &str,
        mut rect: RECT,
        font: gdi::HFONT,
        color: Rgb,
        align: u32,
    ) {
        let text: Vec<u16> = text.encode_utf16().collect();
        let how = align | gdi::DT_VCENTER | gdi::DT_SINGLELINE | gdi::DT_NOPREFIX;
        unsafe {
            let old = gdi::SelectObject(hdc, font);
            gdi::SetBkMode(hdc, gdi::TRANSPARENT as i32);
            gdi::SetTextColor(hdc, colorref(color));
            gdi::DrawTextW(hdc, text.as_ptr(), text.len() as i32, &mut rect, how);
            gdi::SelectObject(hdc, old);
        }
    }

    fn icon(&self, hdc: gdi::HDC, rect: RECT, id: &str, color: Rgb, behind: Rgb) {
        draw_shape(hdc, rect, color, behind, |x, y| icon(id, (x, y)));
    }

    pub fn card(&self, hdc: gdi::HDC, rect: RECT) {
        let theme = &self.theme;
        round_box(
            hdc,
            rect,
            self.px(CARD_RADIUS),
            self.px(1),
            theme.surface,
            theme.border,
            theme.background,
        );
    }

    /// The number of a step.
    pub fn number(&self, hdc: gdi::HDC, rect: RECT, number: usize) {
        let theme = &self.theme;
        let (fill, edge) = (theme.surface_raised, theme.border);
        let radius = (rect.right - rect.left) / 2;
        round_box(hdc, rect, radius, self.px(1), fill, edge, theme.surface);
        let number = number.to_string();
        self.text(hdc, &number, rect, self.fonts.bold, theme.text, CENTER);
    }

    fn focus(&self, item: &controls::DRAWITEMSTRUCT, behind: Rgb) {
        fill_rect(item.hDC, &item.rcItem, behind);
        if item.itemState & controls::ODS_FOCUS != 0 {
            let ring = self.theme.focus_ring;
            let (radius, width) = (self.px(RADIUS), self.px(2));
            round_box(item.hDC, item.rcItem, radius, width, behind, ring, behind);
        }
    }

    pub fn button(&self, item: &controls::DRAWITEMSTRUCT, label: &str, primary: bool) {
        let theme = &self.theme;
        self.focus(item, theme.background);
        let disabled = item.itemState & controls::ODS_DISABLED != 0;
        let pressed = item.itemState & controls::ODS_SELECTED != 0;
        let (mut fill, mut edge, color, font) = if disabled {
            let quiet = theme.background;
            (quiet, theme.border, theme.text_muted, self.fonts.body)
        } else if primary {
            let fill = theme.accent_fill;
            (fill, fill, theme.accent_text, self.fonts.bold)
        } else {
            let fill = theme.surface_raised;
            (fill, theme.border, theme.text, self.fonts.body)
        };
        if pressed {
            fill = mix(fill, theme.background, 0.2);
            edge = mix(edge, theme.background, 0.2);
        }
        // Room for the focus ring, so that nothing moves when it shows.
        let face = inset(item.rcItem, self.px(4));
        let radius = self.px(RADIUS - 4);
        let behind = theme.background;
        round_box(item.hDC, face, radius, self.px(1), fill, edge, behind);
        self.text(item.hDC, label, face, font, color, CENTER);
    }

    /// Words only, for a quiet action.
    pub fn link(&self, item: &controls::DRAWITEMSTRUCT, label: &str) {
        let theme = &self.theme;
        self.focus(item, theme.background);
        let color = if item.itemState & controls::ODS_DISABLED != 0 {
            theme.text_muted
        } else {
            theme.accent
        };
        self.text(item.hDC, label, item.rcItem, self.fonts.body, color, CENTER);
    }

    /// One row: icon, words, and a switch at the end.
    pub fn switch(&self, item: &controls::DRAWITEMSTRUCT, index: usize, on: bool) {
        let theme = &self.theme;
        let (hdc, rect, behind) = (item.hDC, item.rcItem, theme.surface);
        let extra = &EXTRAS[index];
        self.focus(item, behind);
        let height = rect.bottom - rect.top;
        let left = RECT {
            left: rect.left + self.px(8),
            right: rect.left + self.px(28),
            ..rect
        };
        let ink = if on { theme.text } else { theme.text_muted };
        self.icon(hdc, centered(left, self.px(20)), extra.id, ink, behind);
        let words = RECT {
            left: rect.left + self.px(40),
            right: rect.right - self.px(60),
            ..rect
        };
        self.text(hdc, extra.name, words, self.fonts.body, theme.text, LEFT);

        let top = rect.top + (height - self.px(24)) / 2;
        let track = RECT {
            left: rect.right - self.px(52),
            top,
            right: rect.right - self.px(8),
            bottom: top + self.px(24),
        };
        let (fill, edge, knob) = if on {
            (theme.accent_fill, theme.accent_fill, theme.accent_text)
        } else {
            (theme.surface_raised, theme.text_muted, theme.text_muted)
        };
        round_box(hdc, track, self.px(12), self.px(1), fill, edge, behind);
        let size = self.px(if on { 16 } else { 12 });
        let middle = if on { track.right } else { track.left } + self.px(if on { -12 } else { 12 });
        let place = RECT {
            left: middle - self.px(12),
            right: middle + self.px(12),
            ..track
        };
        let place = centered(place, size);
        round_box(hdc, place, size / 2, 0, knob, knob, fill);
    }

    /// A small Brave whose clutter follows the switches. `shows` says whether
    /// a switch is on.
    pub fn browser(&self, hdc: gdi::HDC, rect: RECT, shows: impl Fn(&str) -> bool) {
        let theme = &self.theme;
        let frame = theme.surface_raised;
        let round = |rect: RECT, radius: i32, fill: Rgb, behind: Rgb| {
            round_box(hdc, rect, self.px(radius), 0, fill, fill, behind);
        };
        round_box(
            hdc,
            rect,
            self.px(CARD_RADIUS),
            self.px(1),
            frame,
            theme.border,
            theme.background,
        );
        let ink = theme.text_muted;

        // Tabs. The open one carries the ribbon; the others can sleep.
        let tab = self.part(rect, 14, 10, 124, 32);
        round(tab, 10, theme.background, frame);
        let ribbon = self.part(tab, 12, 0, 6, 18);
        fill_rect(hdc, &ribbon, palette("rose"));
        round(
            self.part(tab, 28, 13, 60, 6),
            3,
            theme.text,
            theme.background,
        );
        let sleeping = shows("memory-saver");
        for left in [144, 252] {
            let tab = self.part(rect, left, 10, 102, 32);
            if sleeping {
                let moon = self.part(tab, 12, 9, 14, 14);
                self.icon(hdc, moon, "memory-saver", ink, frame);
                let faint = mix(frame, ink, 0.35);
                round(self.part(tab, 34, 13, 44, 6), 3, faint, frame);
            } else {
                let fill = mix(frame, theme.background, 0.5);
                round(tab, 10, fill, frame);
                round(self.part(tab, 12, 13, 66, 6), 3, ink, fill);
            }
        }

        // The address bar gets shorter for every button next to it.
        let mut right = 438;
        if shows("vpn") {
            right -= 48;
            let pill = self.part(rect, right, 53, 44, 22);
            let fill = palette("mint");
            round(pill, 11, fill, frame);
            self.text(hdc, "VPN", pill, self.fonts.small, palette("ink"), CENTER);
        }
        for id in ["reports", "leo", "wallet", "rewards"] {
            if shows(id) {
                right -= 28;
                let place = self.part(rect, right, 55, 18, 18);
                self.icon(hdc, place, id, theme.text, frame);
            }
        }
        let back = self.part(rect, 16, 56, 16, 16);
        draw_shape(hdc, back, theme.text, frame, |x, y| {
            path((x, y), &[(15.0, 4.0), (7.0, 12.0), (15.0, 20.0)])
        });
        let bar = self.part(rect, 42, 50, right - 42 - 8, 28);
        round(bar, 10, theme.background, frame);
        round(self.part(bar, 12, 11, 72, 6), 3, ink, theme.background);

        // The new tab page: a view, and what stands in front of it.
        let page = RECT {
            left: rect.left + self.px(10),
            top: rect.top + self.px(88),
            right: rect.right - self.px(10),
            bottom: rect.bottom - self.px(10),
        };
        self.view(hdc, page, frame);
        let ink = palette("ink");
        let panel = |place: RECT, color: &str, id: &str, name: &str| {
            let fill = palette(color);
            round_over(hdc, place, self.px(10), fill);
            self.icon(hdc, self.part(place, 10, 9, 16, 16), id, ink, fill);
            let words = self.part(place, 32, 7, 80, 20);
            self.text(hdc, name, words, self.fonts.small, ink, LEFT);
            fill
        };
        let bars = |place: RECT, fill: Rgb, rows: &[(i32, i32, i32)]| {
            let color = mix(fill, ink, 0.45);
            for (left, top, width) in rows {
                round(self.part(place, *left, *top, *width, 5), 2, color, fill);
            }
        };
        if shows("rewards") {
            let place = self.part(page, 12, 12, 142, 64);
            let fill = panel(place, "peach", "rewards", "Rewards");
            bars(place, fill, &[(12, 36, 104), (12, 48, 70)]);
        }
        if shows("wallet") {
            let place = self.part(page, 164, 12, 142, 64);
            let fill = panel(place, "lavender", "wallet", "Wallet");
            bars(place, fill, &[(12, 36, 88), (12, 48, 110)]);
        }
        if shows("news") {
            let place = self.part(page, 12, 86, 142, 104);
            let fill = panel(place, "butter", "news", "News");
            let rows = [(12, 38, 116), (12, 50, 84), (12, 68, 108), (12, 80, 60)];
            bars(place, fill, &rows);
        }
        if shows("talk") {
            let place = self.part(page, 164, 126, 142, 64);
            let fill = panel(place, "sakura", "talk", "Talk");
            bars(place, fill, &[(12, 36, 96), (12, 48, 56)]);
        }
        if shows("leo") {
            let place = self.part(page, 316, 12, 104, 178);
            let fill = panel(place, "mint", "leo", "Leo AI");
            let rows = [
                (12, 42, 80),
                (12, 54, 62),
                (12, 66, 72),
                (32, 90, 60),
                (32, 102, 60),
                (12, 126, 78),
                (12, 138, 50),
            ];
            bars(place, fill, &rows);
        }
    }

    /// A morning by the hills. High contrast gets a plain page.
    fn view(&self, hdc: gdi::HDC, page: RECT, behind: Rgb) {
        if self.theme.name == "high-contrast" {
            fill_rect(hdc, &page, self.theme.background);
            return;
        }
        let (width, height) = (
            (page.right - page.left) as f32,
            (page.bottom - page.top) as f32,
        );
        let unit = height / 200.0;
        let radius = self.px(RADIUS) as f32;
        let paper = palette("paper");
        let sky = mix(palette("sky"), paper, 0.25);
        let sun = mix(palette("rose"), palette("sakura"), 0.35);
        let far = mix(palette("lilac"), palette("sky"), 0.35);
        let middle = mix(palette("cobalt"), palette("lilac"), 0.45);
        let near = mix(palette("cobalt"), palette("ink"), 0.45);
        let over = |under: Rgb, color: Rgb, distance: f32| {
            mix(under, color, (0.5 - distance).clamp(0.0, 1.0))
        };
        pixels(hdc, page, |px, py| {
            let (x, y) = (px / unit, py / unit);
            let mut color = sky;
            color = over(color, sun, ((x - 214.0).hypot(y - 84.0) - 44.0) * unit);
            // One mountain with a snow cap, then two ridges.
            let side = (x - 292.0).abs();
            let peak = 58.0 + side * 0.62 - (side - 9.0).min(0.0) * 0.3;
            let far_ridge = peak.min(142.0 + 7.0 * (x * 0.021 + 0.6).sin());
            let snow = 84.0 + 4.0 * (x * 0.3).sin();
            let mountain = over(far, paper, (y - snow) * unit);
            color = over(color, mountain, (far_ridge - y) * unit);
            let ridge = 146.0 + 14.0 * (x * 0.017 + 2.2).sin() + 4.0 * (x * 0.05).sin();
            color = over(color, middle, (ridge - y) * unit);
            let ridge = 174.0 + 11.0 * (x * 0.013 + 0.4).sin() + 3.0 * (x * 0.041 + 1.0).sin();
            color = over(color, near, (ridge - y) * unit);
            // Soft corners.
            let dx = (radius - px.min(width - px)).max(0.0);
            let dy = (radius - py.min(height - py)).max(0.0);
            over(color, behind, radius - dx.hypot(dy))
        });
    }
}
