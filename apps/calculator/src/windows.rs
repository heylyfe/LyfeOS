#![allow(unsafe_code)]

use daily_core::calculator_session::{CalculatorSession, SessionMode};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::Metrics;
use std::mem::size_of;
use std::ptr::{copy_nonoverlapping, null};
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::DataExchange as data_exchange;
use windows_sys::Win32::System::Memory as memory;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const IDC_MODE: i32 = 100;
const IDC_DISPLAY: i32 = 101;
const IDC_MEMORY: i32 = 102;
const IDC_HISTORY: i32 = 103;
const IDC_HISTORY_LABEL: i32 = 104;
const IDC_MINI: i32 = 105;
const IDC_COPY: i32 = 106;
const IDC_BASE: i32 = 107;
const IDC_KEY_BASE: i32 = 1000;
const COPY_HOTKEY_ID: i32 = 1;
const CF_UNICODETEXT: u32 = 13;
const GWLP_USERDATA: i32 = -21;

#[derive(Clone, Copy)]
enum Action {
    Key(&'static str),
    Clear,
    Backspace,
    Sign,
    Equals,
    MemoryAdd,
    MemorySubtract,
    MemoryRecall,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Standard,
    Scientific,
    Programmer,
}

#[derive(Clone, Copy)]
struct ButtonDef {
    text: &'static str,
    action: Action,
    group: Group,
}

const fn key(text: &'static str, value: &'static str) -> ButtonDef {
    ButtonDef {
        text,
        action: Action::Key(value),
        group: Group::Standard,
    }
}

const fn action(text: &'static str, action: Action) -> ButtonDef {
    ButtonDef {
        text,
        action,
        group: Group::Standard,
    }
}

const fn scientific(text: &'static str, value: &'static str) -> ButtonDef {
    ButtonDef {
        text,
        action: Action::Key(value),
        group: Group::Scientific,
    }
}

const fn programmer(text: &'static str, value: &'static str) -> ButtonDef {
    ButtonDef {
        text,
        action: Action::Key(value),
        group: Group::Programmer,
    }
}

const STANDARD: [ButtonDef; 25] = [
    action("C", Action::Clear),
    action("Back", Action::Backspace),
    key("(", "("),
    key(")", ")"),
    key("%", "%"),
    key("7", "7"),
    key("8", "8"),
    key("9", "9"),
    key("/", "/"),
    action("M+", Action::MemoryAdd),
    key("4", "4"),
    key("5", "5"),
    key("6", "6"),
    key("x", "*"),
    action("M-", Action::MemorySubtract),
    key("1", "1"),
    key("2", "2"),
    key("3", "3"),
    key("-", "-"),
    action("MR", Action::MemoryRecall),
    key("0", "0"),
    key(".", "."),
    action("+/-", Action::Sign),
    key("+", "+"),
    action("=", Action::Equals),
];

const SCIENTIFIC: [ButtonDef; 10] = [
    scientific("sin", "sin("),
    scientific("cos", "cos("),
    scientific("tan", "tan("),
    scientific("sqrt", "sqrt("),
    scientific("^", "^"),
    scientific("pi", "pi"),
    scientific("e", "e"),
    scientific("ln", "ln("),
    scientific("exp", "exp("),
    scientific("abs", "abs("),
];

const PROGRAMMER: [ButtonDef; 12] = [
    programmer("A", "A"),
    programmer("B", "B"),
    programmer("C", "C"),
    programmer("D", "D"),
    programmer("E", "E"),
    programmer("F", "F"),
    programmer("AND", "&"),
    programmer("OR", "|"),
    programmer("XOR", "^"),
    programmer("NOT", "~"),
    programmer("<<", "<<"),
    programmer(">>", ">>"),
];

struct Button {
    hwnd: foundation::HWND,
    definition: ButtonDef,
}

struct State {
    session: CalculatorSession,
    display: foundation::HWND,
    memory: foundation::HWND,
    mode: foundation::HWND,
    mini_button: foundation::HWND,
    copy_button: foundation::HWND,
    base_button: foundation::HWND,
    history: foundation::HWND,
    history_label: foundation::HWND,
    buttons: Vec<Button>,
    brushes: Brushes,
    body_font: gdi::HFONT,
    display_font: gdi::HFONT,
    updating: bool,
    mini: bool,
    mode_before_mini: SessionMode,
    error: Option<String>,
}

impl State {
    fn create(hwnd: foundation::HWND) -> Option<Box<Self>> {
        let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
        let metrics = Metrics::standard();
        let body_font = win32::create_font(dpi, metrics.font_body, false);
        let display_font = win32::create_font(dpi, 28, true);
        if body_font.is_null() || display_font.is_null() {
            unsafe {
                gdi::DeleteObject(body_font);
                gdi::DeleteObject(display_font);
            }
            return None;
        }
        let mut state = Box::new(Self {
            session: CalculatorSession::default(),
            display: win32::static_control(hwnd, IDC_DISPLAY, "0", 0, 0, 1, 1),
            memory: win32::static_control(hwnd, IDC_MEMORY, "", 0, 0, 1, 1),
            mode: win32::button(hwnd, IDC_MODE, "Standard", 0, 0, 1, 1),
            mini_button: win32::button(hwnd, IDC_MINI, "Mini", 0, 0, 1, 1),
            copy_button: win32::button(hwnd, IDC_COPY, "Copy", 0, 0, 1, 1),
            base_button: win32::button(hwnd, IDC_BASE, "Hex", 0, 0, 1, 1),
            history: win32::listbox(hwnd, IDC_HISTORY, 0, 0, 1, 1),
            history_label: win32::static_control(hwnd, IDC_HISTORY_LABEL, "History", 0, 0, 1, 1),
            buttons: Vec::new(),
            brushes: Brushes::new(),
            body_font,
            display_font,
            updating: false,
            mini: false,
            mode_before_mini: SessionMode::Standard,
            error: None,
        });
        if state.display.is_null()
            || state.memory.is_null()
            || state.mode.is_null()
            || state.mini_button.is_null()
            || state.copy_button.is_null()
            || state.base_button.is_null()
            || state.history.is_null()
            || state.history_label.is_null()
        {
            return None;
        }
        for (index, definition) in STANDARD
            .iter()
            .chain(SCIENTIFIC.iter())
            .chain(PROGRAMMER.iter())
            .copied()
            .enumerate()
        {
            let button = win32::button(
                hwnd,
                IDC_KEY_BASE + index as i32,
                definition.text,
                0,
                0,
                1,
                1,
            );
            if button.is_null() {
                return None;
            }
            state.buttons.push(Button {
                hwnd: button,
                definition,
            });
        }
        for control in [
            state.display,
            state.memory,
            state.mode,
            state.mini_button,
            state.copy_button,
            state.base_button,
            state.history,
            state.history_label,
        ] {
            win32::set_font(control, state.body_font);
        }
        win32::set_font(state.display, state.display_font);
        for button in &state.buttons {
            win32::set_font(button.hwnd, state.body_font);
        }
        state.refresh(hwnd);
        Some(state)
    }

