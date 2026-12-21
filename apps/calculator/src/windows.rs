#![allow(unsafe_code)]

use daily_core::calculator::Mode;
use daily_core::calculator_session::CalculatorSession;
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::Metrics;
use std::ptr::null;
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const IDC_MODE: i32 = 100;
const IDC_DISPLAY: i32 = 101;
const IDC_MEMORY: i32 = 102;
const IDC_HISTORY: i32 = 103;
const IDC_HISTORY_LABEL: i32 = 104;
const IDC_KEY_BASE: i32 = 1000;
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

#[derive(Clone, Copy)]
struct ButtonDef {
    text: &'static str,
    action: Action,
    scientific: bool,
}

const fn key(text: &'static str, value: &'static str) -> ButtonDef {
    ButtonDef {
        text,
        action: Action::Key(value),
        scientific: false,
    }
}

const fn action(text: &'static str, action: Action) -> ButtonDef {
    ButtonDef {
        text,
        action,
        scientific: false,
    }
}

const fn scientific(text: &'static str, value: &'static str) -> ButtonDef {
    ButtonDef {
        text,
        action: Action::Key(value),
        scientific: true,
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

struct Button {
    hwnd: foundation::HWND,
    definition: ButtonDef,
}

struct State {
    session: CalculatorSession,
    display: foundation::HWND,
    memory: foundation::HWND,
    mode: foundation::HWND,
    history: foundation::HWND,
    history_label: foundation::HWND,
    buttons: Vec<Button>,
    brushes: Brushes,
    body_font: gdi::HFONT,
    display_font: gdi::HFONT,
    updating: bool,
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
            history: win32::listbox(hwnd, IDC_HISTORY, 0, 0, 1, 1),
            history_label: win32::static_control(hwnd, IDC_HISTORY_LABEL, "History", 0, 0, 1, 1),
            buttons: Vec::new(),
            brushes: Brushes::new(),
            body_font,
            display_font,
            updating: false,
            error: None,
        });
        if state.display.is_null()
            || state.memory.is_null()
            || state.mode.is_null()
            || state.history.is_null()
            || state.history_label.is_null()
        {
            return None;
        }
        for (index, definition) in STANDARD
            .iter()
            .chain(SCIENTIFIC.iter())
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
        let mode = match self.session.mode() {
            Mode::Standard => "Standard",
            Mode::Scientific => "Scientific",
        };
        win32::set_text(self.mode, mode);
        let mut status = format!("M = {} · {mode}", self.session.memory());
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
        }
        let scientific = self.session.mode() == Mode::Scientific;
        for button in &self.buttons {
            unsafe {
                ui::ShowWindow(
                    button.hwnd,
                    if scientific || !button.definition.scientific {
                        ui::SW_SHOW
                    } else {
                        ui::SW_HIDE
                    },
                );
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
            Action::MemoryRecall => {
                self.session.memory_recall();
                Ok(())
            }
        };
        if let Err(error) = result {
            self.error = Some(error);
        }
        self.refresh(hwnd);
        win32::focus(hwnd);
    }

    fn toggle_mode(&mut self, hwnd: foundation::HWND) {
        self.session.toggle_mode();
        self.error = None;
        self.refresh(hwnd);
        win32::focus(hwnd);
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
    class.create("Calculator", 420, 820, null())?;
    win32::message_loop()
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
    let column = (width - 2 * padding - 4 * gap) / 5;
    let key_height = scale(52).max(scale(48));
    let display_height = scale(56);
    let mode_height = scale(48).max(scale(48));
    unsafe {
        ui::MoveWindow(
            state.display,
            padding,
            padding,
            width - 2 * padding,
            display_height,
            1,
        );
        let mode_y = padding + display_height + gap;
        let mode_width = scale(140);
        ui::MoveWindow(state.mode, padding, mode_y, mode_width, mode_height, 1);
        ui::MoveWindow(
            state.memory,
            padding + mode_width + gap,
            mode_y,
            width - 2 * padding - mode_width - gap,
            mode_height,
            1,
        );
    }
    let grid_y = padding + display_height + gap + mode_height + gap;
    for (index, button) in state.buttons.iter().enumerate() {
        let scientific_index = index.saturating_sub(STANDARD.len());
        let (row, column_index) = if index < STANDARD.len() {
            (index / 5, index % 5)
        } else {
            (
                STANDARD.len() / 5 + scientific_index / 5,
                scientific_index % 5,
            )
        };
        let x = padding + column_index as i32 * (column + gap);
        let y = grid_y + row as i32 * (key_height + gap);
        unsafe {
            ui::MoveWindow(button.hwnd, x, y, column, key_height, 1);
        }
    }
    let rows = if state.session.mode() == Mode::Scientific {
        7
    } else {
        5
    };
    let history_label_y = grid_y + rows * (key_height + gap);
    unsafe {
        ui::MoveWindow(
            state.history_label,
            padding,
            history_label_y,
            width - 2 * padding,
            scale(24),
            1,
        );
        let list_y = history_label_y + scale(24) + gap / 2;
        let list_height = (client.bottom - list_y - padding).max(scale(96));
        ui::MoveWindow(
            state.history,
            padding,
            list_y,
            width - 2 * padding,
            list_height,
            1,
        );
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
            info.ptMinTrackSize.x = Metrics::scale(420, dpi);
            info.ptMinTrackSize.y = Metrics::scale(820, dpi);
            0
        }
        ui::WM_COMMAND => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let id = (wparam & 0xffff) as i32;
            let notification = (wparam >> 16) as u32;
            if id == IDC_MODE {
                state.toggle_mode(hwnd);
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
                gdi::InvalidateRect(hwnd, null(), 1);
                for control in [state.display, state.memory, state.mode, state.history] {
                    gdi::InvalidateRect(control, null(), 1);
                }
                for button in &state.buttons {
                    gdi::InvalidateRect(button.hwnd, null(), 1);
                }
            }
            0
        }
        ui::WM_DESTROY => {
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
