#![allow(unsafe_code)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use super::{colorref, fonts, shiori_layout, Metrics, Rect as UiRect, UiTheme};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    Calculator,
    Clock,
    Notes,
    Calendar,
}

pub fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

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

pub fn create_font(dpi: u32, size: i32, bold: bool) -> gdi::HFONT {
    let face = wide(fonts::UI);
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
        String::from_utf16_lossy(&buffer)
    }
}

pub fn set_text(hwnd: foundation::HWND, value: &str) {
    let value = wide(value);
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
    let mut style =
        ui::WS_CHILD | ui::WS_VISIBLE | ui::WS_TABSTOP | ui::WS_BORDER | ui::ES_AUTOHSCROLL as u32;
    if multiline {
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
fn control(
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
    let text = wide(text);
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
    let theme = UiTheme::dark();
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