    fn refresh(&mut self, hwnd: foundation::HWND) {
        self.updating = true;
        let expression = if self.session.expression().is_empty() {
            "0"
        } else {
            self.session.expression()
        };
        win32::set_text(self.display, expression);
        let mode = self.session.mode();
        win32::set_text(self.mode, mode.as_str());
        let base = match mode {
            SessionMode::Scientific if self.session.degrees() => "Deg",
            SessionMode::Scientific => "Rad",
            _ => self.session.base().as_str(),
        };
        win32::set_text(self.base_button, base);
        win32::set_text(self.mini_button, if self.mini { "Full" } else { "Mini" });
        let mut status = format!("M = {} · {}", self.session.memory(), mode.as_str());
        if let Some(error) = &self.error {
            status.push_str(" · ");
            status.push_str(error);
        }
        win32::set_text(self.memory, &status);
        unsafe {
            ui::SendMessageW(self.history, ui::LB_RESETCONTENT, 0, 0);
            for entry in self.session.history() {
                let text = win32::wide(&format!("{} = {}", entry.expression, entry.result));
                ui::SendMessageW(self.history, ui::LB_ADDSTRING, 0, text.as_ptr() as isize);
            }
            let group = match mode {
                SessionMode::Standard => Group::Standard,
                SessionMode::Scientific => Group::Scientific,
                SessionMode::Programmer => Group::Programmer,
            };
            for button in &self.buttons {
                ui::ShowWindow(
                    button.hwnd,
                    if matches!(button.definition.group, Group::Standard)
                        || button.definition.group == group
                    {
                        ui::SW_SHOW
                    } else {
                        ui::SW_HIDE
                    },
                );
            }
            for (control, visible) in [
                (self.history, !self.mini),
                (self.history_label, !self.mini),
                (self.base_button, mode != SessionMode::Standard),
            ] {
                ui::ShowWindow(control, if visible { ui::SW_SHOW } else { ui::SW_HIDE });
            }
        }
        self.updating = false;
        layout(hwnd, self);
    }

