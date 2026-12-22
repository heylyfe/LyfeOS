//! The two floating shapes behind Launcher: smooth round corners, a thin edge
//! and a soft shadow. Launcher's own window lies on top, cut a little smaller,
//! because Windows can only cut a window with jagged corners.
#![allow(unsafe_code)]

use design_tokens::ui::win32::wide;
use design_tokens::ui::{Metrics, UiTheme};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

/// Room around the shapes for the shadow, at 96 DPI.
const SHADOW: i32 = 40;
const DROP: i32 = 10;
/// How much smaller Launcher's own window is cut.
const INSET: i32 = 2;

/// A shape in Launcher's window and the radius of its corners, in pixels.
pub type Shape = (RECT, i32);

pub struct Backdrop {
    pub hwnd: HWND,
    drawn: Option<(Vec<[i32; 5]>, &'static str, u32)>,
}

impl Backdrop {
    pub fn new() -> Self {
        let (class, title) = (wide("Static"), wide(""));
        let style = ui::WS_EX_LAYERED
            | ui::WS_EX_TRANSPARENT
            | ui::WS_EX_NOACTIVATE
            | ui::WS_EX_TOOLWINDOW
            | ui::WS_EX_TOPMOST;
        let hwnd = unsafe {
            ui::CreateWindowExW(
                style,
                class.as_ptr(),
                title.as_ptr(),
                ui::WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        Self { hwnd, drawn: None }
    }

    /// Cuts `window` to the shapes and draws them around it.
    pub fn fit(&mut self, window: HWND, shapes: &[Shape], theme: &UiTheme, dpi: u32) {
        let key = shapes
            .iter()
            .map(|(rect, radius)| [rect.left, rect.top, rect.right, rect.bottom, *radius])
            .collect();
        let key = Some((key, theme.name, dpi));
        unsafe {
            if self.drawn != key {
                cut(window, shapes, dpi);
                self.draw(shapes, theme, dpi);
                self.drawn = key;
            }
            let mut place = RECT::default();
            ui::GetWindowRect(window, &mut place);
            let edge = Metrics::scale(SHADOW, dpi);
            let how = ui::SWP_NOSIZE | ui::SWP_NOACTIVATE | ui::SWP_NOZORDER;
            let (left, top) = (place.left - edge, place.top - edge);
            ui::SetWindowPos(self.hwnd, null_mut(), left, top, 0, 0, how);
        }
    }

    unsafe fn draw(&self, shapes: &[Shape], theme: &UiTheme, dpi: u32) {
        let edge = Metrics::scale(SHADOW, dpi);
        let right = shapes.iter().map(|it| it.0.right).max().unwrap_or(0);
        let bottom = shapes.iter().map(|it| it.0.bottom).max().unwrap_or(0);
        let size = SIZE {
            cx: right + 2 * edge,
            cy: bottom + 2 * edge,
        };
        let mut info: gdi::BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<gdi::BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = size.cx;
        info.bmiHeader.biHeight = -size.cy;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let hdc = gdi::CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bitmap =
            gdi::CreateDIBSection(hdc, &info, gdi::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            gdi::DeleteDC(hdc);
            return;
        }
        let count = (size.cx * size.cy) as usize;
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), count);
        let (fill, line) = (theme.background, theme.border);
        let thick = Metrics::scale(1, dpi) as f32;
        let (edge_f, drop) = (edge as f32, Metrics::scale(DROP, dpi) as f32);
        let strength = match theme.name {
            "high-contrast" => 0.0,
            "light" => 0.22,
            _ => 0.45,
        };
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let x = (index as i32 % size.cx - edge) as f32 + 0.5;
            let y = (index as i32 / size.cx - edge) as f32 + 0.5;
            let near = |down: f32| {
                let away = |shape: &Shape| distance(shape, x, y - down);
                shapes.iter().map(away).fold(f32::MAX, f32::min)
            };
            let at = near(0.0);
            let inside = (0.5 - at).clamp(0.0, 1.0);
            let mut shadow = 0.0;
            if inside < 1.0 {
                let far = (near(drop).max(0.0) / (edge_f - drop)).min(1.0);
                shadow = strength * (1.0 - far) * (1.0 - far) * (1.0 - inside);
            }
            let rim = (at + thick + 0.5).clamp(0.0, 1.0);
            let part = |fill: u8, line: u8| {
                let color = f32::from(fill) * (1.0 - rim) + f32::from(line) * rim;
                (color * inside).round() as u32
            };
            // UpdateLayeredWindow wants the colour already multiplied by alpha.
            let alpha = ((inside + shadow) * 255.0).round() as u32;
            *pixel = alpha << 24
                | part(fill.r, line.r) << 16
                | part(fill.g, line.g) << 8
                | part(fill.b, line.b);
        }
        let old = gdi::SelectObject(hdc, bitmap);
        let blend = gdi::BLENDFUNCTION {
            BlendOp: gdi::AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: gdi::AC_SRC_ALPHA as u8,
        };
        let from = POINT::default();
        ui::UpdateLayeredWindow(
            self.hwnd,
            null_mut(),
            null(),
            &size,
            hdc,
            &from,
            0,
            &blend,
            ui::ULW_ALPHA,
        );
        gdi::SelectObject(hdc, old);
        gdi::DeleteObject(bitmap);
        gdi::DeleteDC(hdc);
    }
}

impl Drop for Backdrop {
    fn drop(&mut self) {
        unsafe {
            ui::DestroyWindow(self.hwnd);
        }
    }
}

unsafe fn cut(window: HWND, shapes: &[Shape], dpi: u32) {
    let inset = Metrics::scale(INSET, dpi);
    let whole = gdi::CreateRectRgn(0, 0, 0, 0);
    for (rect, radius) in shapes {
        let round = 2 * (radius - inset);
        // The right and bottom of a region are not part of it.
        let part = gdi::CreateRoundRectRgn(
            rect.left + inset,
            rect.top + inset,
            rect.right - inset + 1,
            rect.bottom - inset + 1,
            round,
            round,
        );
        gdi::CombineRgn(whole, whole, part, gdi::RGN_OR);
        gdi::DeleteObject(part);
    }
    // Windows owns the region from here.
    gdi::SetWindowRgn(window, whole, 1);
}

/// How far a point is outside a shape; below zero is inside.
fn distance((rect, radius): &Shape, x: f32, y: f32) -> f32 {
    let radius = *radius as f32;
    let half = |from: i32, to: i32| (to - from) as f32 / 2.0;
    let (wide, tall) = (half(rect.left, rect.right), half(rect.top, rect.bottom));
    let across = (x - rect.left as f32 - wide).abs() - wide + radius;
    let down = (y - rect.top as f32 - tall).abs() - tall + radius;
    across.max(0.0).hypot(down.max(0.0)) + across.max(down).min(0.0) - radius
}
