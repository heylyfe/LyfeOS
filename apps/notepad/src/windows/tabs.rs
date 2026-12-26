//! The tab strip above the text.
//!
//! It is Windows' own tab control, so a screen reader finds tab items with a
//! name and a selection, and tooltips work. Only the faces are drawn here, and
//! the mouse is handled here to add closing and dragging.

use super::{state_of, typing, UiState};
use crate::editor::TabId;
use crate::tab_strip;
use crate::theme::Theme;
use design_tokens::ui::win32::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

/// Sizes at 96 DPI.
const HEIGHT: i32 = 36;
const PLUS: i32 = 36;
/// The room for the close cross or the unsaved dot.
const SLOT: i32 = 28;

#[derive(Clone, Copy, PartialEq)]
enum Press {
    Cross(TabId),
    Middle(TabId),
    Tab {
        id: TabId,
        start: i32,
        dragging: bool,
    },
}

pub(super) struct Strip {
    control: HWND,
    pub(super) plus: HWND,
    /// The names the control holds.
    names: Vec<String>,
    front: Option<usize>,
    hover: Option<usize>,
    press: Option<Press>,
    tip: Vec<u16>,
}

fn scale(hwnd: HWND, value: i32) -> i32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    value * dpi as i32 / 96
}

pub(super) unsafe fn height(hwnd: HWND) -> i32 {
    scale(hwnd, HEIGHT)
}

pub(super) unsafe fn create(parent: HWND) -> Strip {
    let classes = controls::INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<controls::INITCOMMONCONTROLSEX>() as u32,
        dwICC: controls::ICC_TAB_CLASSES,
    };
    controls::InitCommonControlsEx(&classes);
    let make = |class: *const u16, name: &str, style: u32| {
        ui::CreateWindowExW(
            0,
            class,
            wide(name).as_ptr(),
            ui::WS_CHILD | ui::WS_VISIBLE | style,
            0,
            0,
            1,
            1,
            parent,
            null_mut(),
            null_mut(),
            null(),
        )
    };
    let control = make(
        controls::WC_TABCONTROLW,
        "Tabs",
        ui::WS_CLIPCHILDREN
            | controls::TCS_FIXEDWIDTH
            | controls::TCS_FOCUSNEVER
            | controls::TCS_TOOLTIPS,
    );
    SetWindowSubclass(control, Some(tab_proc), 1, parent as usize);
    ui::SendMessageW(control, ui::WM_SETFONT, super::ui_font() as usize, 0);
    // The name is what a screen reader says; the face is a drawn plus.
    let plus = make(wide("Button").as_ptr(), "New tab", ui::BS_OWNERDRAW as u32);
    Strip {
        control,
        plus,
        names: Vec::new(),
        front: None,
        hover: None,
        press: None,
        tip: Vec::new(),
    }
}

/// Make the strip show the tabs of the core.
pub(super) unsafe fn sync(hwnd: HWND, state: &mut UiState) {
    let app = &*state.app;
    let names: Vec<String> = app
        .tabs()
        .iter()
        .map(|tab| tab_strip::accessible_name(&tab.title, tab.dirty))
        .collect();
    let front = app
        .tabs()
        .iter()
        .position(|tab| Some(tab.id) == app.active_tab_id());
    let strip = &mut state.strip;
    if names == strip.names && front == strip.front {
        return;
    }
    let count_changed = names.len() != strip.names.len();
    for (index, name) in names.iter().enumerate() {
        if strip.names.get(index) == Some(name) {
            continue;
        }
        let mut text = wide(name);
        let mut item: controls::TCITEMW = std::mem::zeroed();
        item.mask = controls::TCIF_TEXT;
        item.pszText = text.as_mut_ptr();
        let message = if index < strip.names.len() {
            controls::TCM_SETITEMW
        } else {
            controls::TCM_INSERTITEMW
        };
        ui::SendMessageW(strip.control, message, index, &raw const item as LPARAM);
    }
    for index in (names.len()..strip.names.len()).rev() {
        ui::SendMessageW(strip.control, controls::TCM_DELETEITEM, index, 0);
    }
    strip.names = names;
    strip.front = front;
    if count_changed {
        strip.hover = None;
        place(hwnd, state);
    } else {
        show_front(state);
    }
    gdi::InvalidateRect(state.strip.control, null(), 0);
}

