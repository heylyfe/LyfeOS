//! The window to choose widgets in: a small wallpaper for each, with a switch.

use crate::draw::picture;
use crate::windows::{local_time, menu, stop_if_done, with};
use design_tokens::ui::win32::canvas::{
    blend_title_bar, button_face, palette, watch_mouse, Canvas, Look as Face, LEFT,
};
use design_tokens::ui::win32::{self, AppClass, IconKind};
use design_tokens::ui::{Metrics, UiTheme};
use std::cell::Cell;
use std::ptr::{null, null_mut};
use widgets_core::{Face as Shown, Kind, Look, WeatherFace};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const CLASS: &str = "LyfeOS.Widgets.Window";
/// The inside of the window, in 96-DPI pixels.
const WIDTH: i32 = 740;
const HEIGHT: i32 = 512;
const EDGE: i32 = 24;
const TILE: (i32, i32) = (220, 216);
const GAP: i32 = 16;
/// How high the little wallpaper is.
const PAPER: i32 = 164;
const IDC_ENTER: i32 = 1;
const IDC_ESCAPE: i32 = 2;
const IDC_TILE: i32 = 100;
const IDC_TIDY: i32 = 200;

thread_local! {
    static CLASS_MADE: Cell<Option<*const AppClass>> = const { Cell::new(None) };
    static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
}

pub fn register() -> Result<Box<AppClass>, String> {
    let class = Box::new(AppClass::register(
        CLASS,
        IconKind::Widgets,
        Some(window_proc),
    )?);
    // `run` keeps the box until the last window is gone.
    CLASS_MADE.set(Some(&*class));
    Ok(class)
}

pub fn is_open() -> bool {
    !WINDOW.get().is_null()
}

pub fn open() -> Result<(), String> {
    if !is_open() {
        let class = CLASS_MADE.get().ok_or("the window class is missing")?;
        let hwnd = unsafe { (*class).create("Widgets", WIDTH, HEIGHT, null())? };
        WINDOW.set(hwnd);
        win32::focus(unsafe { ui::GetDlgItem(hwnd, IDC_TILE) });
    }
    let hwnd = WINDOW.get();
    unsafe {
        if ui::IsIconic(hwnd) != 0 {
            ui::ShowWindow(hwnd, ui::SW_RESTORE);
        }
        ui::SetForegroundWindow(hwnd);
    }
    Ok(())
}

/// Something about the widgets changed.
pub fn refresh() {
    let hwnd = WINDOW.get();
    if hwnd.is_null() {
        return;
    }
    if let Some(theme) = with(|app| app.theme) {
        blend_title_bar(hwnd, &theme);
    }
    for (index, kind) in (0..).zip(Kind::ALL) {
        let on = with(|app| app.is_on(kind)) == Some(true);
        let state = if on { "on" } else { "off" };
        let tile = unsafe { ui::GetDlgItem(hwnd, IDC_TILE + index) };
        win32::set_text(tile, &format!("{}, {state}", kind.name()));
    }
    win32::invalidate_tree(hwnd);
}

fn place(index: i32) -> (i32, i32) {
    let across = EDGE + index % 3 * (TILE.0 + GAP);
    (across, EDGE + index / 3 * (TILE.1 + GAP))
}

fn create(hwnd: HWND) {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let px = |value| Metrics::scale(value, dpi);
    let button = |id: i32, text: &str, at: (i32, i32), size: (i32, i32)| {
        let (width, height) = (px(size.0), px(size.1));
        let made = win32::button(hwnd, id, text, px(at.0), px(at.1), width, height);
        watch_mouse(made);
    };
    for (index, kind) in (0..).zip(Kind::ALL) {
        button(IDC_TILE + index, kind.name(), place(index), TILE);
    }
    let (left, top) = place(5);
    let below = top + TILE.1 - 40;
    button(IDC_TIDY, "Line them up again", (left, below), (TILE.0, 40));
    unsafe {
        // Nothing in here grows, so the window does not either.
        let style = ui::GetWindowLongPtrW(hwnd, ui::GWL_STYLE);
        let fixed = !((ui::WS_THICKFRAME | ui::WS_MAXIMIZEBOX) as isize);
        ui::SetWindowLongPtrW(hwnd, ui::GWL_STYLE, style & fixed);
        let mut frame = RECT {
            right: px(WIDTH),
            bottom: px(HEIGHT),
            ..Default::default()
        };
        let style = (style & fixed) as u32;
        windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut frame, style, 0, 0, dpi);
        let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
        let how = ui::SWP_NOMOVE | ui::SWP_NOZORDER | ui::SWP_NOACTIVATE | ui::SWP_FRAMECHANGED;
        ui::SetWindowPos(hwnd, null_mut(), 0, 0, width, height, how);
    }
    WINDOW.set(hwnd);
    refresh();
}

