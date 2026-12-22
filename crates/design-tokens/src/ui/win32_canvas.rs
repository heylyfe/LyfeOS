//! A picture in memory to draw a window on: smooth shapes at any angle, big
//! figures that do not jump about, and no flicker, because the finished
//! picture is copied to the screen in one go.

use super::smooth::mix;
use super::wide;
use crate::ui::{colorref, Metrics, UiTheme};
use crate::Rgb;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::{Dwm as dwm, Gdi as gdi};
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::Shell as shell;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

pub const CENTER: u32 = gdi::DT_CENTER;
pub const LEFT: u32 = gdi::DT_LEFT;
pub const RIGHT: u32 = gdi::DT_RIGHT;

pub struct Canvas {
    pub theme: UiTheme,
    pub dpi: u32,
    /// The whole picture.
    pub all: RECT,
    hdc: gdi::HDC,
    bitmap: gdi::HBITMAP,
    old: gdi::HGDIOBJ,
    pixels: *mut u32,
}

impl Canvas {
    /// `None` when Windows is out of memory for pictures.
    pub fn new(width: i32, height: i32, theme: UiTheme, dpi: u32) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        unsafe {
            let hdc = gdi::CreateCompatibleDC(null_mut());
            let mut info: gdi::BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<gdi::BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            // Negative: the first row is the top one.
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut pixels = null_mut();
            let bitmap =
                gdi::CreateDIBSection(hdc, &info, gdi::DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if bitmap.is_null() || pixels.is_null() {
                gdi::DeleteDC(hdc);
                return None;
            }
            let old = gdi::SelectObject(hdc, bitmap);
            gdi::SetBkMode(hdc, gdi::TRANSPARENT as i32);
            Some(Self {
                theme,
                dpi,
                all: RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                hdc,
                bitmap,
                old,
                pixels: pixels.cast(),
            })
        }
    }

    /// A 96-DPI size in this picture's pixels.
    pub fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    /// Blends `color` where `distance` (in pixels, negative inside) says so.
    pub fn shape(&mut self, bounds: RECT, color: Rgb, distance: impl Fn(f32, f32) -> f32) {
        unsafe { gdi::GdiFlush() };
        let width = self.all.right;
        for y in bounds.top.max(0)..bounds.bottom.min(self.all.bottom) {
            for x in bounds.left.max(0)..bounds.right.min(width) {
                let cover = 0.5 - distance(x as f32 + 0.5, y as f32 + 0.5);
                if cover <= 0.0 {
                    continue;
                }
                // Inside the picture: x and y were clipped to it above.
                unsafe {
                    let pixel = self.pixels.add((y * width + x) as usize);
                    let [b, g, r, _] = (*pixel).to_le_bytes();
                    let c = mix(Rgb { r, g, b }, color, cover.min(1.0));
                    *pixel = u32::from_le_bytes([c.b, c.g, c.r, 0]);
                }
            }
        }
    }

    pub fn fill(&mut self, rect: RECT, color: Rgb) {
        super::fill_rect(self.hdc, &rect, color);
    }

    pub fn round(&mut self, rect: RECT, radius: i32, color: Rgb) {
        let (half_w, half_h) = (
            (rect.right - rect.left) as f32 / 2.0,
            (rect.bottom - rect.top) as f32 / 2.0,
        );
        let radius = (radius as f32).min(half_w).min(half_h);
        let center = (rect.left as f32 + half_w, rect.top as f32 + half_h);
        self.shape(rect, color, |x, y| {
            let dx = (x - center.0).abs() - half_w + radius;
            let dy = (y - center.1).abs() - half_h + radius;
            dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
        });
    }

    /// A round box with a line around it.
    pub fn boxed(&mut self, rect: RECT, radius: i32, line: i32, fill: Rgb, edge: Rgb) {
        self.round(rect, radius, edge);
        self.round(super::smooth::inset(rect, line), radius - line, fill);
    }

