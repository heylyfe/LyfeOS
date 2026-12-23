//! The sums page: notes on the left, the answer to each line on the right.

use crate::windows::copy_text;
use daily_core::app::Config;
use daily_core::sheet;
use design_tokens::ui::win32::canvas::{self, Canvas, LEFT, RIGHT};
use design_tokens::ui::win32::smooth::inset;
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::{colorref, Metrics};
use std::cell::Cell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Shell as shell;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const CLASS_NAME: &str = "LyfeOS.Calculator.Page";
const IDC_PAGE: i32 = 100;
const SAVE: usize = 1;
const GWLP_USERDATA: i32 = -21;
const EDGE: i32 = 16;
const ANSWERS: i32 = 190;
/// The page a first visit starts with.
const EXAMPLE: &str = "# Example: change anything\r\nrent = 850\r\nFood: 320 + 45\r\nPower: 60.50\r\ntotal\r\n\r\nrent + 10%\r\n5 km in mi\r\n";

thread_local! {
    static OPEN: Cell<HWND> = const { Cell::new(null_mut()) };
}

struct State {
    page: HWND,
    answers: Vec<Option<String>>,
    /// The first line in view when the answers were last painted.
    top: isize,
    notice: Option<(String, bool)>,
    unsaved: bool,
    /// The file could not be read, so nothing is written over it.
    locked: bool,
    alone: bool,
    dpi: u32,
    text: gdi::HFONT,
    small: gdi::HFONT,
    brushes: Brushes,
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.text);
            gdi::DeleteObject(self.small);
        }
    }
}

/// Opens the page, or brings it forward. `alone`: closing it ends the app.
/// `false` when another Calculator has it open: two would save over each other.
pub fn open(alone: bool) -> Result<bool, String> {
    let class = win32::wide(CLASS_NAME);
    let old = unsafe { ui::FindWindowW(class.as_ptr(), null()) };
    if !old.is_null() {
        unsafe {
            ui::ShowWindow(old, ui::SW_RESTORE);
            ui::SetForegroundWindow(old);
        }
        return Ok(old == OPEN.get());
    }
    thread_local! {
        static CLASS: Result<AppClass, String> = AppClass::register(
            CLASS_NAME,
            IconKind::Calculator,
            Some(window_proc),
        );
    }
    let hwnd = CLASS.with(|class| match class {
        Ok(class) => class.create("Sums page", 620, 560, null()),
        Err(error) => Err(error.clone()),
    })?;
    OPEN.set(hwnd);
    unsafe {
        if let Some(state) = state_of(hwnd) {
            state.alone = alone;
            state.load();
            state.refresh_theme(hwnd);
            state.arrange(hwnd);
            win32::focus(state.page);
        }
    }
    Ok(true)
}

fn font(dpi: u32, size: i32) -> gdi::HFONT {
    win32::create_font(dpi, size, false)
}

impl State {
    fn create(hwnd: HWND) -> Option<Box<Self>> {
        let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
        // No scroll bar: Windows does not tell the window about every move of it.
        let style = ui::ES_MULTILINE | ui::ES_AUTOVSCROLL | ui::ES_AUTOHSCROLL | ui::ES_WANTRETURN;
        let style = ui::WS_CHILD | ui::WS_VISIBLE | ui::WS_TABSTOP | style as u32;
        let page = win32::control(hwnd, IDC_PAGE, "Edit", "", style, 0, 0, 1, 1);
        if page.is_null() {
            return None;
        }
        unsafe {
            shell::SetWindowSubclass(page, Some(page_proc), 0, 0);
            let limit = sheet::MAX_SHEET_BYTES / 4;
            ui::SendMessageW(page, controls::EM_SETLIMITTEXT, limit, 0);
        }
        let state = Box::new(Self {
            page,
            answers: Vec::new(),
            top: 0,
            notice: None,
            unsaved: false,
            locked: false,
            alone: false,
            dpi,
            text: font(dpi, 18),
            small: font(dpi, Metrics::standard().font_small),
            brushes: Brushes::new(),
        });
        win32::set_font(page, state.text);
        Some(state)
    }

    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    fn load(&mut self) {
        let text = match sheet::load(&Config::for_user().sheet_path()) {
            Ok(Some(text)) => text.lines().collect::<Vec<_>>().join("\r\n"),
            Ok(None) => EXAMPLE.into(),
            Err(error) => {
                self.locked = true;
                self.notice = Some((format!("Not saving: {error}"), true));
                String::new()
            }
        };
        win32::set_text(self.page, &text);
        self.answers = sheet::answers(&text);
        self.unsaved = false;
    }