/// Put the strip along the top of the window, the plus behind the last tab.
pub(super) unsafe fn place(hwnd: HWND, state: &UiState) {
    let mut client: RECT = std::mem::zeroed();
    ui::GetClientRect(hwnd, &mut client);
    let (high, plus) = (height(hwnd), scale(hwnd, PLUS));
    let count = state.strip.names.len();
    let room = (client.right - plus - 8).max(1);
    let wide_each = tab_strip::item_width(room, count, GetDpiForWindow(hwnd).max(96));
    let size = ((high - 4) as u32) << 16 | wide_each as u32;
    ui::SendMessageW(
        state.strip.control,
        controls::TCM_SETITEMSIZE,
        0,
        size as LPARAM,
    );
    // A little more than the tabs, or the control thinks they do not fit.
    let used = (wide_each * count as i32 + 6).min(client.right - plus);
    ui::MoveWindow(state.strip.control, 0, 0, used, high, 1);
    ui::MoveWindow(state.strip.plus, used, 0, plus, high, 1);
    // The control keeps an old scroll position when it gets wider, or loses the
    // tab in front from sight when it gets narrower. Scroll from the start again.
    let start = ui::SB_THUMBPOSITION as usize;
    ui::SendMessageW(state.strip.control, ui::WM_HSCROLL, start, 0);
    ui::SendMessageW(state.strip.control, controls::TCM_SETCURSEL, usize::MAX, 0);
    show_front(state);
    gdi::InvalidateRect(state.strip.control, null(), 0);
}

/// Select the tab in front; the control scrolls to it.
unsafe fn show_front(state: &UiState) {
    if let Some(front) = state.strip.front {
        ui::SendMessageW(state.strip.control, controls::TCM_SETCURSEL, front, 0);
    }
}

pub(super) unsafe fn repaint(state: &UiState) {
    gdi::InvalidateRect(state.strip.control, null(), 0);
    gdi::InvalidateRect(state.strip.plus, null(), 0);
}

/// Bring another tab to the front, after what was typed is in the core.
pub(super) unsafe fn switch(hwnd: HWND, state: &mut UiState, change: impl FnOnce(&mut crate::App)) {
    if !typing::sync(state) {
        super::error_box(hwnd as _, "The last change could not be applied.");
        // Back to the tab that is shown.
        state.strip.front = None;
    } else {
        change(&mut *state.app);
    }
    super::refresh(hwnd as _);
    input::SetFocus(state.edit as HWND);
}

fn id_at(state: &UiState, index: usize) -> Option<TabId> {
    unsafe { (&*state.app).tabs().get(index).map(|tab| tab.id) }
}

unsafe fn item_rect(control: HWND, index: usize) -> RECT {
    let mut rect: RECT = std::mem::zeroed();
    ui::SendMessageW(
        control,
        controls::TCM_GETITEMRECT,
        index,
        &raw mut rect as LPARAM,
    );
    rect
}

/// The tab under a point, and whether that point is on its cross.
unsafe fn hit(control: HWND, count: usize, at: POINT) -> Option<(usize, bool)> {
    (0..count).find_map(|index| {
        let rect = item_rect(control, index);
        let inside = at.x >= rect.left && at.x < rect.right && at.y >= 0 && at.y <= rect.bottom + 2;
        inside.then(|| (index, at.x >= rect.right - scale(control, SLOT)))
    })
}

fn point(lparam: LPARAM) -> POINT {
    POINT {
        x: i32::from(lparam as i16),
        y: i32::from((lparam >> 16) as i16),
    }
}

