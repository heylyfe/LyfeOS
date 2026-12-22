#![allow(unsafe_code)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

#[path = "win32_panel.rs"]
pub mod panel;
#[path = "win32_smooth.rs"]
pub mod smooth;

use super::art::{art_colors, Art, STEP_MS};
pub use super::IconKind;
use super::{
    card_layout, chip_colors, colorref, control_lines, empty_state_layout, fonts, kbd_colors,
    meter_fill_color, meter_label, meter_layout_dpi, palette_row_layout_dpi,
    placeholder_layout_dpi, shiori_layout, tab_layout_dpi, table_row_layout_dpi, ChipTone,
    EmptyStateLayout, Metrics, Rect as UiRect, UiTheme,
};
use crate::{Rgb, TokenSet};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::LibraryLoader as loader;
use windows_sys::Win32::System::Registry as registry;
use windows_sys::Win32::UI::Accessibility as accessibility;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

pub fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

/// Windows high contrast first, then the theme chosen in LyfeOS settings, then
/// Windows light or dark.
pub fn system_theme() -> UiTheme {
    unsafe {
        let mut contrast: accessibility::HIGHCONTRASTW = zeroed();
        contrast.cbSize = size_of::<accessibility::HIGHCONTRASTW>() as u32;
        if ui::SystemParametersInfoW(
            ui::SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            &mut contrast as *mut _ as *mut c_void,
            0,
        ) != 0
            && contrast.dwFlags & accessibility::HCF_HIGHCONTRASTON != 0
        {
            return UiTheme::high_contrast();
        }
    }
    let saved = std::env::var_os("LOCALAPPDATA")
        .map(|folder| std::path::Path::new(&folder).join("LyfeOS\\Settings\\config.json"))
        .and_then(|path| std::fs::read_to_string(path).ok());
    if let Some(name) = saved.as_deref().and_then(super::saved_theme) {
        return UiTheme::named(name);
    }
    if apps_use_light_theme() {
        UiTheme::light()
    } else {
        UiTheme::dark()
    }
}

fn apps_use_light_theme() -> bool {
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let name = wide("AppsUseLightTheme");
    let mut value = 0_u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        registry::RegGetValueW(
            registry::HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            registry::RRF_RT_REG_DWORD,
            null_mut(),
            &mut value as *mut u32 as *mut c_void,
            &mut size,
        )
    };
    status == foundation::ERROR_SUCCESS && size == size_of::<u32>() as u32 && value != 0
}

pub struct Brushes {
    theme: UiTheme,
    background: gdi::HBRUSH,
    surface: gdi::HBRUSH,
}

impl Brushes {
    pub fn new() -> Self {
        Self::for_theme(system_theme())
    }

    pub fn for_theme(theme: UiTheme) -> Self {
        unsafe {
            Self {
                theme,
                background: gdi::CreateSolidBrush(colorref(theme.background)),
                surface: gdi::CreateSolidBrush(colorref(theme.surface_raised)),
            }
        }
    }

    pub fn refresh(&mut self) {
        *self = Self::new();
    }

    pub fn theme(&self) -> UiTheme {
        self.theme
    }

    pub fn background(&self) -> gdi::HBRUSH {
        self.background
    }

    pub fn surface(&self) -> gdi::HBRUSH {
        self.surface
    }
}

impl Default for Brushes {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Brushes {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.background);
            gdi::DeleteObject(self.surface);
        }
    }
}

fn create_font_face(dpi: u32, size: i32, bold: bool, family: &str) -> gdi::HFONT {
    let face = wide(family);
    unsafe {
        gdi::CreateFontW(
            -Metrics::scale(size, dpi.max(96)),
            0,
            0,
            0,
            if bold {
                gdi::FW_SEMIBOLD as i32
            } else {
                gdi::FW_NORMAL as i32
            },
            0,
            0,
            0,
            gdi::DEFAULT_CHARSET as u32,
            gdi::OUT_DEFAULT_PRECIS as u32,
            gdi::CLIP_DEFAULT_PRECIS as u32,
            gdi::CLEARTYPE_QUALITY as u32,
            (gdi::DEFAULT_PITCH | gdi::FF_DONTCARE) as u32,
            face.as_ptr(),
        )
    }
}

pub fn create_font(dpi: u32, size: i32, bold: bool) -> gdi::HFONT {
    create_font_face(dpi, size, bold, fonts::UI)
}

pub fn set_font(hwnd: foundation::HWND, font: gdi::HFONT) {
    unsafe {
        ui::SendMessageW(hwnd, ui::WM_SETFONT, font as usize, 1);
    }
}

pub fn window_text(hwnd: foundation::HWND) -> String {
    unsafe {
        let length = ui::GetWindowTextLengthW(hwnd);
        let mut buffer = vec![0u16; length as usize + 1];
        let copied = ui::GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        buffer.truncate(copied.max(0) as usize);
        String::from_utf16_lossy(&buffer).replace("\r\n", "\n")
    }
}

pub fn set_text(hwnd: foundation::HWND, value: &str) {
    let value = wide(&control_lines(value));
    unsafe {
        ui::SetWindowTextW(hwnd, value.as_ptr());
    }
}

pub fn fill_rect(hdc: gdi::HDC, rectangle: &foundation::RECT, color: Rgb) {
    unsafe {
        let brush = gdi::CreateSolidBrush(colorref(color));
        gdi::FillRect(hdc, rectangle, brush);
        gdi::DeleteObject(brush);
    }
}