    fn push_text(&mut self, hwnd: foundation::HWND, value: &str) {
        self.error = None;
        if let Err(error) = self.session.push(value) {
            self.error = Some(error.to_string());
        }
        self.refresh(hwnd);
        win32::focus(hwnd);
    }

    fn run_action(&mut self, hwnd: foundation::HWND, action: Action) {
        if let Action::Key(value) = action {
            self.push_text(hwnd, value);
            return;
        }
        self.error = None;
        let result = match action {
            Action::Key(_) => unreachable!(),
            Action::Clear => {
                self.session.clear();
                Ok(())
            }
            Action::Backspace => {
                self.session.backspace();
                Ok(())
            }
            Action::Sign => {
                self.session.toggle_sign();
                Ok(())
            }
            Action::Equals => self
                .session
                .evaluate()
                .map(|_| ())
                .map_err(|error| error.to_string()),
            Action::MemoryAdd => self
                .session
                .memory_add(false)
                .map(|_| ())
                .map_err(|error| error.to_string()),
            Action::MemorySubtract => self
                .session
                .memory_add(true)
                .map(|_| ())
                .map_err(|error| error.to_string()),
            Action::MemoryRecall => self
                .session
                .memory_recall()
                .map_err(|error| error.to_string()),
        };
        if let Err(error) = result {
            self.error = Some(error);
        }
        self.refresh(hwnd);
        win32::focus(hwnd);
    }

    fn toggle_mode(&mut self, hwnd: foundation::HWND) {
        if self.mini {
            return;
        }
        self.session.toggle_mode();
        self.error = None;
        resize_window(hwnd, self);
        self.refresh(hwnd);
        win32::invalidate_tree(hwnd);
        win32::focus(hwnd);
    }

    fn cycle_base(&mut self, hwnd: foundation::HWND) {
        if self.session.mode() == SessionMode::Scientific {
            self.session.set_degrees(!self.session.degrees());
        } else {
            self.session.cycle_base();
        }
        self.error = None;
        self.refresh(hwnd);
        win32::focus(hwnd);
    }

    fn toggle_mini(&mut self, hwnd: foundation::HWND) {
        if self.mini {
            self.mini = false;
            self.session.set_mode(self.mode_before_mini);
        } else {
            self.mode_before_mini = self.session.mode();
            self.mini = true;
            self.session.set_mode(SessionMode::Standard);
        }
        self.error = None;
        resize_window(hwnd, self);
        self.refresh(hwnd);
        win32::focus(hwnd);
    }

    fn copy_result(&mut self, hwnd: foundation::HWND) {
        let result = self.session.last_result().map(str::to_owned);
        match result {
            Some(value) => match copy_text(hwnd, &value) {
                Ok(()) => {
                    self.error = None;
                    win32::set_text(self.memory, &format!("Copied {value}"));
                }
                Err(error) => {
                    self.error = Some(error);
                    self.refresh(hwnd);
                }
            },
            None => {
                self.error = Some("No result to copy yet".into());
                self.refresh(hwnd);
            }
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.body_font);
            gdi::DeleteObject(self.display_font);
        }
    }
}

pub fn run() -> Result<(), String> {
    let class = AppClass::register(
        "LyfeOS.Calculator.Window",
        IconKind::Calculator,
        Some(window_proc),
    )?;
    let hwnd = class.create("Calculator", 420, 820, null())?;
    unsafe {
        if input::RegisterHotKey(
            hwnd,
            COPY_HOTKEY_ID,
            input::MOD_CONTROL | input::MOD_ALT | input::MOD_NOREPEAT,
            0x43,
        ) == 0
        {
            win32::show_error(
                hwnd,
                "Ctrl+Alt+C is unavailable. Use the Copy button; no other app's hotkey was changed.",
            );
        }
    }
    win32::message_loop()
}

fn resize_window(hwnd: foundation::HWND, state: &State) {
    let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
    let (width, height) = if state.mini {
        (320, 560)
    } else if state.session.mode() == SessionMode::Programmer {
        (420, 1000)
    } else {
        (420, 820)
    };
    unsafe {
        ui::SetWindowPos(
            hwnd,
            if state.mini {
                ui::HWND_TOPMOST
            } else {
                ui::HWND_NOTOPMOST
            },
            0,
            0,
            Metrics::scale(width, dpi),
            Metrics::scale(height, dpi),
            ui::SWP_NOMOVE | ui::SWP_SHOWWINDOW,
        );
    }
}