/// Close a tab the way Ctrl+W does, and leave the keyboard in the text.
unsafe fn close(hwnd: HWND, state: &mut UiState, id: TabId) {
    typing::close_tab(hwnd as _, state, id);
    super::refresh(hwnd as _);
    input::SetFocus(state.edit as HWND);
}

unsafe extern "system" fn tab_proc(
    control: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    parent: usize,
) -> LRESULT {
    let parent = parent as HWND;
    let Some(state) = state_of(parent as _) else {
        return DefSubclassProc(control, message, wparam, lparam);
    };
    let count = state.strip.names.len();
    match message {
        ui::WM_ERASEBKGND => 1,
        ui::WM_PAINT => {
            let mut paint: gdi::PAINTSTRUCT = std::mem::zeroed();
            let dc = gdi::BeginPaint(control, &mut paint);
            let mut client: RECT = std::mem::zeroed();
            ui::GetClientRect(control, &mut client);
            // Drawn off screen first, so that nothing flickers.
            let memory = gdi::CreateCompatibleDC(dc);
            let bitmap = gdi::CreateCompatibleBitmap(dc, client.right, client.bottom);
            let old = gdi::SelectObject(memory, bitmap);
            draw(control, memory, state);
            gdi::BitBlt(
                dc,
                0,
                0,
                client.right,
                client.bottom,
                memory,
                0,
                0,
                gdi::SRCCOPY,
            );
            gdi::SelectObject(memory, old);
            gdi::DeleteObject(bitmap);
            gdi::DeleteDC(memory);
            gdi::EndPaint(control, &paint);
            0
        }
        ui::WM_PRINTCLIENT => {
            draw(control, wparam as gdi::HDC, state);
            0
        }
        ui::WM_LBUTTONDOWN | ui::WM_LBUTTONDBLCLK => {
            let at = point(lparam);
            match hit(control, count, at) {
                Some((index, cross)) => {
                    let Some(id) = id_at(state, index) else {
                        return 0;
                    };
                    state.strip.press = Some(if cross {
                        Press::Cross(id)
                    } else {
                        Press::Tab {
                            id,
                            start: at.x,
                            dragging: false,
                        }
                    });
                    input::SetCapture(control);
                    if !cross {
                        switch(parent, state, |app| {
                            let _ = app.activate_tab(id);
                        });
                    }
                }
                None if message == ui::WM_LBUTTONDBLCLK => switch(parent, state, |app| {
                    app.new_tab();
                }),
                None => {}
            }
            0
        }
        ui::WM_MOUSEMOVE => {
            let at = point(lparam);
            let over = hit(control, count, at).map(|(index, _)| index);
            if over != state.strip.hover {
                state.strip.hover = over;
                gdi::InvalidateRect(control, null(), 0);
                let mut track = input::TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<input::TRACKMOUSEEVENT>() as u32,
                    dwFlags: input::TME_LEAVE,
                    hwndTrack: control,
                    dwHoverTime: 0,
                };
                input::TrackMouseEvent(&mut track);
            }
            if let Some(Press::Tab {
                id,
                start,
                dragging,
            }) = state.strip.press
            {
                if dragging || (at.x - start).abs() > scale(control, 6) {
                    state.strip.press = Some(Press::Tab {
                        id,
                        start,
                        dragging: true,
                    });
                    let first = item_rect(control, 0);
                    let to =
                        tab_strip::drop_index(at.x, first.left, first.right - first.left, count);
                    if let Err(error) = (*state.app).move_tab(id, to) {
                        (*state.app).notify(format!("the tab order was not kept: {error}"));
                    }
                    super::refresh(parent as _);
                }
            }
            // The tooltip listens here.
            DefSubclassProc(control, message, wparam, lparam)
        }
        controls::WM_MOUSELEAVE => {
            state.strip.hover = None;
            gdi::InvalidateRect(control, null(), 0);
            DefSubclassProc(control, message, wparam, lparam)
        }
        ui::WM_LBUTTONUP => {
            let press = state.strip.press.take();
            if input::GetCapture() == control {
                input::ReleaseCapture();
            }
            if let Some(Press::Cross(id)) = press {
                let here = hit(control, count, point(lparam))
                    .filter(|(_, cross)| *cross)
                    .and_then(|(index, _)| id_at(state, index));
                if here == Some(id) {
                    close(parent, state, id);
                }
            }
            0
        }
        ui::WM_MBUTTONDOWN | ui::WM_MBUTTONDBLCLK => {
            state.strip.press = hit(control, count, point(lparam))
                .and_then(|(index, _)| id_at(state, index))
                .map(Press::Middle);
            0
        }
        ui::WM_MBUTTONUP => {
            let here =
                hit(control, count, point(lparam)).and_then(|(index, _)| id_at(state, index));
            if let (Some(Press::Middle(id)), Some(here)) = (state.strip.press.take(), here) {
                if id == here {
                    close(parent, state, id);
                }
            }
            0
        }
        ui::WM_CAPTURECHANGED => {
            if matches!(state.strip.press, Some(Press::Tab { .. } | Press::Cross(_))) {
                state.strip.press = None;
            }
            0
        }
        _ => DefSubclassProc(control, message, wparam, lparam),
    }
}

