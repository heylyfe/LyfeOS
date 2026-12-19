//! Painting: palette, fonts, and the row/empty-state primitives.
//!
//! Solid surfaces only (no acrylic, blur or shaders), original vector-ish icons
//! drawn with GDI, and no animation of any kind - so idle cost is zero and
//! reduced-motion users get the same calm UI.

use std::ops::Range;

use search_core::model::{SearchHit, Source};

use super::glyph::Raster;
use super::icon_cache::IconEntry;
use super::icon_tone;
use super::win32::*;

pub const PAPER: u32 = rgb(0xF5, 0xF5, 0xF2);
pub const INK: u32 = rgb(0x17, 0x17, 0x1B);
pub const COBALT: u32 = rgb(0x18, 0x45, 0xF5);
pub const SKY: u32 = rgb(0xA6, 0xC9, 0xF5);
pub const LILAC: u32 = rgb(0xC4, 0xB5, 0xED);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
    HighContrast,
}

/// Solid-surface palette. The full token set is kept even where the current
/// screens use a subset, so future views share one audited palette.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: u32,
    pub surface: u32,
    pub surface_alt: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub accent_text: u32,
    pub sky: u32,
    pub lilac: u32,
    pub selection: u32,
    pub selection_bar: u32,
    pub badge_app_bg: u32,
    pub badge_set_bg: u32,
    pub badge_file_bg: u32,
    pub badge_app_fg: u32,
    pub badge_set_fg: u32,
    pub badge_file_fg: u32,
    pub input_bg: u32,
    pub footer_bg: u32,
    pub scroll: u32,
    pub shadow: u32,
    /// Hairline rules, tinted with the shared pastel palette.
    pub rule: u32,
    /// Inactive chips and small controls.
    pub chip_bg: u32,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            bg: PAPER,
            surface: rgb(0xFF, 0xFF, 0xFF),
            surface_alt: rgb(0xEF, 0xEF, 0xEA),
            border: rgb(0xE2, 0xE2, 0xDB),
            text: INK,
            muted: rgb(0x6B, 0x6B, 0x72),
            accent: COBALT,
            accent_text: rgb(0xFF, 0xFF, 0xFF),
            sky: SKY,
            lilac: LILAC,
            selection: mix(rgb(0xE9, 0xEE, 0xFD), LILAC, 0.28),
            selection_bar: COBALT,
            badge_app_bg: rgb(0xE4, 0xEA, 0xFE),
            badge_set_bg: rgb(0xEF, 0xE9, 0xFA),
            badge_file_bg: rgb(0xE2, 0xEE, 0xFB),
            badge_app_fg: COBALT,
            badge_set_fg: rgb(0x6B, 0x4F, 0xA8),
            badge_file_fg: rgb(0x2D, 0x5C, 0x8F),
            input_bg: rgb(0xFF, 0xFF, 0xFF),
            footer_bg: rgb(0xEF, 0xEF, 0xEA),
            scroll: mix(rgb(0xD4, 0xD4, 0xCB), LILAC, 0.50),
            shadow: rgb(0x00, 0x00, 0x00),
            rule: mix(rgb(0xE2, 0xE2, 0xDB), SKY, 0.45),
            chip_bg: mix(rgb(0xEF, 0xEF, 0xEA), SKY, 0.30),
        }
    }

    pub fn dark() -> Self {
        Self {
            bg: INK,
            surface: rgb(0x1E, 0x1E, 0x24),
            surface_alt: rgb(0x24, 0x24, 0x2B),
            border: rgb(0x32, 0x32, 0x3A),
            text: PAPER,
            muted: rgb(0xA0, 0xA0, 0xA8),
            accent: rgb(0x7C, 0x93, 0xFF),
            accent_text: rgb(0x10, 0x10, 0x14),
            sky: rgb(0x5B, 0x7F, 0xC4),
            lilac: LILAC,
            selection: rgb(0x2A, 0x2E, 0x4E),
            selection_bar: rgb(0x7C, 0x93, 0xFF),
            badge_app_bg: rgb(0x2A, 0x2F, 0x4A),
            badge_set_bg: rgb(0x33, 0x2B, 0x45),
            badge_file_bg: rgb(0x23, 0x33, 0x4A),
            badge_app_fg: rgb(0x9F, 0xB0, 0xFF),
            badge_set_fg: rgb(0xD2, 0xC4, 0xF2),
            badge_file_fg: rgb(0x9B, 0xC4, 0xEE),
            input_bg: rgb(0x1E, 0x1E, 0x24),
            footer_bg: rgb(0x1B, 0x1B, 0x20),
            scroll: mix(rgb(0x3A, 0x3A, 0x44), LILAC, 0.32),
            shadow: rgb(0x00, 0x00, 0x00),
            rule: mix(rgb(0x32, 0x32, 0x3A), LILAC, 0.30),
            chip_bg: mix(rgb(0x24, 0x24, 0x2B), LILAC, 0.18),
        }
    }

    pub fn high_contrast() -> Self {
        let window = sys_color(COLOR_WINDOW);
        let text = sys_color(COLOR_WINDOWTEXT);
        let highlight = sys_color(COLOR_HIGHLIGHT);
        let highlight_text = sys_color(COLOR_HIGHLIGHTTEXT);
        Self {
            bg: window,
            surface: window,
            surface_alt: sys_color(COLOR_BTNFACE),
            border: text,
            text,
            muted: text,
            accent: highlight,
            accent_text: highlight_text,
            sky: highlight,
            lilac: highlight,
            selection: highlight,
            selection_bar: highlight,
            badge_app_bg: window,
            badge_set_bg: window,
            badge_file_bg: window,
            badge_app_fg: text,
            badge_set_fg: text,
            badge_file_fg: text,
            input_bg: window,
            footer_bg: window,
            scroll: text,
            shadow: text,
            rule: text,
            chip_bg: sys_color(COLOR_BTNFACE),
        }
    }

    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Light => Self::light(),
            Theme::Dark => Self::dark(),
            Theme::HighContrast => Self::high_contrast(),
        }
    }

    pub fn badge(&self, source: Source) -> (u32, u32) {
        match source {
            Source::App => (self.badge_app_bg, self.badge_app_fg),
            Source::Setting => (self.badge_set_bg, self.badge_set_fg),
            Source::File | Source::Folder => (self.badge_file_bg, self.badge_file_fg),
            Source::Search => (self.badge_set_bg, self.badge_set_fg),
        }
    }

    #[allow(dead_code)]
    pub fn selected_text(&self, theme: Theme) -> u32 {
        if theme == Theme::HighContrast {
            sys_color(COLOR_HIGHLIGHTTEXT)
        } else {
            self.text
        }
    }
}