    /// A thick line with round ends, between points in pixels.
    pub fn stroke(&mut self, from: (f32, f32), to: (f32, f32), thick: f32, color: Rgb) {
        let half = thick / 2.0;
        let bounds = RECT {
            left: (from.0.min(to.0) - half - 1.0) as i32,
            top: (from.1.min(to.1) - half - 1.0) as i32,
            right: (from.0.max(to.0) + half + 2.0) as i32,
            bottom: (from.1.max(to.1) + half + 2.0) as i32,
        };
        // `line` cannot measure a line without length.
        let to = if from == to { (to.0 + 0.01, to.1) } else { to };
        self.shape(bounds, color, |x, y| {
            super::smooth::line((x, y), from, to, half)
        });
    }

    pub fn dot(&mut self, center: (f32, f32), radius: f32, color: Rgb) {
        self.stroke(center, center, radius * 2.0, color);
    }

    /// One line of text, cut with dots when it does not fit.
    pub fn text(&mut self, text: &str, mut rect: RECT, font: gdi::HFONT, color: Rgb, align: u32) {
        let text = wide(text);
        let how = gdi::DT_VCENTER | gdi::DT_SINGLELINE | gdi::DT_NOPREFIX | gdi::DT_END_ELLIPSIS;
        unsafe {
            gdi::SelectObject(self.hdc, font);
            gdi::SetTextColor(self.hdc, colorref(color));
            gdi::DrawTextW(self.hdc, text.as_ptr(), -1, &mut rect, align | how);
        }
    }

    pub fn text_width(&self, text: &str, font: gdi::HFONT) -> i32 {
        let text = wide(text);
        unsafe {
            gdi::SelectObject(self.hdc, font);
            let mut size = zeroed();
            gdi::GetTextExtentPoint32W(self.hdc, text.as_ptr(), text.len() as i32 - 1, &mut size);
            size.cx
        }
    }

    /// Figures in the middle of `rect`, each as wide as the widest, so that a
    /// running clock does not shake.
    pub fn figures(&mut self, text: &str, rect: RECT, font: gdi::HFONT, color: Rgb) {
        let digit = ('0'..='9')
            .map(|digit| self.text_width(digit.encode_utf8(&mut [0; 4]), font))
            .max()
            .unwrap_or(0);
        let widths: Vec<(String, i32)> = text
            .chars()
            .map(|letter| {
                let letter = letter.to_string();
                let own = self.text_width(&letter, font);
                let is_digit = letter.as_bytes()[0].is_ascii_digit();
                (letter, if is_digit { digit } else { own })
            })
            .collect();
        let whole: i32 = widths.iter().map(|(_, width)| width).sum();
        let mut left = (rect.left + rect.right - whole) / 2;
        for (letter, width) in widths {
            // Wider than the figure, so nothing is ever cut.
            let place = RECT {
                left: left - width,
                right: left + 2 * width,
                ..rect
            };
            self.text(&letter, place, font, color, CENTER);
            left += width;
        }
    }

    pub fn present(&self, hdc: gdi::HDC, left: i32, top: i32) {
        let (width, height) = (self.all.right, self.all.bottom);
        unsafe {
            gdi::BitBlt(hdc, left, top, width, height, self.hdc, 0, 0, gdi::SRCCOPY);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            gdi::SelectObject(self.hdc, self.old);
            gdi::DeleteObject(self.bitmap);
            gdi::DeleteDC(self.hdc);
        }
    }
}

/// How a button stands out from what is around it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// The one thing to do here.
    Primary,
    /// A raised key.
    Soft,
    /// Words only, until the mouse is over it.
    Quiet,
    /// A pastel from the palette, with ink on it.
    Pastel(&'static str),
}