fn colour(rgb: design_tokens::Rgb) -> u32 {
    super::colorref(rgb)
}

unsafe fn fill(dc: gdi::HDC, rect: &RECT, rgb: design_tokens::Rgb) {
    let brush = gdi::CreateSolidBrush(colour(rgb));
    gdi::FillRect(dc, rect, brush);
    gdi::DeleteObject(brush);
}

/// A rounded face; `bottom` may lie below the strip to keep only the top round.
unsafe fn rounded(
    dc: gdi::HDC,
    rect: &RECT,
    face: design_tokens::Rgb,
    edge: design_tokens::Rgb,
    round: i32,
) {
    let brush = gdi::CreateSolidBrush(colour(face));
    let pen = gdi::CreatePen(gdi::PS_SOLID, 1, colour(edge));
    let old_brush = gdi::SelectObject(dc, brush);
    let old_pen = gdi::SelectObject(dc, pen);
    gdi::RoundRect(
        dc,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        round,
        round,
    );
    gdi::SelectObject(dc, old_brush);
    gdi::SelectObject(dc, old_pen);
    gdi::DeleteObject(brush);
    gdi::DeleteObject(pen);
}

unsafe fn text(dc: gdi::HDC, words: &str, mut rect: RECT, rgb: design_tokens::Rgb, flags: u32) {
    let words: Vec<u16> = words.encode_utf16().collect();
    gdi::SetTextColor(dc, colour(rgb));
    gdi::DrawTextW(
        dc,
        words.as_ptr(),
        words.len() as i32,
        &mut rect,
        flags | gdi::DT_SINGLELINE | gdi::DT_VCENTER | gdi::DT_NOPREFIX,
    );
}