const COLOR_WINDOW: i32 = 5;
const COLOR_WINDOWTEXT: i32 = 8;
const COLOR_HIGHLIGHT: i32 = 13;
const COLOR_HIGHLIGHTTEXT: i32 = 14;
const COLOR_BTNFACE: i32 = 15;

fn sys_color(index: i32) -> u32 {
    // GetSysColor is cheap; declared here to keep win32.rs focused.
    #[link(name = "user32")]
    extern "system" {
        fn GetSysColor(index: i32) -> u32;
    }
    unsafe { GetSysColor(index) }
}

// ---------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct Fonts {
    pub input: HFONT,
    pub title: HFONT,
    pub title_strong: HFONT,
    pub subtitle: HFONT,
    pub badge: HFONT,
    pub footer: HFONT,
    pub mono: HFONT,
    pub section: HFONT,
}

fn muldiv(number: i32, numerator: i32, denominator: i32) -> i32 {
    ((number as i64 * numerator as i64) / denominator as i64) as i32
}

fn font(size_pt: i32, weight: i32, face: &str, dpi: i32) -> HFONT {
    let height = -muldiv(size_pt, dpi, 72);
    let face = wide(face);
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            0,
            0,
            CLEARTYPE_QUALITY,
            DEFAULT_PITCH,
            face.as_ptr(),
        )
    }
}