    fn save(&mut self) {
        if self.locked || !self.unsaved {
            return;
        }
        let text = win32::window_text(self.page);
        self.notice = match sheet::save(&Config::for_user().sheet_path(), &text) {
            Ok(()) => {
                self.unsaved = false;
                None
            }
            Err(error) => Some((format!("Not saved: {error}"), true)),
        };
    }

    fn card(&self, hwnd: HWND) -> RECT {
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(hwnd, &mut client);
        }
        let mut card = inset(client, self.px(EDGE));
        card.bottom -= self.px(20);
        card
    }

    /// Where the page ends and the answers start.
    fn fold(&self, card: RECT) -> i32 {
        card.right - self.px(ANSWERS).min((card.right - card.left) / 2)
    }

    fn arrange(&self, hwnd: HWND) {
        let card = self.card(hwnd);
        let (left, top) = (card.left + self.px(16), card.top + self.px(14));
        let width = (self.fold(card) - self.px(12) - left).max(1);
        let height = (card.bottom - self.px(14) - top).max(1);
        unsafe {
            ui::MoveWindow(self.page, left, top, width, height, 1);
        }
        redraw(hwnd);
    }

    fn ask(&self, message: u32, wparam: usize) -> isize {
        unsafe { ui::SendMessageW(self.page, message, wparam, 0) }
    }

    /// The answers in view, each beside its own line.
    fn beside(&self, hwnd: HWND) -> Vec<(usize, RECT)> {
        let card = self.card(hwnd);
        let fold = self.fold(card);
        let first = self.ask(controls::EM_GETFIRSTVISIBLELINE, 0).max(0) as usize;
        let mut metrics = gdi::TEXTMETRICW::default();
        let mut inner = RECT::default();
        unsafe {
            let hdc = gdi::GetDC(hwnd);
            let old = gdi::SelectObject(hdc, self.text);
            gdi::GetTextMetricsW(hdc, &mut metrics);
            gdi::SelectObject(hdc, old);
            gdi::ReleaseDC(hwnd, hdc);
            let place: *mut RECT = &mut inner;
            ui::SendMessageW(self.page, controls::EM_GETRECT, 0, place as isize);
            gdi::MapWindowPoints(self.page, hwnd, place.cast(), 2);
        }
        let height = metrics.tmHeight.max(1);
        let rows = (card.bottom - self.px(8) - inner.top) / height;
        (first..self.answers.len())
            .take(rows.max(0) as usize)
            .map(|line| {
                let top = inner.top + (line - first) as i32 * height;
                let place = RECT {
                    left: fold + self.px(12),
                    top,
                    right: card.right - self.px(16),
                    bottom: top + height,
                };
                (line, place)
            })
            .collect()
    }

    fn paint(&mut self, hwnd: HWND, canvas: &mut Canvas) {
        let theme = canvas.theme;
        canvas.fill(canvas.all, theme.background);
        let card = self.card(hwnd);
        let (radius, line) = (canvas.px(12), canvas.px(1));
        canvas.boxed(card, radius, line, theme.surface, theme.border);
        let fold = self.fold(card);
        let rule = RECT {
            left: fold,
            top: card.top + canvas.px(12),
            right: fold + line,
            bottom: card.bottom - canvas.px(12),
        };
        canvas.fill(rule, theme.border);
        self.top = self.ask(controls::EM_GETFIRSTVISIBLELINE, 0);
        for (line, place) in self.beside(hwnd) {
            if let Some(answer) = &self.answers[line] {
                canvas.text(answer, place, self.text, theme.accent, RIGHT);
            }
        }
        let below = RECT {
            left: card.left + canvas.px(4),
            top: card.bottom + canvas.px(6),
            right: card.right,
            bottom: card.bottom + canvas.px(28),
        };
        let help = "Name a value with =, write total, or 5 km in mi. Click an answer to copy it.";
        let (words, color) = match &self.notice {
            Some((words, true)) => (words.as_str(), theme.danger),
            Some((words, false)) => (words.as_str(), theme.accent),
            None => (help, theme.text_muted),
        };
        canvas.text(words, below, self.small, color, LEFT);
    }

    fn copy_at(&mut self, hwnd: HWND, x: i32, y: i32) {
        let hit = |place: &RECT| {
            (place.left..place.right).contains(&x) && (place.top..place.bottom).contains(&y)
        };
        let lines = self.beside(hwnd);
        let line = lines.iter().find(|(_, place)| hit(place));
        let Some(answer) = line.and_then(|(line, _)| self.answers[*line].clone()) else {
            return;
        };
        self.notice = Some(match copy_text(hwnd, &answer) {
            Ok(()) => (format!("Copied {answer}"), false),
            Err(error) => (error, true),
        });
        redraw(hwnd);
    }

    fn refresh_theme(&mut self, hwnd: HWND) {
        self.brushes.refresh();
        canvas::blend_title_bar(hwnd, &self.brushes.theme());
        win32::invalidate_tree(hwnd);
    }
}