fn layout(hwnd: foundation::HWND, state: &State) {
    let mut client = foundation::RECT::default();
    unsafe {
        if ui::GetClientRect(hwnd, &mut client) == 0 {
            return;
        }
    }
    let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
    let scale = |value| Metrics::scale(value, dpi);
    let padding = scale(Metrics::standard().window_padding);
    let gap = scale(Metrics::standard().gap);
    let width = (client.right - client.left).max(scale(320));
    let content = width - 2 * padding;
    let column = (content - 4 * gap) / 5;
    let key_height = scale(52).max(scale(48));
    let display_height = scale(56);
    let mode_height = scale(48);
    let mode_y = padding + display_height + gap;
    let mode_width = scale(if state.mini { 88 } else { 118 });
    let base_width = scale(72);
    let mini_width = scale(64);
    let copy_width = scale(88);
    unsafe {
        ui::MoveWindow(state.display, padding, padding, content, display_height, 1);
        let mut x = padding;
        ui::MoveWindow(state.mode, x, mode_y, mode_width, mode_height, 1);
        x += mode_width + gap;
        if state.session.mode() != SessionMode::Standard {
            ui::MoveWindow(state.base_button, x, mode_y, base_width, mode_height, 1);
            x += base_width + gap;
        }
        ui::MoveWindow(state.mini_button, x, mode_y, mini_width, mode_height, 1);
        x += mini_width + gap;
        ui::MoveWindow(state.copy_button, x, mode_y, copy_width, mode_height, 1);
        let memory_y = mode_y + mode_height + gap / 2;
        ui::MoveWindow(state.memory, padding, memory_y, content, scale(24), 1);
    }
    let grid_y = mode_y + mode_height + gap / 2 + scale(24) + gap;
    for (index, button) in state.buttons.iter().enumerate() {
        let (row, column_index) = match button.definition.group {
            Group::Standard => (index / 5, index % 5),
            Group::Scientific => {
                let index = index - STANDARD.len();
                (5 + index / 5, index % 5)
            }
            Group::Programmer => {
                let index = index - STANDARD.len() - SCIENTIFIC.len();
                (5 + index / 5, index % 5)
            }
        };
        let x = padding + column_index as i32 * (column + gap);
        let y = grid_y + row as i32 * (key_height + gap);
        unsafe {
            ui::MoveWindow(button.hwnd, x, y, column, key_height, 1);
        }
    }
    let rows = match state.session.mode() {
        SessionMode::Standard => 5,
        SessionMode::Scientific => 7,
        SessionMode::Programmer => 8,
    };
    let history_label_y = grid_y + rows * (key_height + gap);
    unsafe {
        ui::MoveWindow(
            state.history_label,
            padding,
            history_label_y,
            content,
            scale(24),
            1,
        );
        let list_y = history_label_y + scale(24) + gap / 2;
        let list_height = (client.bottom - list_y - padding).max(scale(96));
        ui::MoveWindow(state.history, padding, list_y, content, list_height, 1);
    }
}

fn copy_text(hwnd: foundation::HWND, value: &str) -> Result<(), String> {
    let wide = win32::wide(value);
    unsafe {
        let handle = memory::GlobalAlloc(memory::GMEM_MOVEABLE, wide.len() * size_of::<u16>());
        if handle.is_null() {
            return Err("could not allocate clipboard text".into());
        }
        let destination = memory::GlobalLock(handle);
        if destination.is_null() {
            foundation::GlobalFree(handle);
            return Err("could not lock clipboard text".into());
        }
        copy_nonoverlapping(wide.as_ptr(), destination as *mut u16, wide.len());
        memory::GlobalUnlock(handle);
        if data_exchange::OpenClipboard(hwnd) == 0 {
            foundation::GlobalFree(handle);
            return Err("clipboard is busy; try Copy again".into());
        }
        let result = (|| {
            if data_exchange::EmptyClipboard() == 0 {
                return Err("could not clear the clipboard".into());
            }
            if data_exchange::SetClipboardData(CF_UNICODETEXT, handle).is_null() {
                return Err("could not set clipboard text".into());
            }
            Ok(())
        })();
        data_exchange::CloseClipboard();
        if result.is_err() {
            foundation::GlobalFree(handle);
        }
        result
    }
}

unsafe fn state_of<'a>(hwnd: foundation::HWND) -> Option<&'a mut State> {
    let pointer = ui::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    pointer.as_mut()
}