impl Fonts {
    pub fn create(dpi: i32) -> Self {
        Self {
            input: font(19, FW_NORMAL, "Segoe UI Variable Display", dpi),
            title: font(11, FW_SEMIBOLD, "Segoe UI Variable Text", dpi),
            title_strong: font(11, FW_BOLD, "Segoe UI Variable Text", dpi),
            subtitle: font(9, FW_NORMAL, "Segoe UI Variable Text", dpi),
            badge: font(7, FW_BOLD, "Segoe UI Variable Text", dpi),
            footer: font(9, FW_NORMAL, "Segoe UI Variable Text", dpi),
            mono: font(9, FW_NORMAL, "Cascadia Mono", dpi),
            section: font(8, FW_BOLD, "Segoe UI Variable Text", dpi),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for handle in [
                self.input,
                self.title,
                self.title_strong,
                self.subtitle,
                self.badge,
                self.footer,
                self.mono,
                self.section,
            ] {
                if handle != 0 {
                    DeleteObject(handle);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// GDI helpers
// ---------------------------------------------------------------------------

pub struct Paint {
    pub hdc: HDC,
    pub dpi: i32,
    pub palette: Palette,
    pub theme: Theme,
}

impl Paint {
    pub fn s(&self, value: i32) -> i32 {
        muldiv(value, self.dpi, 96)
    }

    pub fn fill(&self, rect: RECT, color: u32) {
        unsafe {
            SetDCBrushColor(self.hdc, color);
            FillRect(self.hdc, &rect, GetStockObject(DC_BRUSH));
        }
    }

    pub fn fill_round(&self, rect: RECT, radius: i32, color: u32) {
        if self.theme == Theme::HighContrast {
            self.fill(rect, color);
            return;
        }
        unsafe {
            let brush = GetStockObject(DC_BRUSH);
            let pen = GetStockObject(NULL_PEN);
            SetDCBrushColor(self.hdc, color);
            let old_brush = SelectObject(self.hdc, brush);
            let old_pen = SelectObject(self.hdc, pen);
            RoundRect(self.hdc, rect.left, rect.top, rect.right, rect.bottom, radius, radius);
            SelectObject(self.hdc, old_brush);
            SelectObject(self.hdc, old_pen);
        }
    }

    pub fn stroke_round(&self, rect: RECT, radius: i32, color: u32, width: i32) {
        if self.theme == Theme::HighContrast {
            // Keep a visible 1px rectangle in high contrast.
            let brush = unsafe { CreateSolidBrush(color) };
            unsafe {
                FrameRect(self.hdc, &rect, brush);
                DeleteObject(brush);
            }
            return;
        }
        unsafe {
            let brush = GetStockObject(NULL_BRUSH);
            let old_brush = SelectObject(self.hdc, brush);
            if width <= 1 {
                SetDCPenColor(self.hdc, color);
                let pen = GetStockObject(DC_PEN);
                let old_pen = SelectObject(self.hdc, pen);
                RoundRect(self.hdc, rect.left, rect.top, rect.right, rect.bottom, radius, radius);
                SelectObject(self.hdc, old_pen);
            } else {
                let pen = CreatePen(PS_SOLID, width, color);
                let old_pen = SelectObject(self.hdc, pen);
                RoundRect(self.hdc, rect.left, rect.top, rect.right, rect.bottom, radius, radius);
                SelectObject(self.hdc, old_pen);
                DeleteObject(pen);
            }
            SelectObject(self.hdc, old_brush);
        }
    }

    pub fn line(&self, x1: i32, y1: i32, x2: i32, y2: i32, color: u32, width: i32) {
        unsafe {
            if width <= 1 {
                SetDCPenColor(self.hdc, color);
                let pen = GetStockObject(DC_PEN);
                let old = SelectObject(self.hdc, pen);
                MoveToEx(self.hdc, x1, y1, std::ptr::null_mut());
                LineTo(self.hdc, x2, y2);
                SelectObject(self.hdc, old);
            } else {
                let pen = CreatePen(PS_SOLID, width, color);
                let old = SelectObject(self.hdc, pen);
                MoveToEx(self.hdc, x1, y1, std::ptr::null_mut());
                LineTo(self.hdc, x2, y2);
                SelectObject(self.hdc, old);
                DeleteObject(pen);
            }
        }
    }

    pub fn rect_outline(&self, rect: RECT, color: u32, width: i32) {
        unsafe {
            let brush = GetStockObject(NULL_BRUSH);
            let old_brush = SelectObject(self.hdc, brush);
            if width <= 1 {
                SetDCPenColor(self.hdc, color);
                let pen = GetStockObject(DC_PEN);
                let old_pen = SelectObject(self.hdc, pen);
                Rectangle(self.hdc, rect.left, rect.top, rect.right, rect.bottom);
                SelectObject(self.hdc, old_pen);
            } else {
                let pen = CreatePen(PS_SOLID, width, color);
                let old_pen = SelectObject(self.hdc, pen);
                Rectangle(self.hdc, rect.left, rect.top, rect.right, rect.bottom);
                SelectObject(self.hdc, old_pen);
                DeleteObject(pen);
            }
            SelectObject(self.hdc, old_brush);
        }
    }

    pub fn text_height(&self, font: HFONT) -> i32 {
        self.text_size(font, "Ag").cy
    }

    pub fn text_size(&self, font: HFONT, text: &str) -> SIZE {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            let old = SelectObject(self.hdc, font);
            GetTextExtentPoint32W(self.hdc, units.as_ptr(), units.len() as i32, &mut size);
            SelectObject(self.hdc, old);
        }
        size
    }

    pub fn text_width(&self, font: HFONT, text: &str) -> i32 {
        self.text_size(font, text).cx
    }

    pub fn text(&self, font: HFONT, text: &str, rect: RECT, color: u32, format: u32) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut rect = rect;
        unsafe {
            let old = SelectObject(self.hdc, font);
            SetTextColor(self.hdc, color);
            SetBkMode(self.hdc, TRANSPARENT);
            DrawTextW(
                self.hdc,
                units.as_ptr(),
                units.len() as i32,
                &mut rect,
                format | DT_NOPREFIX,
            );
            SelectObject(self.hdc, old);
        }
    }

    pub fn text_at(&self, font: HFONT, text: &str, x: i32, y: i32, color: u32) {
        let units: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.hdc, font);
            SetTextColor(self.hdc, color);
            SetBkMode(self.hdc, TRANSPARENT);
            TextOutW(self.hdc, x, y, units.as_ptr(), units.len() as i32);
            SelectObject(self.hdc, old);
        }
    }

    /// Draw a title with matched ranges highlighted, ellipsized to `max_x`.
    pub fn title_with_ranges(
        &self,
        font: HFONT,
        text: &str,
        ranges: &[Range<u32>],
        x: i32,
        y: i32,
        max_x: i32,
        color: u32,
        match_color: u32,
    ) {
        let chars: Vec<char> = text.chars().collect();
        let mut index = 0usize;
        let mut cursor_x = x;
        unsafe {
            let old_font = SelectObject(self.hdc, font);
            SetTextColor(self.hdc, color);
            SetBkMode(self.hdc, TRANSPARENT);
            while index < chars.len() {
                let matched = ranges
                    .iter()
                    .any(|r| (r.start as usize) <= index && index < r.end as usize);
                let mut end = index + 1;
                while end < chars.len() {
                    let next = ranges
                        .iter()
                        .any(|r| (r.start as usize) <= end && end < r.end as usize);
                    if next != matched {
                        break;
                    }
                    end += 1;
                }
                let segment: String = chars[index..end].iter().collect();
                let units: Vec<u16> = segment.encode_utf16().collect();
                let mut size = SIZE::default();
                GetTextExtentPoint32W(self.hdc, units.as_ptr(), units.len() as i32, &mut size);
                if cursor_x + size.cx > max_x {
                    // Ellipsis for the remainder.
                    let ellipsis: Vec<u16> = "…".encode_utf16().collect();
                    let mut ellipsis_size = SIZE::default();
                    GetTextExtentPoint32W(
                        self.hdc,
                        ellipsis.as_ptr(),
                        ellipsis.len() as i32,
                        &mut ellipsis_size,
                    );
                    if max_x - cursor_x > ellipsis_size.cx {
                        TextOutW(
                            self.hdc,
                            cursor_x,
                            y,
                            ellipsis.as_ptr(),
                            ellipsis.len() as i32,
                        );
                    }
                    break;
                }
                SetTextColor(self.hdc, if matched { match_color } else { color });
                TextOutW(self.hdc, cursor_x, y, units.as_ptr(), units.len() as i32);
                cursor_x += size.cx;
                index = end;
            }
            SelectObject(self.hdc, old_font);
        }
    }
}

// ---------------------------------------------------------------------------
// Original little icons (GDI geometry, no image assets)
// ---------------------------------------------------------------------------

pub fn draw_seal(paint: &Paint, rect: RECT) {
    paint.fill_round(rect, paint.s(5), paint.palette.accent);
    let cx = (rect.left + rect.right) / 2;
    let cy = (rect.top + rect.bottom) / 2;
    let r = paint.s(4);
    // Magnifier: ring + handle, in the accent text color.
    let ink = paint.palette.accent_text;
    unsafe {
        let pen = CreatePen(PS_SOLID, paint.s(2).max(1), ink);
        let old = SelectObject(paint.hdc, pen);
        let brush = GetStockObject(NULL_BRUSH);
        let old_brush = SelectObject(paint.hdc, brush);
        Ellipse(paint.hdc, cx - r - 1, cy - r - 1, cx + r - 1, cy + r - 1);
        SelectObject(paint.hdc, old_brush);
        SelectObject(paint.hdc, old);
        DeleteObject(pen);
    }
    paint.line(cx + r - 2, cy + r - 2, cx + r + 2, cy + r + 2, ink, paint.s(2).max(1));
}

/// Blit an opaque BGRA raster into `rect`, scaling with halftone filtering.
pub fn draw_raster(paint: &Paint, raster: &Raster, rect: RECT) {
    if raster.pixels.is_empty() || rect.w() <= 0 || rect.h() <= 0 {
        return;
    }
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: raster.width,
        biHeight: -raster.height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..Default::default()
    };
    unsafe {
        SetStretchBltMode(paint.hdc, HALFTONE);
        StretchDIBits(
            paint.hdc,
            rect.left,
            rect.top,
            rect.w(),
            rect.h(),
            0,
            0,
            raster.width,
            raster.height,
            raster.pixels.as_ptr() as *const _,
            &bmi,
            0,
            SRCCOPY,
        );
    }
}