#[derive(Clone, Copy)]
enum TextAlign {
    Left,
    Center,
    Right,
}

fn raw_rect(rect: UiRect) -> foundation::RECT {
    foundation::RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn fill_ui_rect(hdc: gdi::HDC, rect: UiRect, color: Rgb) {
    fill_rect(hdc, &raw_rect(rect), color);
}

fn rounded_rect(
    hdc: gdi::HDC,
    rect: UiRect,
    fill: Option<Rgb>,
    border: Rgb,
    border_width: i32,
    radius: i32,
) {
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    let owned_brush = fill.is_some();
    unsafe {
        let brush = match fill {
            Some(color) => gdi::CreateSolidBrush(colorref(color)),
            None => gdi::GetStockObject(gdi::NULL_BRUSH) as gdi::HBRUSH,
        };
        let pen = gdi::CreatePen(gdi::PS_SOLID, border_width.max(1), colorref(border));
        let old_brush = gdi::SelectObject(hdc, brush);
        let old_pen = gdi::SelectObject(hdc, pen);
        gdi::RoundRect(
            hdc,
            rect.left,
            rect.top,
            rect.right - 1,
            rect.bottom - 1,
            radius.saturating_mul(2),
            radius.saturating_mul(2),
        );
        gdi::SelectObject(hdc, old_pen);
        gdi::SelectObject(hdc, old_brush);
        if owned_brush {
            gdi::DeleteObject(brush);
        }
        gdi::DeleteObject(pen);
    }
}

fn draw_focus_ring(hdc: gdi::HDC, rect: UiRect, theme: UiTheme, dpi: u32, radius: i32) {
    let width = Metrics::scale(Metrics::standard().focus_width.max(2), dpi).max(2);
    let outer = UiRect {
        left: rect.left - width,
        top: rect.top - width,
        right: rect.right + width,
        bottom: rect.bottom + width,
    };
    rounded_rect(
        hdc,
        outer,
        None,
        theme.focus_ring,
        width,
        radius.saturating_add(width),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    hdc: gdi::HDC,
    rect: UiRect,
    value: &str,
    size: i32,
    color: Rgb,
    bold: bool,
    mono: bool,
    align: TextAlign,
    dpi: u32,
) {
    let family = if mono { fonts::MONO } else { fonts::UI };
    let font = create_font_face(dpi, size, bold, family);
    if font.is_null() {
        return;
    }
    let value = wide(value);
    let mut bounds = raw_rect(rect);
    let alignment = match align {
        TextAlign::Left => gdi::DT_LEFT,
        TextAlign::Center => gdi::DT_CENTER,
        TextAlign::Right => gdi::DT_RIGHT,
    };
    unsafe {
        let old_font = gdi::SelectObject(hdc, font);
        gdi::SetBkMode(hdc, gdi::TRANSPARENT as i32);
        gdi::SetTextColor(hdc, colorref(color));
        gdi::DrawTextW(
            hdc,
            value.as_ptr(),
            value.len() as i32 - 1,
            &mut bounds,
            alignment
                | gdi::DT_SINGLELINE
                | gdi::DT_VCENTER
                | gdi::DT_END_ELLIPSIS
                | gdi::DT_NOPREFIX,
        );
        gdi::SelectObject(hdc, old_font);
        gdi::DeleteObject(font);
    }
}

fn measure_text(hdc: gdi::HDC, value: &str, size: i32, bold: bool, dpi: u32) -> (i32, i32) {
    let font = create_font_face(dpi, size, bold, fonts::UI);
    if font.is_null() {
        return (0, Metrics::scale(size, dpi));
    }
    let value = wide(value);
    let mut bounds = foundation::RECT::default();
    unsafe {
        let old_font = gdi::SelectObject(hdc, font);
        gdi::DrawTextW(
            hdc,
            value.as_ptr(),
            value.len() as i32 - 1,
            &mut bounds,
            gdi::DT_CALCRECT | gdi::DT_SINGLELINE | gdi::DT_NOPREFIX,
        );
        gdi::SelectObject(hdc, old_font);
        gdi::DeleteObject(font);
    }
    (bounds.right - bounds.left, bounds.bottom - bounds.top)
}

fn draw_shiori(hdc: gdi::HDC, ribbon: UiRect, theme: UiTheme) {
    let rose = TokenSet::embedded()
        .palette_color("rose")
        .unwrap_or(theme.accent);
    fill_ui_rect(hdc, ribbon, rose);
}

fn drawing_context(hdc: gdi::HDC) -> (UiTheme, u32) {
    let hwnd = unsafe { gdi::WindowFromDC(hdc) };
    let dpi = unsafe {
        if hwnd.is_null() {
            hidpi::GetDpiForSystem()
        } else {
            hidpi::GetDpiForWindow(hwnd)
        }
    }
    .max(96);
    (system_theme(), dpi)
}

pub fn draw_card(hdc: gdi::HDC, rect: UiRect, title: &str, value: &str, caption: &str) {
    let (theme, dpi) = drawing_context(hdc);
    draw_card_with_theme(hdc, rect, title, value, caption, theme, dpi);
}

pub fn draw_card_with_theme(
    hdc: gdi::HDC,
    rect: UiRect,
    title: &str,
    value: &str,
    caption: &str,
    theme: UiTheme,
    dpi: u32,
) {
    let metrics = Metrics::standard();
    rounded_rect(
        hdc,
        rect,
        Some(theme.surface),
        theme.border,
        Metrics::scale(1, dpi).max(1),
        Metrics::scale(metrics.radius, dpi),
    );
    let layout = card_layout(rect, dpi);
    draw_text(
        hdc,
        layout.title,
        title,
        metrics.font_small,
        theme.text_muted,
        false,
        false,
        TextAlign::Left,
        dpi,
    );
    draw_text(
        hdc,
        layout.value,
        value,
        metrics.font_title,
        theme.text,
        true,
        false,
        TextAlign::Left,
        dpi,
    );
    draw_text(
        hdc,
        layout.caption,
        caption,
        metrics.font_small,
        theme.text_muted,
        false,
        false,
        TextAlign::Left,
        dpi,
    );
}

pub fn draw_meter(hdc: gdi::HDC, rect: UiRect, value: f64, max: f64, segments: usize) {
    let (theme, dpi) = drawing_context(hdc);
    draw_meter_with_theme(hdc, rect, value, max, segments, theme, dpi);
}

pub fn draw_meter_with_theme(
    hdc: gdi::HDC,
    rect: UiRect,
    value: f64,
    max: f64,
    segments: usize,
    theme: UiTheme,
    dpi: u32,
) {
    let metrics = Metrics::standard();
    let layout = meter_layout_dpi(rect, value, max, segments, dpi);
    for (index, segment) in layout.segments.iter().enumerate() {
        let fill = if index < layout.filled {
            meter_fill_color(theme, layout.warning)
        } else {
            theme.surface_raised
        };
        rounded_rect(
            hdc,
            *segment,
            Some(fill),
            theme.border,
            Metrics::scale(1, dpi).max(1),
            Metrics::scale(4, dpi),
        );
    }
    draw_text(
        hdc,
        layout.label,
        &meter_label(value, max),
        metrics.font_small,
        theme.text,
        false,
        false,
        TextAlign::Right,
        dpi,
    );
}

pub fn draw_empty_state(
    hdc: gdi::HDC,
    rect: UiRect,
    icon: IconKind,
    title: &str,
    hint: &str,
) -> EmptyStateLayout {
    let (theme, dpi) = drawing_context(hdc);
    draw_empty_state_with_theme(hdc, rect, icon, title, hint, theme, dpi)
}

pub fn draw_empty_state_with_theme(
    hdc: gdi::HDC,
    rect: UiRect,
    icon: IconKind,
    title: &str,
    hint: &str,
    theme: UiTheme,
    dpi: u32,
) -> EmptyStateLayout {
    let metrics = Metrics::standard();
    let layout = empty_state_layout(rect, dpi);
    let icon_handle = create_icon_for_theme(icon, theme);
    if !icon_handle.is_null() {
        unsafe {
            ui::DrawIconEx(
                hdc,
                layout.icon.left,
                layout.icon.top,
                icon_handle,
                layout.icon.right - layout.icon.left,
                layout.icon.bottom - layout.icon.top,
                0,
                null_mut(),
                ui::DI_NORMAL,
            );
            ui::DestroyIcon(icon_handle);
        }
    }
    draw_text(
        hdc,
        layout.title,
        title,
        metrics.font_body,
        theme.text,
        true,
        false,
        TextAlign::Center,
        dpi,
    );
    draw_text(
        hdc,
        layout.hint,
        hint,
        metrics.font_small,
        theme.text_muted,
        false,
        false,
        TextAlign::Center,
        dpi,
    );
    layout
}

/// Draws the picture centred in `area` and says where, or `None` without room.
/// Built off screen, so a moving picture does not flicker.
pub fn draw_art(
    hdc: gdi::HDC,
    area: UiRect,
    art: &Art,
    step: Option<usize>,
    theme: UiTheme,
    behind: Rgb,
    dpi: u32,
) -> Option<UiRect> {
    let at = art.layout(area, dpi)?;
    let (wide_px, high_px) = (at.rect.right - at.rect.left, at.rect.bottom - at.rect.top);
    let (ink, rose) = art_colors(theme);
    let (ink_layer, rose_layer) = art.layers(step);
    let face = wide(fonts::MONO);
    // Every letter is placed by `cells`, so the grid holds in any font.
    let cells = vec![at.cell; art.size().0 as usize];
    unsafe {
        let font = gdi::CreateFontW(
            -at.line,
            0,
            0,
            0,
            gdi::FW_NORMAL as i32,
            0,
            0,
            0,
            gdi::DEFAULT_CHARSET as u32,
            gdi::OUT_DEFAULT_PRECIS as u32,
            gdi::CLIP_DEFAULT_PRECIS as u32,
            gdi::CLEARTYPE_QUALITY as u32,
            0,
            face.as_ptr(),
        );
        let canvas = gdi::CreateCompatibleDC(hdc);
        let bitmap = gdi::CreateCompatibleBitmap(hdc, wide_px, high_px);
        let old_bitmap = gdi::SelectObject(canvas, bitmap as _);
        let old_font = gdi::SelectObject(canvas, font as _);
        let all = foundation::RECT {
            left: 0,
            top: 0,
            right: wide_px,
            bottom: high_px,
        };
        fill_rect(canvas, &all, behind);
        gdi::SetBkMode(canvas, gdi::TRANSPARENT as i32);
        for (layer, color) in [(ink_layer, ink), (rose_layer, rose)] {
            gdi::SetTextColor(canvas, colorref(color));
            for (row, text) in layer.lines().enumerate() {
                let text: Vec<u16> = text.encode_utf16().collect();
                gdi::ExtTextOutW(
                    canvas,
                    0,
                    row as i32 * at.line,
                    0,
                    null(),
                    text.as_ptr(),
                    text.len() as u32,
                    cells.as_ptr(),
                );
            }
        }
        let (left, top) = (at.rect.left, at.rect.top);
        gdi::BitBlt(hdc, left, top, wide_px, high_px, canvas, 0, 0, gdi::SRCCOPY);
        gdi::SelectObject(canvas, old_font);
        gdi::SelectObject(canvas, old_bitmap);
        gdi::DeleteDC(canvas);
        gdi::DeleteObject(bitmap as _);
        gdi::DeleteObject(font as _);
    }
    Some(at.rect)
}

/// Plays a picture once and then leaves it still. Windows' "Animation
/// effects" setting turns the movement off.
#[derive(Default)]
pub struct ArtPlayer {
    step: Option<usize>,
}

impl ArtPlayer {
    /// The `wparam` of this player's `WM_TIMER`.
    pub const TIMER: usize = 0x417274;

    /// For `draw_art`; `None` at rest.
    pub fn step(&self) -> Option<usize> {
        self.step
    }

    /// Starts the loop, unless it is already playing.
    pub fn play(&mut self, hwnd: foundation::HWND) {
        if self.step.is_none() && !super::motion::reduced_motion() {
            let timer = unsafe { ui::SetTimer(hwnd, Self::TIMER, STEP_MS, None) };
            self.step = (timer != 0).then_some(0);
        }
    }

    /// One `WM_TIMER`. The loop goes on while `hwnd` is the window in front;
    /// after that it ends its turn and rests. Without an `area` the picture is
    /// gone, so it stops at once.
    pub fn tick(
        &mut self,
        hwnd: foundation::HWND,
        area: Option<UiRect>,
        art: &Art,
        theme: UiTheme,
        behind: Rgb,
        dpi: u32,
    ) {
        let before = art.layers(self.step);
        let next = self.step.map_or(0, |step| (step + 1) % art.steps());
        let again = next > 0
            || unsafe { ui::GetForegroundWindow() } == hwnd && !super::motion::reduced_motion();
        self.step = (area.is_some() && again).then_some(next);
        unsafe {
            if self.step.is_none() {
                ui::KillTimer(hwnd, Self::TIMER);
            }
            let changed = art.layers(self.step) != before;
            if let Some(area) = area.filter(|_| changed) {
                let hdc = gdi::GetDC(hwnd);
                draw_art(hdc, area, art, self.step, theme, behind, dpi);
                gdi::ReleaseDC(hwnd, hdc);
            }
        }
    }
}

pub fn draw_kbd(hdc: gdi::HDC, rect: UiRect, label: &str) {
    let (theme, dpi) = drawing_context(hdc);
    draw_kbd_with_theme(hdc, rect, label, theme, dpi);
}

pub fn draw_kbd_with_theme(hdc: gdi::HDC, rect: UiRect, label: &str, theme: UiTheme, dpi: u32) {
    let metrics = Metrics::standard();
    let colors = kbd_colors(theme);
    rounded_rect(
        hdc,
        rect,
        Some(colors.background),
        theme.border,
        Metrics::scale(1, dpi).max(1),
        Metrics::scale(4, dpi),
    );
    draw_text(
        hdc,
        rect,
        label,
        metrics.font_small,
        colors.foreground,
        false,
        true,
        TextAlign::Center,
        dpi,
    );
}

pub fn draw_group_header(hdc: gdi::HDC, rect: UiRect, label: &str, theme: UiTheme, dpi: u32) {
    draw_text(
        hdc,
        rect,
        &label.to_uppercase(),
        Metrics::standard().font_small,
        theme.text_muted,
        false,
        false,
        TextAlign::Left,
        dpi,
    );
}

pub fn draw_palette_row(
    hdc: gdi::HDC,
    row: UiRect,
    label: &str,
    keys: &[&str],
    selected: bool,
    theme: UiTheme,
    dpi: u32,
) {
    let metrics = Metrics::standard();
    let (text_width, _) = measure_text(hdc, label, metrics.font_body, selected, dpi);
    let layout = palette_row_layout_dpi(row, text_width, keys, dpi);
    if selected {
        fill_ui_rect(hdc, row, theme.surface_raised);
        if let Some(ribbon) = layout.shiori {
            draw_shiori(hdc, ribbon, theme);
        }
    }
    draw_text(
        hdc,
        layout.text,
        label,
        metrics.font_body,
        if selected { theme.accent } else { theme.text },
        selected,
        false,
        TextAlign::Left,
        dpi,
    );
    for (label, key) in keys.iter().zip(layout.keycaps.iter()) {
        draw_kbd_with_theme(hdc, *key, label, theme, dpi);
    }
}

pub fn draw_tabs(
    hdc: gdi::HDC,
    rect: UiRect,
    labels: &[&str],
    widths: &[i32],
    active: usize,
    theme: UiTheme,
    dpi: u32,
) {
    let metrics = Metrics::standard();
    for (index, (label, tab)) in labels
        .iter()
        .zip(tab_layout_dpi(rect, labels, widths, dpi).iter())
        .enumerate()
    {
        let selected = index == active;
        if selected {
            fill_ui_rect(hdc, *tab, theme.surface);
        }
        let (text_width, text_height) = measure_text(hdc, label, metrics.font_body, selected, dpi);
        if selected {
            let selection = shiori_layout(*tab, text_width, text_height, dpi);
            if let Some(ribbon) = selection.ribbon {
                draw_shiori(hdc, ribbon, theme);
            }
            draw_text(
                hdc,
                selection.text,
                label,
                metrics.font_body,
                theme.accent,
                true,
                false,
                TextAlign::Left,
                dpi,
            );
        } else {
            draw_text(
                hdc,
                *tab,
                label,
                metrics.font_body,
                theme.text_muted,
                false,
                false,
                TextAlign::Center,
                dpi,
            );
        }
        let divider_height = Metrics::scale(1, dpi).max(1);
        fill_ui_rect(
            hdc,
            UiRect {
                left: tab.left,
                top: tab.bottom - divider_height,
                right: tab.right,
                bottom: tab.bottom,
            },
            theme.border,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_table_row(
    hdc: gdi::HDC,
    rect: UiRect,
    index: usize,
    label: &str,
    value: &str,
    selected: bool,
    header: bool,
    theme: UiTheme,
    dpi: u32,
) {
    let metrics = Metrics::standard();
    let size = if header {
        metrics.font_small
    } else {
        metrics.font_body
    };
    let bold = selected && !header;
    let (label_width, _) = measure_text(hdc, label, size, bold, dpi);
    let (value_width, _) = measure_text(hdc, value, size, false, dpi);
    let layout = table_row_layout_dpi(rect, index, label_width, value_width, dpi);
    if selected {
        fill_ui_rect(hdc, layout.row, theme.surface_raised);
        if let Some(ribbon) = layout.shiori {
            draw_shiori(hdc, ribbon, theme);
        }
    }
    fill_ui_rect(hdc, layout.divider, theme.border);
    draw_text(
        hdc,
        layout.label,
        label,
        size,
        if header {
            theme.text_muted
        } else if selected {
            theme.accent
        } else {
            theme.text
        },
        bold,
        false,
        TextAlign::Left,
        dpi,
    );
    draw_text(
        hdc,
        layout.value,
        value,
        size,
        if header { theme.text_muted } else { theme.text },
        false,
        false,
        TextAlign::Right,
        dpi,
    );
}

pub fn draw_chip(hdc: gdi::HDC, rect: UiRect, label: &str, on: bool) {
    let (theme, dpi) = drawing_context(hdc);
    draw_chip_with_theme(hdc, rect, label, on, ChipTone::Sakura, true, theme, dpi);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_chip_with_theme(
    hdc: gdi::HDC,
    rect: UiRect,
    label: &str,
    on: bool,
    tone: ChipTone,
    focused: bool,
    theme: UiTheme,
    dpi: u32,
) {
    let colors = chip_colors(theme, on, tone);
    let radius = (rect.bottom - rect.top).max(0) / 2;
    rounded_rect(
        hdc,
        rect,
        colors.fill,
        colors.border,
        Metrics::scale(1, dpi).max(1),
        radius,
    );
    draw_text(
        hdc,
        rect,
        label,
        Metrics::standard().font_small,
        colors.text,
        false,
        false,
        TextAlign::Center,
        dpi,
    );
    if focused {
        draw_focus_ring(hdc, rect, theme, dpi, radius);
    }
}

pub fn draw_placeholder_lines(hdc: gdi::HDC, rect: UiRect, lines: usize) {
    let (theme, dpi) = drawing_context(hdc);
    draw_placeholder_lines_with_theme(hdc, rect, lines, theme, dpi);
}

pub fn draw_placeholder_lines_with_theme(
    hdc: gdi::HDC,
    rect: UiRect,
    lines: usize,
    theme: UiTheme,
    dpi: u32,
) {
    for bar in placeholder_layout_dpi(rect, lines, dpi) {
        fill_ui_rect(hdc, bar, theme.text_muted);
    }
}

pub fn erase_background(hwnd: foundation::HWND, hdc: gdi::HDC, brushes: &Brushes) -> bool {
    let mut rectangle = foundation::RECT::default();
    unsafe {
        if ui::GetClientRect(hwnd, &mut rectangle) == 0 {
            return false;
        }
    }
    fill_rect(hdc, &rectangle, brushes.theme().background);
    true
}

pub fn static_colors(brushes: &Brushes, hdc: gdi::HDC, raised: bool, muted: bool) -> gdi::HBRUSH {
    let theme = brushes.theme();
    let brush = if raised {
        brushes.surface()
    } else {
        brushes.background()
    };
    unsafe {
        gdi::SetTextColor(
            hdc,
            colorref(if muted { theme.text_muted } else { theme.text }),
        );
        gdi::SetBkColor(
            hdc,
            colorref(if raised {
                theme.surface_raised
            } else {
                theme.background
            }),
        );
    }
    brush
}

pub fn draw_button(
    item: &controls::DRAWITEMSTRUCT,
    brushes: &Brushes,
    dpi: u32,
    primary: bool,
    active: bool,
) {
    let theme = brushes.theme();
    let metrics = Metrics::standard();
    let dpi = dpi.max(96);
    let scale = |value| Metrics::scale(value, dpi);
    let rectangle = item.rcItem;
    let pressed = item.itemState & controls::ODS_SELECTED != 0;
    let disabled = item.itemState & controls::ODS_DISABLED != 0;
    let focused = item.itemState & controls::ODS_FOCUS != 0;
    fill_rect(item.hDC, &rectangle, theme.background);
    let (face, text, edge) = if primary {
        (theme.accent_fill, theme.accent_text, theme.accent_fill)
    } else {
        (
            if pressed && !active {
                theme.surface
            } else {
                theme.surface_raised
            },
            if disabled {
                theme.text_muted
            } else if active {
                theme.accent
            } else {
                theme.text
            },
            if active { theme.accent } else { theme.border },
        )
    };
    let radius = scale(metrics.radius);
    unsafe {
        let brush = gdi::CreateSolidBrush(colorref(face));
        let pen = gdi::CreatePen(gdi::PS_SOLID, scale(1).max(1), colorref(edge));
        let old_brush = gdi::SelectObject(item.hDC, brush);
        let old_pen = gdi::SelectObject(item.hDC, pen);
        gdi::RoundRect(
            item.hDC,
            rectangle.left,
            rectangle.top,
            rectangle.right,
            rectangle.bottom,
            radius,
            radius,
        );
        gdi::SelectObject(item.hDC, old_pen);
        gdi::SelectObject(item.hDC, old_brush);
        gdi::DeleteObject(pen);
        gdi::DeleteObject(brush);

        let mut label = [0u16; 256];
        let length = ui::GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
        let mut measure = foundation::RECT::default();
        gdi::DrawTextW(
            item.hDC,
            label.as_ptr(),
            length,
            &mut measure,
            gdi::DT_SINGLELINE | gdi::DT_CALCRECT,
        );
        let mut text_rect = rectangle;
        let mut format = gdi::DT_CENTER | gdi::DT_VCENTER | gdi::DT_SINGLELINE;
        if active && !primary {
            let layout = shiori_layout(
                UiRect {
                    left: rectangle.left,
                    top: rectangle.top,
                    right: rectangle.right,
                    bottom: rectangle.bottom,
                },
                measure.right - measure.left,
                measure.bottom - measure.top,
                dpi,
            );
            if let Some(ribbon) = layout.ribbon {
                let rose = TokenSet::embedded()
                    .palette_color("rose")
                    .unwrap_or(theme.accent);
                fill_rect(
                    item.hDC,
                    &foundation::RECT {
                        left: ribbon.left,
                        top: ribbon.top,
                        right: ribbon.right,
                        bottom: ribbon.bottom,
                    },
                    rose,
                );
                text_rect = foundation::RECT {
                    left: layout.text.left,
                    top: layout.text.top,
                    right: layout.text.right,
                    bottom: layout.text.bottom,
                };
                format = gdi::DT_LEFT | gdi::DT_VCENTER | gdi::DT_SINGLELINE;
            }
        }
        if pressed {
            text_rect.top += scale(1);
            text_rect.bottom += scale(1);
        }
        gdi::SetBkMode(item.hDC, gdi::TRANSPARENT as i32);
        gdi::SetTextColor(item.hDC, colorref(text));
        gdi::DrawTextW(item.hDC, label.as_ptr(), length, &mut text_rect, format);

        if focused {
            let width = scale(metrics.focus_width.max(2)).max(2);
            let pen = gdi::CreatePen(gdi::PS_SOLID, width, colorref(theme.focus_ring));
            let old_pen = gdi::SelectObject(item.hDC, pen);
            let old_brush = gdi::SelectObject(item.hDC, gdi::GetStockObject(gdi::NULL_BRUSH));
            let inset = width / 2;
            gdi::RoundRect(
                item.hDC,
                rectangle.left + inset,
                rectangle.top + inset,
                rectangle.right - inset + 1,
                rectangle.bottom - inset + 1,
                radius,
                radius,
            );
            gdi::SelectObject(item.hDC, old_brush);
            gdi::SelectObject(item.hDC, old_pen);
            gdi::DeleteObject(pen);
        }
    }
}

pub fn button(
    parent: foundation::HWND,
    id: i32,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> foundation::HWND {
    control(
        parent,
        id,
        "Button",
        text,
        ui::WS_CHILD | ui::WS_VISIBLE | ui::WS_TABSTOP | ui::BS_OWNERDRAW as u32,
        x,
        y,
        width,
        height,
    )
}

pub fn static_control(
    parent: foundation::HWND,
    id: i32,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> foundation::HWND {
    control(
        parent,
        id,
        "Static",
        text,
        ui::WS_CHILD | ui::WS_VISIBLE | 0x0200,
        x,
        y,
        width,
        height,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn edit(
    parent: foundation::HWND,
    id: i32,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    multiline: bool,
    readonly: bool,
) -> foundation::HWND {
    let mut style = ui::WS_CHILD | ui::WS_VISIBLE | ui::WS_TABSTOP | ui::WS_BORDER;
    // Without ES_AUTOHSCROLL a multi-line box wraps long lines instead of cutting them off.
    if !multiline {
        style |= ui::ES_AUTOHSCROLL as u32;
    } else {
        style |= ui::ES_MULTILINE as u32
            | ui::ES_AUTOVSCROLL as u32
            | ui::ES_WANTRETURN as u32
            | ui::WS_VSCROLL;
    }
    if readonly {
        style |= ui::ES_READONLY as u32;
    }
    control(parent, id, "Edit", text, style, x, y, width, height)
}

pub fn listbox(
    parent: foundation::HWND,
    id: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> foundation::HWND {
    control(
        parent,
        id,
        "ListBox",
        "",
        ui::WS_CHILD
            | ui::WS_VISIBLE
            | ui::WS_TABSTOP
            | ui::WS_BORDER
            | ui::WS_VSCROLL
            | ui::LBS_NOTIFY as u32
            | ui::LBS_NOINTEGRALHEIGHT as u32,
        x,
        y,
        width,
        height,
    )
}

pub fn checkbox(
    parent: foundation::HWND,
    id: i32,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> foundation::HWND {
    control(
        parent,
        id,
        "Button",
        text,
        ui::WS_CHILD | ui::WS_VISIBLE | ui::WS_TABSTOP | ui::BS_AUTOCHECKBOX as u32,
        x,
        y,
        width,
        height,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn control(
    parent: foundation::HWND,
    id: i32,
    class: &str,
    text: &str,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> foundation::HWND {
    let class = wide(class);
    let text = wide(&control_lines(text));
    unsafe {
        ui::CreateWindowExW(
            0,
            class.as_ptr(),
            text.as_ptr(),
            style,
            x,
            y,
            width,
            height,
            parent,
            id as isize as ui::HMENU,
            instance(),
            null(),
        )
    }
}

pub struct AppClass {
    name: Vec<u16>,
    icon: ui::HICON,
}

impl AppClass {
    pub fn register(name: &str, icon: IconKind, wndproc: ui::WNDPROC) -> Result<Self, String> {
        let name = wide(name);
        let icon = create_icon(icon);
        if icon.is_null() {
            return Err("could not create the original app icon".into());
        }
        unsafe {
            hidpi::SetProcessDpiAwarenessContext(hidpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let class = ui::WNDCLASSEXW {
                cbSize: size_of::<ui::WNDCLASSEXW>() as u32,
                style: ui::CS_DBLCLKS,
                lpfnWndProc: wndproc,
                hInstance: instance(),
                hIcon: icon,
                hCursor: ui::LoadCursorW(null_mut(), ui::IDC_ARROW),
                hbrBackground: null_mut(),
                lpszClassName: name.as_ptr(),
                hIconSm: icon,
                ..zeroed()
            };
            if ui::RegisterClassExW(&class) == 0 {
                ui::DestroyIcon(icon);
                return Err("could not register the app window class".into());
            }
        }
        Ok(Self { name, icon })
    }

    pub fn create(
        &self,
        title: &str,
        width: i32,
        height: i32,
        param: *const c_void,
    ) -> Result<foundation::HWND, String> {
        let title = wide(title);
        let dpi = unsafe { hidpi::GetDpiForSystem() }.max(96);
        let hwnd = unsafe {
            ui::CreateWindowExW(
                ui::WS_EX_CONTROLPARENT,
                self.name.as_ptr(),
                title.as_ptr(),
                ui::WS_OVERLAPPEDWINDOW | ui::WS_CLIPCHILDREN,
                ui::CW_USEDEFAULT,
                0,
                Metrics::scale(width, dpi),
                Metrics::scale(height, dpi),
                null_mut(),
                null_mut(),
                instance(),
                param,
            )
        };
        if hwnd.is_null() {
            return Err("could not create the app window".into());
        }
        unsafe {
            // Apps answer WM_NCCREATE themselves, so Windows never stored the title.
            ui::SetWindowTextW(hwnd, title.as_ptr());
            ui::ShowWindow(hwnd, ui::SW_SHOW);
            gdi::UpdateWindow(hwnd);
            input_focus(hwnd);
        }
        Ok(hwnd)
    }
}

impl Drop for AppClass {
    fn drop(&mut self) {
        unsafe {
            ui::UnregisterClassW(self.name.as_ptr(), instance());
            ui::DestroyIcon(self.icon);
        }
    }
}

fn input_focus(hwnd: foundation::HWND) {
    unsafe {
        input::SetFocus(hwnd);
    }
}

pub fn focus(hwnd: foundation::HWND) {
    input_focus(hwnd);
}

pub fn message_loop() -> Result<(), String> {
    unsafe {
        let mut message: ui::MSG = zeroed();
        loop {
            let result = ui::GetMessageW(&mut message, null_mut(), 0, 0);
            if result == -1 {
                return Err("window message loop failed".into());
            }
            if result == 0 {
                return Ok(());
            }
            let root = ui::GetAncestor(message.hwnd, ui::GA_ROOT);
            if root.is_null() || ui::IsDialogMessageW(root, &message) == 0 {
                ui::TranslateMessage(&message);
                ui::DispatchMessageW(&message);
            }
        }
    }
}

pub fn invalidate_tree(hwnd: foundation::HWND) {
    unsafe extern "system" fn child(hwnd: foundation::HWND, _: isize) -> i32 {
        unsafe {
            gdi::InvalidateRect(hwnd, null(), 1);
        }
        1
    }
    unsafe {
        gdi::InvalidateRect(hwnd, null(), 1);
        ui::EnumChildWindows(hwnd, Some(child), 0);
    }
}

pub fn show_error(hwnd: foundation::HWND, message: &str) {
    let message = wide(message);
    let title = wide("LyfeOS");
    unsafe {
        ui::MessageBoxW(
            hwnd,
            message.as_ptr(),
            title.as_ptr(),
            ui::MB_OK | ui::MB_ICONERROR,
        );
    }
}

fn instance() -> foundation::HINSTANCE {
    unsafe { loader::GetModuleHandleW(null()) }
}

fn create_icon(kind: IconKind) -> ui::HICON {
    create_icon_for_theme(kind, UiTheme::dark())
}

fn create_icon_for_theme(kind: IconKind, theme: UiTheme) -> ui::HICON {
    let mut image = IconImage::new(theme.surface_raised);
    match kind {
        IconKind::Calculator => {
            image.rect(4, 4, 28, 28, theme.accent_fill);
            image.rect(7, 7, 25, 13, theme.accent_text);
            for y in [17, 22] {
                for x in [7, 13, 19, 25] {
                    image.rect(x - 1, y - 1, x + 2, y + 2, theme.accent_text);
                }
            }
        }
        IconKind::Clock => {
            image.rect(3, 3, 29, 29, theme.accent_fill);
            image.circle(16, 16, 11, theme.accent_text);
            image.rect(15, 8, 18, 17, theme.accent_fill);
            image.rect(15, 15, 23, 18, theme.accent_fill);
        }
        IconKind::Notes => {
            image.rect(3, 3, 29, 29, theme.accent);
            image.rect(7, 5, 25, 27, theme.accent_text);
            for y in [10, 15, 20] {
                image.rect(10, y, 22, y + 2, theme.accent);
            }
        }
        IconKind::Calendar => {
            image.rect(3, 3, 29, 29, theme.accent_fill);
            image.rect(6, 7, 26, 27, theme.accent_text);
            image.rect(6, 7, 26, 12, theme.accent);
            image.rect(10, 4, 12, 10, theme.accent_text);
            image.rect(20, 4, 22, 10, theme.accent_text);
            for y in [16, 21] {
                for x in [10, 16, 22] {
                    image.rect(x - 1, y - 1, x + 2, y + 2, theme.accent);
                }
            }
        }
        IconKind::Controls => {
            image.rect(3, 3, 29, 29, theme.accent_fill);
            for (y, knob) in [(11, 20), (21, 12)] {
                image.rect(7, y - 1, 25, y + 1, theme.accent_text);
                image.circle(knob, y, 4, theme.accent_text);
                image.circle(knob, y, 2, theme.accent_fill);
            }
        }
        IconKind::Archive => {
            image.rect(3, 3, 29, 29, theme.accent_fill);
            image.rect(6, 8, 26, 26, theme.accent_text);
            for (index, y) in (6..20).step_by(2).enumerate() {
                let x = if index % 2 == 0 { 14 } else { 16 };
                image.rect(x, y, x + 2, y + 2, theme.accent);
            }
            image.rect(14, 20, 18, 24, theme.accent);
        }
        IconKind::Recovery => {
            image.rect(3, 3, 29, 29, theme.accent_fill);
            image.rect(12, 5, 26, 21, theme.accent);
            image.rect(7, 9, 21, 27, theme.accent_text);
            image.circle(14, 18, 4, theme.accent_fill);
        }
        IconKind::Settings => {
            image.rect(3, 3, 29, 29, theme.accent_fill);
            for y in [8, 15, 22] {
                image.rect(7, y, 16, y + 2, theme.accent_text);
                image.rect(18, y - 1, 26, y + 3, theme.accent_text);
                image.rect(22, y, 25, y + 2, theme.accent_fill);
            }
        }
        IconKind::Mail => {
            image.rect(3, 3, 29, 29, theme.accent_fill);
            image.rect(6, 9, 26, 24, theme.accent_text);
            for step in 0..10 {
                for x in [6 + step, 25 - step] {
                    image.rect(
                        x,
                        9 + step * 3 / 4,
                        x + 1,
                        11 + step * 3 / 4,
                        theme.accent_fill,
                    );
                }
            }
        }
        IconKind::Packages => {
            image.rect(3, 3, 29, 29, theme.accent_fill);
            for (x, y) in [(6, 6), (17, 6), (6, 17), (17, 17)] {
                image.rect(x, y, x + 9, y + 9, theme.accent_text);
                image.rect(x + 4, y, x + 5, y + 9, theme.accent);
            }
        }
        IconKind::Browser => {
            image.rect(3, 3, 29, 29, theme.accent_fill);
            image.circle(16, 16, 10, theme.accent_text);
            image.rect(15, 6, 17, 27, theme.accent);
            image.rect(6, 15, 27, 17, theme.accent);
            image.circle(16, 16, 3, theme.accent);
        }
    }
    let mask = [0u8; 32 * 4];
    unsafe {
        ui::CreateIcon(
            instance(),
            32,
            32,
            1,
            32,
            mask.as_ptr(),
            image.pixels.as_ptr(),
        )
    }
}

struct IconImage {
    pixels: Vec<u8>,
}

impl IconImage {
    fn new(color: Rgb) -> Self {
        let mut image = Self {
            pixels: vec![0; 32 * 32 * 4],
        };
        image.rect(0, 0, 32, 32, color);
        image
    }

    fn set(&mut self, x: i32, y: i32, color: Rgb) {
        if !(0..32).contains(&x) || !(0..32).contains(&y) {
            return;
        }
        let index = (y as usize * 32 + x as usize) * 4;
        self.pixels[index] = color.b;
        self.pixels[index + 1] = color.g;
        self.pixels[index + 2] = color.r;
        self.pixels[index + 3] = 255;
    }

    fn rect(&mut self, left: i32, top: i32, right: i32, bottom: i32, color: Rgb) {
        for y in top..bottom {
            for x in left..right {
                self.set(x, y, color);
            }
        }
    }

    fn circle(&mut self, center_x: i32, center_y: i32, radius: i32, color: Rgb) {
        for y in center_y - radius..=center_y + radius {
            for x in center_x - radius..=center_x + radius {
                if (x - center_x) * (x - center_x) + (y - center_y) * (y - center_y)
                    <= radius * radius
                {
                    self.set(x, y, color);
                }
            }
        }
    }
}