/// Paints a button's face and returns the picture and the colour for its
/// words, or `None` when there is nothing to paint.
pub fn button_face(
    item: &controls::DRAWITEMSTRUCT,
    look: Look,
    radius: i32,
    behind: Rgb,
    theme: UiTheme,
    dpi: u32,
) -> Option<(Canvas, Rgb)> {
    let rect = item.rcItem;
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    let mut canvas = Canvas::new(width, height, theme, dpi)?;
    canvas.fill(canvas.all, behind);
    let is = |state: u32| item.itemState & state != 0;
    let (off, focused) = (
        is(controls::ODS_DISABLED),
        // Windows hides the ring until someone uses the keyboard.
        is(controls::ODS_FOCUS) && !is(controls::ODS_NOFOCUSRECT),
    );
    let pastel = |name: &str| crate::TokenSet::embedded().palette_color(name).ok();
    // High contrast has no pastels: a black key with a white line.
    let look = match look {
        Look::Primary | Look::Pastel(_) if off => Look::Soft,
        Look::Pastel(_) if theme.name == "high-contrast" => Look::Soft,
        look => look,
    };
    let (mut fill, mut edge, mut words) = match look {
        Look::Primary => (theme.accent_fill, theme.accent_fill, theme.accent_text),
        Look::Soft => (theme.surface_raised, theme.border, theme.text),
        Look::Quiet => (behind, behind, theme.text),
        Look::Pastel(name) => {
            let fill = pastel(name).unwrap_or(theme.surface_raised);
            (fill, fill, pastel("ink").unwrap_or(theme.text))
        }
    };
    let toward = if is(controls::ODS_SELECTED) {
        0.16
    } else if is_hot(item.hwndItem) {
        0.07
    } else {
        0.0
    };
    if off {
        words = theme.text_muted;
    } else {
        fill = mix(fill, words, toward);
        edge = mix(edge, words, toward);
    }
    let mut face = canvas.all;
    let mut radius = canvas.px(radius);
    if focused {
        // A ring with a gap, so it shows on a fill of its own colour.
        let (ring, gap) = (
            canvas.px(Metrics::standard().focus_width),
            canvas.px(1).max(1),
        );
        canvas.boxed(face, radius, ring, behind, theme.focus_ring);
        face = super::smooth::inset(face, ring + gap);
        radius -= ring + gap;
    }
    let line = canvas.px(1);
    canvas.boxed(face, radius, line, fill, edge);
    Some((canvas, words))
}

/// The button under the mouse.
static HOT: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(null_mut());

fn is_hot(hwnd: HWND) -> bool {
    HOT.load(Ordering::Relaxed) == hwnd
}

/// Lets a button answer to the mouse being over it.
pub fn watch_mouse(hwnd: HWND) {
    unsafe {
        shell::SetWindowSubclass(hwnd, Some(hot_proc), 1, 0);
    }
}

unsafe extern "system" fn hot_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    match message {
        ui::WM_MOUSEMOVE if !is_hot(hwnd) => {
            HOT.store(hwnd, Ordering::Relaxed);
            let mut track = input::TRACKMOUSEEVENT {
                cbSize: size_of::<input::TRACKMOUSEEVENT>() as u32,
                dwFlags: input::TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            input::TrackMouseEvent(&mut track);
            gdi::InvalidateRect(hwnd, null(), 0);
        }
        controls::WM_MOUSELEAVE => {
            if is_hot(hwnd) {
                HOT.store(null_mut(), Ordering::Relaxed);
            }
            gdi::InvalidateRect(hwnd, null(), 0);
        }
        // The face covers everything; erasing first would only flicker.
        ui::WM_ERASEBKGND => return 1,
        _ => {}
    }
    shell::DefSubclassProc(hwnd, message, wparam, lparam)
}

/// Gives the title bar the window's own colour. Windows 10 only turns it dark.
pub fn blend_title_bar(hwnd: HWND, theme: &UiTheme) {
    let dark = i32::from(theme.name != "light");
    let caption = colorref(theme.background);
    let set = |what: i32, value: *const u32| unsafe {
        dwm::DwmSetWindowAttribute(hwnd, what as u32, value.cast(), 4);
    };
    set(
        dwm::DWMWA_USE_IMMERSIVE_DARK_MODE,
        (&dark as *const i32).cast(),
    );
    set(dwm::DWMWA_CAPTION_COLOR, &caption);
}