unsafe fn draw(control: HWND, dc: gdi::HDC, state: &UiState) {
    let theme = Theme::by_name(state.theme_name);
    let mut client: RECT = std::mem::zeroed();
    ui::GetClientRect(control, &mut client);
    fill(dc, &client, theme.background());
    let old_font = gdi::SelectObject(dc, super::ui_font() as gdi::HFONT);
    gdi::SetBkMode(dc, gdi::TRANSPARENT as i32);
    let tabs = (*state.app).tabs();
    for (index, tab) in tabs.iter().enumerate().take(state.strip.names.len()) {
        let rect = item_rect(control, index);
        let front = state.strip.front == Some(index);
        let hover = state.strip.hover == Some(index);
        if front {
            let face = RECT {
                bottom: client.bottom + scale(control, 8),
                top: scale(control, 3),
                ..rect
            };
            rounded(
                dc,
                &face,
                theme.color("surface"),
                theme.color("border"),
                scale(control, 10),
            );
            let line = RECT {
                left: rect.left + scale(control, 10),
                right: rect.right - scale(control, 10),
                top: client.bottom - scale(control, 2),
                bottom: client.bottom,
            };
            fill(dc, &line, theme.accent());
        } else {
            // A line between tabs that are not in front.
            let line = RECT {
                left: rect.right - 1,
                right: rect.right,
                top: scale(control, 10),
                bottom: client.bottom - scale(control, 10),
            };
            fill(dc, &line, theme.color("border"));
        }
        let ink = if front || hover {
            theme.foreground()
        } else {
            theme.muted()
        };
        let slot = scale(control, SLOT);
        let narrow = rect.right - rect.left < slot * 3;
        // A narrow tab behind has room for its name or its cross, not both.
        let cross = hover || (front && !tab.dirty);
        let mark = cross || tab.dirty || !narrow;
        let name = RECT {
            left: rect.left + scale(control, 10),
            right: rect.right - if mark { slot } else { scale(control, 4) },
            top: scale(control, 3),
            bottom: client.bottom,
        };
        text(dc, &tab.title, name, ink, gdi::DT_END_ELLIPSIS);
        let place = RECT {
            left: rect.right - slot,
            right: rect.right - scale(control, 4),
            top: scale(control, 3),
            bottom: client.bottom,
        };
        if cross {
            text(dc, "\u{00D7}", place, ink, gdi::DT_CENTER);
        } else if tab.dirty {
            let (x, y) = (
                (place.left + place.right) / 2,
                (place.top + place.bottom) / 2,
            );
            let half = scale(control, 4);
            let dot = RECT {
                left: x - half,
                top: y - half,
                right: x + half,
                bottom: y + half,
            };
            rounded(dc, &dot, ink, ink, half * 2);
        }
    }
    gdi::SelectObject(dc, old_font);
}

/// The face of the new-tab button.
pub(super) unsafe fn draw_plus(state: &UiState, item: &controls::DRAWITEMSTRUCT) {
    let theme = Theme::by_name(state.theme_name);
    let (dc, rect) = (item.hDC, item.rcItem);
    fill(dc, &rect, theme.background());
    let pressed = item.itemState & controls::ODS_SELECTED != 0;
    if pressed || item.itemState & controls::ODS_FOCUS != 0 {
        let face = RECT {
            left: rect.left + 3,
            top: rect.top + 4,
            right: rect.right - 3,
            bottom: rect.bottom - 4,
        };
        let edge = theme.color(if pressed { "border" } else { "focusRing" });
        rounded(
            dc,
            &face,
            theme.color("surface"),
            edge,
            scale(item.hwndItem, 8),
        );
    }
    let old_font = gdi::SelectObject(dc, super::ui_font() as gdi::HFONT);
    gdi::SetBkMode(dc, gdi::TRANSPARENT as i32);
    text(dc, "+", rect, theme.foreground(), gdi::DT_CENTER);
    gdi::SelectObject(dc, old_font);
}

/// What the tab control asks or says to the main window.
pub(super) unsafe fn notify(hwnd: HWND, state: &mut UiState, lparam: LPARAM) {
    let header = &*(lparam as *const controls::NMHDR);
    let control = state.strip.control;
    if header.hwndFrom == control && header.code == controls::TCN_SELCHANGE {
        // Chosen through the control itself, as a screen reader does.
        let index = ui::SendMessageW(control, controls::TCM_GETCURSEL, 0, 0);
        if let Some(id) = usize::try_from(index).ok().and_then(|i| id_at(state, i)) {
            state.strip.front = None;
            switch(hwnd, state, |app| {
                let _ = app.activate_tab(id);
            });
        }
    } else if header.code == controls::TTN_GETDISPINFOW
        && header.hwndFrom == ui::SendMessageW(control, controls::TCM_GETTOOLTIPS, 0, 0) as HWND
    {
        let asked = &mut *(lparam as *mut controls::NMTTDISPINFOW);
        if let Some(tab) = (&*state.app).tabs().get(header.idFrom) {
            state.strip.tip = wide(&tab_strip::tooltip(tab.path.as_deref(), &tab.title));
            asked.lpszText = state.strip.tip.as_mut_ptr();
        }
    }
}