/// Same as [`draw_raster`] but clipped to a rounded rectangle, so a raster
/// whose background matches a rounded tile cannot square off its corners.
pub fn draw_raster_clipped_round(paint: &Paint, raster: &Raster, rect: RECT, radius: i32) {
    unsafe {
        let saved = SaveDC(paint.hdc);
        let region = CreateRoundRectRgn(
            rect.left,
            rect.top,
            rect.right + 1,
            rect.bottom + 1,
            radius,
            radius,
        );
        if region != 0 {
            SelectClipRgn(paint.hdc, region);
        }
        draw_raster(paint, raster, rect);
        RestoreDC(paint.hdc, saved);
        if region != 0 {
            DeleteObject(region);
        }
    }
}

pub fn draw_source_icon(paint: &Paint, fonts: &Fonts, rect: RECT, source: Source, title: &str) {
    let (bg, fg) = paint.palette.badge(source);
    paint.fill_round(rect, paint.s(6), bg);
    let inset = paint.s(6);
    let inner = rect.inset(inset);
    match source {
        Source::App => {
            let letter: String = title
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "?".into());
            paint.text(
                fonts.title_strong,
                &letter,
                rect,
                fg,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        Source::Setting => {
            for (i, y) in [inner.top + 2, (inner.top + inner.bottom) / 2, inner.bottom - 2]
                .into_iter()
                .enumerate()
            {
                paint.line(inner.left, y, inner.right, y, fg, paint.s(1).max(1));
                let knob_x = if i % 2 == 0 {
                    inner.left + (inner.right - inner.left) / 3
                } else {
                    inner.left + 2 * (inner.right - inner.left) / 3
                };
                paint.fill_round(RECT::new(knob_x - 2, y - 2, 5, 5), 2, fg);
            }
        }
        Source::File => {
            let fold = paint.s(4);
            paint.rect_outline(
                RECT::new(inner.left, inner.top, inner.w() - fold, inner.h()),
                fg,
                paint.s(1).max(1),
            );
            paint.line(inner.right - fold, inner.top, inner.right - fold, inner.top + fold, fg, 1);
            paint.line(inner.right - fold, inner.top + fold, inner.right, inner.top + fold, fg, 1);
        }
        Source::Folder => {
            let tab = paint.s(4);
            paint.fill_round(RECT::new(inner.left, inner.top + tab / 2, tab * 2, tab), 2, fg);
            paint.fill_round(
                RECT::new(inner.left, inner.top + tab, inner.w(), inner.h() - tab),
                3,
                fg,
            );
        }
        Source::Search => {
            // A small clock: recent searches are history, not a new search.
            let diameter = inner.w().min(inner.h());
            let clock = RECT::new(
                inner.left + (inner.w() - diameter) / 2,
                inner.top + (inner.h() - diameter) / 2,
                diameter,
                diameter,
            );
            ellipse_outline(paint, clock, fg, paint.s(1).max(1));
            let cx = clock.left + diameter / 2;
            let cy = clock.top + diameter / 2;
            paint.line(cx, cy, cx, clock.top + diameter / 4, fg, paint.s(1).max(1));
            paint.line(cx, cy, clock.right - diameter / 4, cy, fg, paint.s(1).max(1));
        }
    }
}

fn ellipse_outline(paint: &Paint, rect: RECT, color: u32, width: i32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, width, color);
        let brush = GetStockObject(NULL_BRUSH);
        let old_pen = SelectObject(paint.hdc, pen);
        let old_brush = SelectObject(paint.hdc, brush);
        Ellipse(paint.hdc, rect.left, rect.top, rect.right, rect.bottom);
        SelectObject(paint.hdc, old_pen);
        SelectObject(paint.hdc, old_brush);
        DeleteObject(pen);
    }
}