/// The colour of a tile's little wallpaper: deep where the letters are white.
fn paper(kind: Kind, look: Look) -> &'static str {
    match look {
        Look::White => "slate",
        Look::Dark => "paper",
        Look::Card => match kind {
            Kind::Clock => "sky",
            Kind::Weather => "peach",
            Kind::Calendar => "lilac",
            Kind::Pc => "butter",
            Kind::Cat => "mint",
        },
    }
}

fn draw_tile(item: &controls::DRAWITEMSTRUCT, kind: Kind, theme: UiTheme, dpi: u32) {
    let Some((look, on, face)) = with(|app| {
        let on = app.is_on(kind);
        (app.spot(kind).look, on, app.face(kind))
    }) else {
        return;
    };
    let ready =
        on && !matches!(&face, Shown::Weather(face) if !matches!(face, WeatherFace::Known { .. }));
    let face = if ready {
        face
    } else {
        Shown::example(kind, local_time())
    };
    let radius = Metrics::standard().radius_large;
    let behind = theme.background;
    let Some((mut canvas, words)) = button_face(item, Face::Soft, radius, behind, theme, dpi)
    else {
        return;
    };
    let margin = canvas.px(10);
    let sheet = RECT {
        left: margin,
        top: margin,
        right: canvas.all.right - margin,
        bottom: canvas.px(PAPER),
    };
    let plain = theme.name == "high-contrast";
    let ground = if plain {
        theme.background
    } else {
        palette(paper(kind, look))
    };
    canvas.round(sheet, canvas.px(radius - 8), ground);
    let size = kind.size();
    let (wide, high) = (sheet.right - sheet.left, sheet.bottom - sheet.top);
    let room = canvas.px(12) * 2;
    let scale = ((wide - room) as f32 / size.0 as f32).min((high - room) as f32 / size.1 as f32);
    if let Some(small) = picture(&face, size, look, theme, scale) {
        let left = sheet.left + (wide - small.width) / 2;
        let top = sheet.top + (high - small.height) / 2;
        let across = canvas.all.right;
        let pixels = canvas.pixels();
        for (index, over) in small.pixels.iter().enumerate() {
            let (x, y) = (index as i32 % small.width, index as i32 / small.width);
            let under = &mut pixels[((top + y) * across + left + x) as usize];
            let (over, below) = (over.to_le_bytes(), under.to_le_bytes());
            let part = |at: usize| {
                let left = u32::from(below[at]) * (255 - u32::from(over[3])) / 255;
                (u32::from(over[at]) + left).min(255) as u8
            };
            *under = u32::from_le_bytes([part(0), part(1), part(2), 0]);
        }
    }
    let line = RECT {
        left: canvas.px(18),
        top: canvas.px(PAPER),
        right: canvas.all.right - canvas.px(64),
        bottom: canvas.all.bottom - canvas.px(2),
    };
    let font = win32::create_font(dpi, 16, true);
    canvas.text(kind.name(), line, font, words, LEFT);
    let center = (
        canvas.all.right - canvas.px(38),
        (line.top + line.bottom) / 2,
    );
    canvas.switch(center, on);
    present(canvas, item, font);
}

fn present(canvas: Canvas, item: &controls::DRAWITEMSTRUCT, font: gdi::HFONT) {
    canvas.present(item.hDC, item.rcItem.left, item.rcItem.top);
    drop(canvas);
    unsafe { gdi::DeleteObject(font) };
}