fn redraw(hwnd: HWND) {
    unsafe {
        gdi::InvalidateRect(hwnd, null(), 0);
    }
}

/// Keeps the answers beside their lines when keys or the wheel move the page.
unsafe extern "system" fn page_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    let result = shell::DefSubclassProc(hwnd, message, wparam, lparam);
    if matches!(
        message,
        ui::WM_KEYDOWN | ui::WM_CHAR | ui::WM_MOUSEWHEEL | ui::WM_MOUSEMOVE | ui::WM_TIMER
    ) {
        let parent = ui::GetParent(hwnd);
        if let Some(state) = state_of(parent) {
            if state.top != state.ask(controls::EM_GETFIRSTVISIBLELINE, 0) {
                redraw(parent);
            }
        }
    }
    result
}

unsafe fn state_of<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == ui::WM_NCCREATE {
        let Some(state) = State::create(hwnd) else {
            return 0;
        };
        ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        return 1;
    }
    let Some(state) = state_of(hwnd) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_SIZE => state.arrange(hwnd),
        ui::WM_SETFOCUS => win32::focus(state.page),
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            info.ptMinTrackSize.x = state.px(420);
            info.ptMinTrackSize.y = state.px(260);
        }
        ui::WM_DPICHANGED => {
            state.dpi = (wparam & 0xffff) as u32;
            let old = [state.text, state.small];
            state.text = font(state.dpi, 18);
            state.small = font(state.dpi, Metrics::standard().font_small);
            win32::set_font(state.page, state.text);
            for font in old {
                gdi::DeleteObject(font);
            }
            let to = &*(lparam as *const RECT);
            let (width, height) = (to.right - to.left, to.bottom - to.top);
            let how = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
            ui::SetWindowPos(hwnd, null_mut(), to.left, to.top, width, height, how);
        }
        ui::WM_COMMAND => {
            if wparam == (IDC_PAGE as usize | (ui::EN_CHANGE as usize) << 16) {
                state.answers = sheet::answers(&win32::window_text(state.page));
                state.unsaved = true;
                if !state.locked {
                    state.notice = None;
                }
                // Starts again with every key, so it saves once the typing stops.
                ui::SetTimer(hwnd, SAVE, 800, None);
                redraw(hwnd);
            }
        }
        ui::WM_TIMER if wparam == SAVE => {
            ui::KillTimer(hwnd, SAVE);
            state.save();
            redraw(hwnd);
        }
        ui::WM_LBUTTONUP => {
            let at = |value: isize| i32::from(value as i16);
            state.copy_at(hwnd, at(lparam), at(lparam >> 16));
        }
        ui::WM_QUERYENDSESSION => {
            state.save();
            return 1;
        }
        ui::WM_CLOSE => {
            state.save();
            // A page that can't be saved stays, unless closed a second time.
            if state.unsaved && !state.locked {
                state.locked = true;
                redraw(hwnd);
                return 0;
            }
            ui::DestroyWindow(hwnd);
        }
        ui::WM_PAINT => {
            let mut paint = std::mem::zeroed();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            let mut client = RECT::default();
            ui::GetClientRect(hwnd, &mut client);
            let theme = state.brushes.theme();
            if let Some(mut canvas) = Canvas::new(client.right, client.bottom, theme, state.dpi) {
                state.paint(hwnd, &mut canvas);
                canvas.present(hdc, 0, 0);
            }
            gdi::EndPaint(hwnd, &paint);
        }
        ui::WM_ERASEBKGND => return 1,
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORSTATIC => {
            let theme = state.brushes.theme();
            let hdc = wparam as gdi::HDC;
            gdi::SetTextColor(hdc, colorref(theme.text));
            gdi::SetBkColor(hdc, colorref(theme.surface));
            gdi::SetDCBrushColor(hdc, colorref(theme.surface));
            return gdi::GetStockObject(gdi::DC_BRUSH) as isize;
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => state.refresh_theme(hwnd),
        ui::WM_DESTROY => {
            OPEN.set(null_mut());
            if state.alone {
                ui::PostQuitMessage(0);
            }
        }
        ui::WM_NCDESTROY => {
            let pointer = ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut State;
            drop(Box::from_raw(pointer));
            return ui::DefWindowProcW(hwnd, message, wparam, lparam);
        }
        _ => return ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
    0
}

/// Saves and closes the page before the calculator ends.
pub fn close() {
    let hwnd = OPEN.get();
    if !hwnd.is_null() {
        unsafe {
            if let Some(state) = state_of(hwnd) {
                state.save();
            }
            ui::DestroyWindow(hwnd);
        }
    }
}