pub fn draw_row(
    paint: &Paint,
    fonts: &Fonts,
    rect: RECT,
    hit: &SearchHit,
    selected: bool,
    focused: bool,
    shell: Option<IconEntry>,
) {
    let s = |v: i32| paint.s(v);
    if selected {
        paint.fill_round(rect, s(8), paint.palette.selection);
        paint.fill_round(
            RECT::new(rect.left, rect.top + s(6), s(3), rect.h() - s(12)),
            s(2),
            paint.palette.selection_bar,
        );
    }
    if selected && focused {
        paint.stroke_round(rect.inset(1), s(8), paint.palette.accent, 1);
    }

    let icon = RECT::new(rect.left + s(14), rect.top + (rect.h() - s(26)) / 2, s(26), s(26));
    match shell.filter(|entry| entry.icon != 0) {
        Some(entry) => {
            let well = if paint.theme == Theme::HighContrast {
                None
            } else {
                icon_tone::well(
                    entry.tone,
                    paint.theme == Theme::Dark,
                    paint.palette.text,
                    paint.palette.bg,
                    paint.palette.surface_alt,
                )
            };
            let target = match well {
                Some(color) => {
                    paint.fill_round(icon, s(7), color);
                    icon.inset(s(3))
                }
                None => icon,
            };
            unsafe {
                DrawIconEx(
                    paint.hdc,
                    target.left,
                    target.top,
                    entry.icon,
                    target.w(),
                    target.h(),
                    0,
                    0,
                    DI_NORMAL,
                );
            }
        }
        None => draw_source_icon(paint, fonts, icon, hit.source(), &hit.item.title),
    }

    let badge_text = hit.source().badge();
    let badge_w = paint.text_width(fonts.badge, badge_text) + s(14);
    let badge_h = s(16);
    let badge = RECT::new(
        rect.right - s(14) - badge_w,
        rect.top + (rect.h() - badge_h) / 2,
        badge_w,
        badge_h,
    );
    let (badge_bg, badge_fg) = paint.palette.badge(hit.source());
    paint.fill_round(badge, s(8), badge_bg);
    paint.text(
        fonts.badge,
        badge_text,
        badge,
        badge_fg,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let text_x = icon.right + s(12);
    let title_y = rect.top + s(7);
    // High contrast uses the system highlight colors, so text drawn on the
    // selection must switch to the highlight-text color to stay readable.
    let on_highlight = selected && paint.theme == Theme::HighContrast;
    let title_color = if on_highlight {
        paint.palette.accent_text
    } else {
        paint.palette.text
    };
    let match_color = if on_highlight {
        paint.palette.accent_text
    } else {
        paint.palette.accent
    };
    paint.title_with_ranges(
        fonts.title,
        &hit.item.title,
        &hit.ranges,
        text_x,
        title_y,
        badge.left - s(10),
        title_color,
        match_color,
    );
    let subtitle_rect = RECT::new(
        text_x,
        rect.top + s(25),
        badge.left - s(10) - text_x,
        rect.bottom - s(6),
    );
    paint.text(
        fonts.subtitle,
        &hit.item.subtitle,
        subtitle_rect,
        if on_highlight {
            paint.palette.accent_text
        } else {
            paint.palette.muted
        },
        DT_LEFT | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
}
#[cfg(test)]
mod smoke_tests {
    use super::*;
    use search_core::model::{Action, SearchHit, SearchItem};

    #[test]
    fn draw_row_does_not_crash() {
        unsafe {
            let screen = GetDC(0);
            assert_ne!(screen, 0);
            let hdc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, 500, 60);
            let old = SelectObject(hdc, bitmap);
            let fonts = Fonts::create(96);
            let hit = SearchHit {
                item: SearchItem::new(
                    "x",
                    "Display settings",
                    r"Setting · Display · C:\Windows",
                    Source::Setting,
                    Action::OpenUri("ms-settings:display".into()),
                ),
                score: 100,
                ranges: vec![0..7],
            };
            for theme in [Theme::Light, Theme::Dark, Theme::HighContrast] {
                let paint = Paint {
                    hdc,
                    dpi: 96,
                    palette: Palette::for_theme(theme),
                    theme,
                };
                draw_row(&paint, &fonts, RECT::new(0, 0, 500, 46), &hit, true, true, None);
                draw_row(&paint, &fonts, RECT::new(0, 0, 500, 46), &hit, false, false, None);
            }
            SelectObject(hdc, old);
            DeleteObject(bitmap);
            DeleteDC(hdc);
            ReleaseDC(0, screen);
        }
    }
}

pub fn draw_empty(paint: &Paint, fonts: &Fonts, area: RECT, everything: bool) {
    let s = |v: i32| paint.s(v);
    let lines = [
        r" /\_/\ ",
        r"( o.o )",
        r" > ^ < ",
    ];
    let line_h = paint.text_height(fonts.mono) + s(2);
    let art_h = line_h * lines.len() as i32;
    let center_y = area.top + (area.h() - art_h) / 2 - s(30);
    for (i, line) in lines.iter().enumerate() {
        let width = paint.text_width(fonts.mono, line);
        paint.text_at(
            fonts.mono,
            line,
            area.left + (area.w() - width) / 2,
            center_y + i as i32 * line_h,
            paint.palette.muted,
        );
    }
    let title = "Search apps, files and settings";
    let title_w = paint.text_width(fonts.title_strong, title);
    paint.text_at(
        fonts.title_strong,
        title,
        area.left + (area.w() - title_w) / 2,
        center_y + art_h + s(14),
        paint.palette.text,
    );
    let hint = if everything {
        "Everything index detected · file search is instant"
    } else {
        "Type to search · Enter to open · Tab for actions"
    };
    let hint_w = paint.text_width(fonts.subtitle, hint);
    paint.text_at(
        fonts.subtitle,
        hint,
        area.left + (area.w() - hint_w) / 2,
        center_y + art_h + s(38),
        paint.palette.muted,
    );
    let samples = "try: display · wifi · report.pdf";
    let samples_w = paint.text_width(fonts.subtitle, samples);
    paint.text_at(
        fonts.subtitle,
        samples,
        area.left + (area.w() - samples_w) / 2,
        center_y + art_h + s(58),
        paint.palette.muted,
    );
}