unsafe extern "system" fn window_proc(
    hwnd: foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        ui::WM_NCCREATE => {
            let Some(state) = State::create(hwnd) else {
                return 0;
            };
            ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            1
        }
        ui::WM_SIZE => {
            if let Some(state) = state_of(hwnd) {
                layout(hwnd, state);
            }
            0
        }
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            let dpi = hidpi::GetDpiForWindow(hwnd).max(96);
            let (width, height) = match state_of(hwnd) {
                Some(state) if state.mini => (320, 560),
                Some(state) if state.session.mode() == SessionMode::Programmer => (420, 1000),
                _ => (420, 820),
            };
            info.ptMinTrackSize.x = Metrics::scale(width, dpi);
            info.ptMinTrackSize.y = Metrics::scale(height, dpi);
            0
        }
        ui::WM_COMMAND => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let id = (wparam & 0xffff) as i32;
            let notification = (wparam >> 16) as u32;
            // IsDialogMessageW turns Enter and Esc into these.
            if id == ui::IDOK {
                state.run_action(hwnd, Action::Equals);
            } else if id == ui::IDCANCEL {
                state.run_action(hwnd, Action::Clear);
            } else if id == IDC_MODE {
                state.toggle_mode(hwnd);
            } else if id == IDC_MINI {
                state.toggle_mini(hwnd);
            } else if id == IDC_COPY {
                state.copy_result(hwnd);
            } else if id == IDC_BASE {
                state.cycle_base(hwnd);
            } else if id == IDC_HISTORY && notification == ui::LBN_SELCHANGE {
                if !state.updating {
                    let index = ui::SendMessageW(state.history, ui::LB_GETCURSEL, 0, 0);
                    if index >= 0 {
                        state.error = None;
                        if let Err(error) = state.session.recall(index as usize) {
                            state.error = Some(error.to_string());
                        }
                        win32::set_text(state.display, state.session.expression());
                    }
                }
            } else if let Some(action) = state
                .buttons
                .iter()
                .enumerate()
                .find(|(index, _)| IDC_KEY_BASE + *index as i32 == id)
                .map(|(_, button)| button.definition.action)
            {
                state.run_action(hwnd, action);
            }
            0
        }
        ui::WM_HOTKEY if wparam == COPY_HOTKEY_ID as usize => {
            if let Some(state) = state_of(hwnd) {
                state.copy_result(hwnd);
            }
            0
        }
        ui::WM_CHAR => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let character = char::from_u32(wparam as u32);
            match character {
                Some('\r' | '=') => state.run_action(hwnd, Action::Equals),
                Some('\u{08}') => state.run_action(hwnd, Action::Backspace),
                Some('\u{1b}') => state.run_action(hwnd, Action::Clear),
                Some(character) if character.is_ascii() && !character.is_control() => {
                    let mut text = [0u8; 4];
                    let value = character.encode_utf8(&mut text);
                    state.push_text(hwnd, value);
                }
                _ => {}
            }
            0
        }
        ui::WM_KEYDOWN => {
            if wparam == input::VK_DELETE as usize {
                if let Some(state) = state_of(hwnd) {
                    state.run_action(hwnd, Action::Clear);
                }
                0
            } else if wparam == input::VK_F2 as usize {
                if let Some(state) = state_of(hwnd) {
                    state.toggle_mode(hwnd);
                }
                0
            } else if wparam == 0x43 && input::GetKeyState(input::VK_CONTROL as i32) < 0 {
                if let Some(state) = state_of(hwnd) {
                    state.copy_result(hwnd);
                }
                0
            } else {
                ui::DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        ui::WM_DRAWITEM => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            let primary = state.buttons.iter().enumerate().any(|(index, button)| {
                IDC_KEY_BASE + index as i32 == item.CtlID as i32
                    && matches!(button.definition.action, Action::Equals)
            });
            win32::draw_button(
                item,
                &state.brushes,
                hidpi::GetDpiForWindow(hwnd),
                primary,
                item.CtlID as i32 == IDC_MODE,
            );
            1
        }
        ui::WM_CTLCOLORSTATIC => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let raised = lparam as foundation::HWND == state.display
                || lparam as foundation::HWND == state.memory;
            win32::static_colors(&state.brushes, wparam as gdi::HDC, raised, false) as isize
        }
        ui::WM_CTLCOLORLISTBOX => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            win32::static_colors(&state.brushes, wparam as gdi::HDC, true, false) as isize
        }
        ui::WM_ERASEBKGND => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            win32::erase_background(hwnd, wparam as gdi::HDC, &state.brushes) as isize
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => {
            if let Some(state) = state_of(hwnd) {
                state.brushes.refresh();
                win32::invalidate_tree(hwnd);
            }
            0
        }
        ui::WM_DESTROY => {
            input::UnregisterHotKey(hwnd, COPY_HOTKEY_ID);
            ui::PostQuitMessage(0);
            0
        }
        ui::WM_NCDESTROY => {
            let pointer = ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut State;
            if !pointer.is_null() {
                drop(Box::from_raw(pointer));
            }
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