fn draw_item(item: &controls::DRAWITEMSTRUCT) {
    let Some(theme) = with(|app| app.theme) else {
        return;
    };
    let dpi = unsafe { GetDpiForWindow(item.hwndItem) }.max(96);
    let id = item.CtlID as i32;
    if let Some(kind) = Kind::ALL.get((id - IDC_TILE) as usize) {
        return draw_tile(item, *kind, theme, dpi);
    }
    let metrics = Metrics::standard();
    let (radius, behind) = (metrics.radius, theme.background);
    if let Some((mut canvas, words)) = button_face(item, Face::Soft, radius, behind, theme, dpi) {
        let font = win32::create_font(dpi, metrics.font_body, true);
        let label = win32::window_text(item.hwndItem);
        let all = canvas.all;
        canvas.text(&label, all, font, words, gdi::DT_CENTER);
        present(canvas, item, font);
    }
}

fn paint(hwnd: HWND) {
    unsafe {
        let mut work = gdi::PAINTSTRUCT::default();
        let hdc = gdi::BeginPaint(hwnd, &mut work);
        let dpi = GetDpiForWindow(hwnd).max(96);
        let mut client = RECT::default();
        ui::GetClientRect(hwnd, &mut client);
        let theme = with(|app| app.theme).unwrap_or_else(UiTheme::dark);
        if let Some(mut canvas) = Canvas::new(client.right, client.bottom, theme, dpi) {
            canvas.fill(client, theme.background);
            let (left, top) = place(5);
            let part = |canvas: &Canvas, down: i32, high: i32| RECT {
                left: canvas.px(left + 4),
                top: canvas.px(top + down),
                right: canvas.px(left + TILE.0),
                bottom: canvas.px(top + down + high),
            };
            let bold = win32::create_font(dpi, 16, true);
            let body = win32::create_font(dpi, 14, false);
            let line = part(&canvas, 6, 24);
            canvas.text("On your desktop", line, bold, theme.text, LEFT);
            let words = "Drag a widget to move it. Right-click it, or its picture here, \
                         to change its look and size.";
            let lines = part(&canvas, 38, 110);
            canvas.lines(words, lines, body, theme.text_muted);
            canvas.present(hdc, 0, 0);
            drop(canvas);
            gdi::DeleteObject(bold);
            gdi::DeleteObject(body);
        }
        gdi::EndPaint(hwnd, &work);
    }
}

fn command(id: i32) {
    match id {
        IDC_ENTER => {
            let focus = unsafe { ui::GetDlgCtrlID(GetFocus()) };
            if focus >= IDC_TILE {
                command(focus);
            }
        }
        IDC_ESCAPE => unsafe {
            ui::PostMessageW(WINDOW.get(), ui::WM_CLOSE, 0, 0);
        },
        IDC_TIDY => {
            with(|app| app.tidy());
        }
        _ => {
            if let Some(kind) = Kind::ALL.get((id - IDC_TILE) as usize) {
                with(|app| {
                    let on = app.is_on(*kind);
                    app.turn(*kind, !on);
                });
                refresh();
            }
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        ui::WM_CREATE => create(hwnd),
        ui::WM_COMMAND => command((wparam & 0xFFFF) as i32),
        ui::WM_DRAWITEM => {
            draw_item(&*(lparam as *const controls::DRAWITEMSTRUCT));
            return 1;
        }
        ui::WM_ERASEBKGND => return 1,
        ui::WM_PAINT => paint(hwnd),
        ui::WM_CONTEXTMENU => {
            let id = ui::GetDlgCtrlID(wparam as HWND);
            let Some(kind) = Kind::ALL.get((id - IDC_TILE) as usize) else {
                return 0;
            };
            let mut at = (lparam as i16 as i32, (lparam >> 16) as i16 as i32);
            if lparam == -1 {
                // From the keyboard: at the tile itself.
                let mut tile = RECT::default();
                ui::GetWindowRect(wparam as HWND, &mut tile);
                at = ((tile.left + tile.right) / 2, (tile.top + tile.bottom) / 2);
            }
            menu(*kind, at);
        }
        ui::WM_CLOSE => {
            ui::DestroyWindow(hwnd);
        }
        ui::WM_DESTROY => {
            WINDOW.set(null_mut());
            stop_if_done();
        }
        _ => return ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
    0
}
