#![allow(unsafe_code)]

use daily_core::calculator::short_answer;
use daily_core::calculator_session::{CalculatorSession, SessionMode};
use design_tokens::ui::win32::canvas::{self, button_face, Canvas, Look, CENTER, LEFT, RIGHT};
use design_tokens::ui::win32::smooth::inset;
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::{colorref, Metrics};
use design_tokens::Rgb;
use hotkeys::Shortcut;
use std::mem::size_of;
use std::ptr::{copy_nonoverlapping, null, null_mut};
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Globalization as globalization;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::DataExchange as data_exchange;
use windows_sys::Win32::System::Memory as memory;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const MODES: [SessionMode; 3] = [
    SessionMode::Standard,
    SessionMode::Scientific,
    SessionMode::Programmer,
];
const IDC_MODE: i32 = 100;
const IDC_HISTORY: i32 = 103;
const IDC_MINI: i32 = 105;
const IDC_COPY: i32 = 106;
const IDC_BASE: i32 = 107;
const IDC_PAGE: i32 = 108;
const IDC_KEY: i32 = 1000;
const COPY_HOTKEY_ID: i32 = 1;
const CF_UNICODETEXT: u32 = 13;
const GWLP_USERDATA: i32 = -21;
const EDGE: i32 = 16;
/// The keypad's width beside the tape.
const PAD: i32 = 324;

#[derive(Clone, Copy, PartialEq, Eq)]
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

/// What is on the key, its name for a screen reader, and what it does.
type Key = (&'static str, &'static str, Action);

const fn key(text: &'static str, name: &'static str, value: &'static str) -> Key {
    (text, name, Action::Key(value))
}

/// Four to a row, with the signs at the right.
const PAD_KEYS: [Key; 20] = [
    ("C", "Clear", Action::Clear),
    key("(", "Open bracket", "("),
    key(")", "Close bracket", ")"),
    key("\u{f7}", "Divide", "/"),
    key("7", "7", "7"),
    key("8", "8", "8"),
    key("9", "9", "9"),
    key("\u{d7}", "Times", "*"),
    key("4", "4", "4"),
    key("5", "5", "5"),
    key("6", "6", "6"),
    key("\u{2212}", "Minus", "-"),
    key("1", "1", "1"),
    key("2", "2", "2"),
    key("3", "3", "3"),
    key("+", "Plus", "+"),
    ("\u{b1}", "Change sign", Action::Sign),
    key("0", "0", "0"),
    key(".", "Point", "."),
    ("=", "Equals", Action::Equals),
];

const SMALL_KEYS: [Key; 5] = [
    ("MR", "Memory recall", Action::MemoryRecall),
    ("M\u{2212}", "Memory minus", Action::MemorySubtract),
    ("M+", "Memory plus", Action::MemoryAdd),
    key("%", "Percent", "%"),
    ("", "Backspace", Action::Backspace),
];

/// The first row shares its place with the degrees switch.
const SCIENTIFIC: [Key; 10] = [
    key("sin", "Sine", "sin("),
    key("cos", "Cosine", "cos("),
    key("tan", "Tangent", "tan("),
    key("\u{221a}", "Square root", "sqrt("),
    key("x^y", "To the power of", "^"),
    key("\u{3c0}", "Pi", "pi"),
    key("e", "e", "e"),
    key("ln", "Natural logarithm", "ln("),
    key("exp", "Exponential", "exp("),
    key("|x|", "Absolute value", "abs("),
];

/// The first row shares its place with the number base switch.
const PROGRAMMER: [Key; 12] = [
    key("A", "A", "A"),
    key("B", "B", "B"),
    key("C", "Digit C", "C"),
    key("D", "D", "D"),
    key("E", "E", "E"),
    key("F", "F", "F"),
    key("AND", "And", "&"),
    key("OR", "Or", "|"),
    key("XOR", "Exclusive or", "^"),
    key("NOT", "Not", "~"),
    key("<<", "Shift left", "<<"),
    key(">>", "Shift right", ">>"),
];

struct Button {
    hwnd: HWND,
    text: &'static str,
    action: Action,
    /// The mode it belongs to, or `None` when it is always there.
    mode: Option<SessionMode>,
}

struct Fonts {
    /// For the number, from the largest down.
    display: [gdi::HFONT; 3],
    digit: gdi::HFONT,
    strong: gdi::HFONT,
    body: gdi::HFONT,
    small: gdi::HFONT,
}

impl Fonts {
    fn new(dpi: u32) -> Self {
        let metrics = Metrics::standard();
        Self {
            display: [48, 34, 24].map(|size| win32::create_font(dpi, size, true)),
            digit: win32::create_font(dpi, 22, false),
            strong: win32::create_font(dpi, 16, true),
            body: win32::create_font(dpi, metrics.font_body, false),
            small: win32::create_font(dpi, metrics.font_small, false),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        let rest = [self.digit, self.strong, self.body, self.small];
        for font in self.display.into_iter().chain(rest) {
            unsafe {
                gdi::DeleteObject(font);
            }
        }
    }
}

struct State {
    session: CalculatorSession,
    modes: [HWND; 3],
    mini_button: HWND,
    copy_button: HWND,
    page_button: HWND,
    base_button: HWND,
    history: HWND,
    buttons: Vec<Button>,
    brushes: Brushes,
    dpi: u32,
    fonts: Fonts,
    mini: bool,
    mode_before_mini: SessionMode,
    /// What went wrong, or that the answer was copied.
    notice: Option<(String, bool)>,
}

/// An expression as people write it.
fn pretty(expression: &str) -> String {
    if expression.starts_with("convert") {
        return expression.into();
    }
    expression
        .replace('*', "\u{d7}")
        .replace('/', "\u{f7}")
        .replace('-', "\u{2212}")
        .replace("sqrt", "\u{221a}")
        .replace("pi", "\u{3c0}")
}

impl State {
    fn create(hwnd: HWND) -> Option<Box<Self>> {
        let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
        let button = |id: i32, text: &str| {
            let button = win32::button(hwnd, id, text, 0, 0, 1, 1);
            canvas::watch_mouse(button);
            button
        };
        let groups = [
            (&SMALL_KEYS[..], None),
            (&PAD_KEYS[..], None),
            (&SCIENTIFIC[..], Some(SessionMode::Scientific)),
            (&PROGRAMMER[..], Some(SessionMode::Programmer)),
        ];
        let modes = std::array::from_fn(|i| button(IDC_MODE + i as i32, MODES[i].as_str()));
        let state = Box::new(Self {
            session: CalculatorSession::default(),
            modes,
            base_button: button(IDC_BASE, "Hex"),
            buttons: groups
                .into_iter()
                .flat_map(|(keys, mode)| keys.iter().map(move |key| (*key, mode)))
                .enumerate()
                .map(|(index, ((text, name, action), mode))| Button {
                    hwnd: button(IDC_KEY + index as i32, name),
                    text,
                    action,
                    mode,
                })
                .collect(),
            copy_button: button(IDC_COPY, "Copy"),
            page_button: button(IDC_PAGE, "Page"),
            mini_button: button(IDC_MINI, "Mini"),
            history: win32::control(
                hwnd,
                IDC_HISTORY,
                "ListBox",
                "",
                ui::WS_CHILD
                    | ui::WS_TABSTOP
                    | ui::WS_VSCROLL
                    | (ui::LBS_OWNERDRAWFIXED
                        | ui::LBS_HASSTRINGS
                        | ui::LBS_NOTIFY
                        | ui::LBS_NOINTEGRALHEIGHT) as u32,
                0,
                0,
                1,
                1,
            ),
            brushes: Brushes::new(),
            dpi,
            fonts: Fonts::new(dpi),
            mini: false,
            mode_before_mini: SessionMode::Standard,
            notice: None,
        });
        let single = [
            state.mini_button,
            state.copy_button,
            state.page_button,
            state.base_button,
            state.history,
        ];
        let mut all = state
            .buttons
            .iter()
            .map(|button| button.hwnd)
            .chain(state.modes)
            .chain(single);
        if all.any(|child| child.is_null()) {
            return None;
        }
        Some(state)
    }

    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    fn refresh(&mut self, hwnd: HWND) {
        let mode = self.session.mode();
        let base = match mode {
            SessionMode::Scientific if self.session.degrees() => "Deg",
            SessionMode::Scientific => "Rad",
            _ => self.session.base().as_str(),
        };
        win32::set_text(self.base_button, base);
        win32::set_text(
            self.mini_button,
            if self.mini { "Full size" } else { "Mini" },
        );
        let show = |child: HWND, visible: bool| unsafe {
            ui::ShowWindow(child, if visible { ui::SW_SHOWNA } else { ui::SW_HIDE });
        };
        for button in &self.buttons {
            show(button.hwnd, button.mode.is_none_or(|own| own == mode));
        }
        for button in self.modes.into_iter().chain([self.page_button]) {
            show(button, !self.mini);
        }
        show(self.base_button, mode != SessionMode::Standard);
        show(self.copy_button, !self.mini);
        show(
            self.history,
            !self.mini && !self.session.history().is_empty(),
        );
        self.arrange(hwnd);
        win32::invalidate_tree(hwnd);
    }

    /// Puts the history on the tape, the newest first.
    fn print_tape(&self) {
        unsafe {
            let tell = |what, wparam, lparam| {
                ui::SendMessageW(self.history, what, wparam, lparam);
            };
            tell(ui::LB_RESETCONTENT, 0, 0);
            tell(ui::LB_SETITEMHEIGHT, 0, self.px(60) as isize);
            for entry in self.session.history().iter().rev() {
                let text = win32::wide(&format!("{} = {}", entry.expression, entry.result));
                tell(ui::LB_ADDSTRING, 0, text.as_ptr() as isize);
            }
        }
    }

    fn push_text(&mut self, hwnd: HWND, value: &str) {
        let result = self.session.push(value);
        self.done(hwnd, result.map_err(|error| error.to_string()));
    }

    /// What was typed or pasted.
    fn write(&mut self, hwnd: HWND, text: &str) {
        let result = self.session.push_written(text, comma_is_decimal());
        self.done(hwnd, result.map_err(|error| error.to_string()));
    }

    fn done(&mut self, hwnd: HWND, result: Result<(), String>) {
        self.notice = result.err().map(|error| (error, true));
        redraw(hwnd);
        win32::focus(hwnd);
    }

    fn run_action(&mut self, hwnd: HWND, action: Action) {
        let session = &mut self.session;
        let result = match action {
            Action::Key(value) => return self.push_text(hwnd, value),
            Action::Clear => {
                session.clear();
                Ok(())
            }
            Action::Backspace => {
                session.backspace();
                Ok(())
            }
            Action::Sign => {
                session.toggle_sign();
                Ok(())
            }
            // Nothing typed, or already worked out.
            Action::Equals if session.expression().is_empty() || session.answered() => Ok(()),
            Action::Equals => session.evaluate().map(|_| ()),
            Action::MemoryAdd => session.memory_add(false).map(|_| ()),
            Action::MemorySubtract => session.memory_add(true).map(|_| ()),
            Action::MemoryRecall => session.memory_recall(),
        };
        let result = result.map_err(|error| error.to_string());
        if action == Action::Equals && result.is_ok() {
            let first = self.session.history().len() == 1;
            self.print_tape();
            if first {
                self.refresh(hwnd);
            }
        }
        self.done(hwnd, result);
    }

    fn set_mode(&mut self, hwnd: HWND, mode: SessionMode) {
        if self.mini {
            return;
        }
        self.session.set_mode(mode);
        self.refresh(hwnd);
        self.done(hwnd, Ok(()));
    }

    fn cycle_base(&mut self, hwnd: HWND) {
        if self.session.mode() == SessionMode::Scientific {
            self.session.set_degrees(!self.session.degrees());
        } else {
            self.session.cycle_base();
        }
        self.refresh(hwnd);
        self.done(hwnd, Ok(()));
    }

    fn toggle_mini(&mut self, hwnd: HWND) {
        self.mini = !self.mini;
        if self.mini {
            self.mode_before_mini = self.session.mode();
            self.session.set_mode(SessionMode::Standard);
        } else {
            self.session.set_mode(self.mode_before_mini);
        }
        let (width, height) = self.size();
        let order = if self.mini {
            ui::HWND_TOPMOST
        } else {
            ui::HWND_NOTOPMOST
        };
        unsafe {
            ui::SetWindowPos(hwnd, order, 0, 0, width, height, ui::SWP_NOMOVE);
        }
        self.refresh(hwnd);
        self.done(hwnd, Ok(()));
    }

    /// The window's size, and the smallest it can be.
    fn size(&self) -> (i32, i32) {
        let (width, height) = if self.mini { (300, 500) } else { (632, 640) };
        (self.px(width), self.px(height))
    }

    fn copy_result(&mut self, hwnd: HWND) {
        // The answer on screen; an older one only when there is none.
        let last = self.session.last_result().map(str::to_owned);
        self.notice = Some(match self.session.preview().or(last) {
            None => ("There is no answer to copy yet.".into(), true),
            Some(value) => match copy_text(hwnd, &value) {
                Ok(()) => (format!("Copied {value}"), false),
                Err(error) => (error, true),
            },
        });
        redraw(hwnd);
    }

    /// The keypad's column and, when it is there, the tape.
    fn halves(&self, hwnd: HWND) -> (RECT, Option<RECT>) {
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(hwnd, &mut client);
        }
        let all = inset(client, self.px(EDGE));
        if self.mini {
            return (all, None);
        }
        // The keys take most of any extra room.
        let extra = (all.right - all.left - self.px(PAD + EDGE + 244)).max(0);
        let pad = RECT {
            right: all.left + self.px(PAD) + extra * 3 / 5,
            ..all
        };
        let tape = RECT {
            left: pad.right + self.px(EDGE),
            ..all
        };
        (pad, Some(tape))
    }

    fn display(&self, hwnd: HWND) -> RECT {
        let (pad, _) = self.halves(hwnd);
        let top = pad.top + self.px(if self.mini { 28 } else { 44 });
        RECT {
            top,
            bottom: top + self.px(104),
            ..pad
        }
    }

    fn arrange(&self, hwnd: HWND) {
        let (pad, tape) = self.halves(hwnd);
        let gap = self.px(8);
        // Shares a row between its keys.
        let row = |children: &[HWND], top: i32, height: i32, gap: i32| {
            let (count, whole) = (children.len() as i32, pad.right - pad.left + gap);
            for (index, child) in children.iter().enumerate() {
                let edge = |index: i32| pad.left + whole * index / count;
                let (left, right) = (edge(index as i32), edge(index as i32 + 1) - gap);
                unsafe {
                    ui::MoveWindow(*child, left, top, right - left, height, 1);
                }
            }
        };
        let mut top_row = self.modes.to_vec();
        top_row.push(self.page_button);
        row(&top_row, pad.top, self.px(36), 0);
        let mode = self.session.mode();
        let mut keys: Vec<HWND> = self.buttons[..SMALL_KEYS.len() + PAD_KEYS.len()]
            .iter()
            .map(|button| button.hwnd)
            .collect();
        let numbers = keys.split_off(SMALL_KEYS.len());
        let mut top = self.display(hwnd).bottom + gap;
        row(&keys, top, self.px(32), gap);
        top += self.px(32) + gap;
        if mode != SessionMode::Standard {
            let own: Vec<HWND> = std::iter::once(self.base_button)
                .chain(
                    self.buttons
                        .iter()
                        .filter(|button| button.mode == Some(mode))
                        .map(|button| button.hwnd),
                )
                .collect();
            // The letters A to F stay together after the base switch.
            let first = if mode == SessionMode::Programmer {
                7
            } else {
                6
            };
            for keys in [&own[..first], &own[first..]] {
                row(keys, top, self.px(36), self.px(4));
                top += self.px(36) + self.px(4);
            }
            top += self.px(4);
        }
        let rows = PAD_KEYS.len() as i32 / 4;
        let whole = pad.bottom - top + gap;
        for (index, keys) in numbers.chunks(4).enumerate() {
            let edge = |index: i32| top + whole * index / rows;
            let (upper, lower) = (edge(index as i32), edge(index as i32 + 1) - gap);
            row(keys, upper, lower - upper, gap);
        }
        let place = |child: HWND, rect: RECT| unsafe {
            let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
            ui::MoveWindow(child, rect.left, rect.top, width, height, 1);
        };
        let Some(tape) = tape else {
            let right = pad.right;
            place(
                self.mini_button,
                RECT {
                    left: right - self.px(84),
                    bottom: pad.top + self.px(28),
                    ..pad
                },
            );
            return;
        };
        let head = RECT {
            top: tape.top + self.px(10),
            bottom: tape.top + self.px(38),
            ..tape
        };
        let (mini, copy) = (tape.right - self.px(64), tape.right - self.px(122));
        place(
            self.mini_button,
            RECT {
                left: mini,
                right: mini + self.px(54),
                ..head
            },
        );
        place(
            self.copy_button,
            RECT {
                left: copy,
                right: copy + self.px(54),
                ..head
            },
        );
        place(
            self.history,
            RECT {
                left: tape.left + self.px(1),
                top: tape.top + self.px(48),
                right: tape.right - self.px(1),
                bottom: tape.bottom - self.px(20),
            },
        );
    }

    fn paint(&self, hwnd: HWND, canvas: &mut Canvas) {
        let theme = canvas.theme;
        canvas.fill(canvas.all, theme.background);
        let display = self.display(hwnd);
        let expression = self.session.expression();
        let shown = if expression.is_empty() {
            "0".into()
        } else if self.session.answered() {
            pretty(&short_answer(expression))
        } else {
            pretty(expression)
        };
        self.paint_number(canvas, display, shown);
        let below = RECT {
            left: display.left + self.px(4),
            top: display.bottom - self.px(32),
            right: display.right - self.px(4),
            bottom: display.bottom - self.px(4),
        };
        // Under the number: a problem, where an answer came from, or the
        // answer so far.
        let last = self.session.history().last();
        let (words, font, color) = match (&self.notice, last) {
            (Some((notice, bad)), _) => {
                let color = if *bad { theme.danger } else { theme.accent };
                (notice.clone(), self.fonts.body, color)
            }
            (None, Some(last)) if self.session.answered() => {
                let from = format!("{} =", pretty(&last.expression));
                (from, self.fonts.body, theme.text_muted)
            }
            _ => {
                let answer = self.session.preview().filter(|answer| answer != expression);
                let words = answer.map_or(String::new(), |answer| {
                    format!("= {}", pretty(&short_answer(&answer)))
                });
                (words, self.fonts.strong, theme.accent)
            }
        };
        canvas.text(&words, below, font, color, RIGHT);
        if !self.session.memory().is_zero() {
            let top = RECT {
                top: display.top,
                bottom: display.top + self.px(20),
                ..below
            };
            let memory = format!("M {}", self.session.memory());
            canvas.text(&memory, top, self.fonts.small, theme.text_muted, LEFT);
        }
        if let (_, Some(tape)) = self.halves(hwnd) {
            self.paint_tape(canvas, tape);
        }
    }

    /// As large as fits; a very long one shows its end.
    fn paint_number(&self, canvas: &mut Canvas, display: RECT, mut shown: String) {
        let place = RECT {
            left: display.left + self.px(4),
            top: display.top + self.px(12),
            right: display.right - self.px(4),
            bottom: display.top + self.px(72),
        };
        let room = place.right - place.left;
        let fits = |canvas: &Canvas, text: &str, font| canvas.text_width(text, font) <= room;
        let [.., smallest] = self.fonts.display;
        let font = self
            .fonts
            .display
            .into_iter()
            .find(|font| fits(canvas, &shown, *font))
            .unwrap_or(smallest);
        while !fits(canvas, &shown, font) {
            let end: String = shown
                .trim_start_matches('\u{2026}')
                .chars()
                .skip(1)
                .collect();
            shown = format!("\u{2026}{end}");
        }
        let color = canvas.theme.text;
        canvas.text(&shown, place, font, color, RIGHT);
    }

    /// Paper from a till, torn off at the bottom.
    fn paint_tape(&self, canvas: &mut Canvas, tape: RECT) {
        let theme = canvas.theme;
        let (radius, line) = (self.px(12) as f32, self.px(1) as f32);
        let (left, right) = (tape.left as f32, tape.right as f32);
        let (top, bottom) = (tape.top as f32, tape.bottom as f32);
        // A whole number of teeth across.
        let teeth = ((right - left) / self.px(14) as f32).round();
        let tooth = (right - left) / teeth;
        for (by, color) in [(0.0, theme.border), (line, theme.surface)] {
            canvas.shape(tape, color, |x, y| {
                let across = (x - left) / tooth;
                let height = (across.fract() - 0.5).abs() * tooth;
                // The torn edge slopes, so measure straight across it.
                let torn = (y - (bottom - height)) * std::f32::consts::FRAC_1_SQRT_2;
                let sides = (left - x).max(x - right).max(top - y);
                let (dx, dy) = (
                    (left + radius - x).max(x - right + radius),
                    top + radius - y,
                );
                let corner = if dx > 0.0 && dy > 0.0 {
                    dx.hypot(dy) - radius
                } else {
                    sides
                };
                torn.max(sides).max(corner) + by
            });
        }
        let head = RECT {
            left: tape.left + self.px(16),
            top: tape.top + self.px(10),
            right: tape.right - self.px(130),
            bottom: tape.top + self.px(38),
        };
        canvas.text("History", head, self.fonts.strong, theme.text, LEFT);
        if self.session.history().is_empty() {
            let hint = RECT {
                left: tape.left + self.px(16),
                top: tape.top + self.px(48),
                right: tape.right - self.px(16),
                bottom: tape.top + self.px(76),
            };
            let muted = theme.text_muted;
            canvas.text("Answers are kept here.", hint, self.fonts.body, muted, LEFT);
        }
    }

    fn paint_entry(&self, item: &controls::DRAWITEMSTRUCT) {
        let entries = self.session.history();
        let index = entries.len().checked_sub(item.itemID as usize + 1);
        let Some(entry) = index.and_then(|index| entries.get(index)) else {
            return;
        };
        let theme = self.brushes.theme();
        let rect = item.rcItem;
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let Some(mut canvas) = Canvas::new(width, height, theme, self.dpi) else {
            return;
        };
        let chosen = item.itemState & controls::ODS_SELECTED != 0
            && unsafe { input::GetFocus() } == self.history;
        canvas.fill(canvas.all, theme.surface);
        if chosen {
            let face = inset(canvas.all, self.px(4));
            let (radius, ring) = (self.px(12), self.px(2));
            canvas.boxed(face, radius, ring, theme.surface, theme.focus_ring);
        }
        let words = RECT {
            left: self.px(16),
            top: self.px(8),
            right: width - self.px(16),
            bottom: self.px(28),
        };
        let muted = theme.text_muted;
        let sum = pretty(&entry.expression);
        canvas.text(&sum, words, self.fonts.body, muted, RIGHT);
        let words = RECT {
            top: self.px(27),
            bottom: self.px(51),
            ..words
        };
        let answer = pretty(&short_answer(&entry.result));
        canvas.text(&answer, words, self.fonts.strong, theme.text, RIGHT);
        canvas.present(item.hDC, rect.left, rect.top);
    }

    fn paint_button(&self, item: &controls::DRAWITEMSTRUCT) {
        let theme = self.brushes.theme();
        let id = item.CtlID as i32;
        let mut text = win32::window_text(item.hwndItem);
        let (mut look, mut font) = (Look::Quiet, self.fonts.body);
        let (mut radius, mut behind) = (12, theme.background);
        let mut action = None;
        if let Some(mode) = usize::try_from(id - IDC_MODE)
            .ok()
            .and_then(|i| MODES.get(i))
        {
            if *mode == self.session.mode() {
                look = Look::Primary;
            }
            radius = 18;
        } else if id == IDC_COPY || (id == IDC_MINI && !self.mini) {
            behind = theme.surface;
        } else if id == IDC_PAGE {
            radius = 18;
        } else if id == IDC_BASE {
            look = Look::Pastel("lilac");
        } else if let Ok(index) = usize::try_from(id - IDC_KEY) {
            let Some(button) = self.buttons.get(index) else {
                return;
            };
            text = button.text.into();
            action = Some(button.action);
            if button.mode.is_some() {
                look = Look::Soft;
            } else if index >= SMALL_KEYS.len() {
                radius = 18;
                font = self.fonts.digit;
                look = match button.action {
                    Action::Equals => Look::Primary,
                    Action::Clear => Look::Pastel("sakura"),
                    Action::Key("/" | "*" | "-" | "+") => Look::Pastel("sky"),
                    _ => Look::Soft,
                };
            }
        }
        let face = button_face(item, look, radius, behind, theme, self.dpi);
        let Some((mut canvas, color)) = face else {
            return;
        };
        if !action.is_some_and(|action| draw_sign(&mut canvas, action, color)) {
            canvas.text(&text, canvas.all, font, color, CENTER);
        }
        canvas.present(item.hDC, item.rcItem.left, item.rcItem.top);
    }

    fn refresh_theme(&mut self, hwnd: HWND) {
        self.brushes.refresh();
        let theme = self.brushes.theme();
        canvas::blend_title_bar(hwnd, &theme);
        let bars = if theme.name == "dark" {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        };
        let bars = win32::wide(bars);
        unsafe {
            controls::SetWindowTheme(self.history, bars.as_ptr(), null());
        }
        win32::invalidate_tree(hwnd);
    }
}

/// Signs are drawn, so they are all as heavy and sit in the middle.
fn draw_sign(canvas: &mut Canvas, action: Action, color: Rgb) -> bool {
    let middle = (
        canvas.all.right as f32 / 2.0,
        canvas.all.bottom as f32 / 2.0,
    );
    let unit = canvas.px(16) as f32 / 16.0;
    let mut line = |from: (f32, f32), to: (f32, f32)| {
        let at = |point: (f32, f32)| (middle.0 + point.0 * unit, middle.1 + point.1 * unit);
        canvas.stroke(at(from), at(to), 2.2 * unit, color);
    };
    match action {
        Action::Key("+") => {
            line((-7.0, 0.0), (7.0, 0.0));
            line((0.0, -7.0), (0.0, 7.0));
        }
        Action::Key("-") => line((-7.0, 0.0), (7.0, 0.0)),
        Action::Key("*") => {
            line((-5.0, -5.0), (5.0, 5.0));
            line((-5.0, 5.0), (5.0, -5.0));
        }
        Action::Key("/") => {
            line((-7.0, 0.0), (7.0, 0.0));
            line((0.0, -5.5), (0.0, -5.3));
            line((0.0, 5.3), (0.0, 5.5));
        }
        Action::Equals => {
            line((-7.0, -3.0), (7.0, -3.0));
            line((-7.0, 3.0), (7.0, 3.0));
        }
        Action::Backspace => {
            let shape = [
                (-10.0, 0.0),
                (-4.5, -6.5),
                (9.0, -6.5),
                (9.0, 6.5),
                (-4.5, 6.5),
                (-10.0, 0.0),
            ];
            let mut thin = |from: (f32, f32), to: (f32, f32)| {
                let at = |p: (f32, f32)| (middle.0 + p.0 * unit, middle.1 + p.1 * unit);
                canvas.stroke(at(from), at(to), 1.6 * unit, color);
            };
            for pair in shape.windows(2) {
                thin(pair[0], pair[1]);
            }
            thin((-0.5, -2.7), (4.9, 2.7));
            thin((-0.5, 2.7), (4.9, -2.7));
        }
        _ => return false,
    }
    true
}

fn redraw(hwnd: HWND) {
    unsafe {
        gdi::InvalidateRect(hwnd, null(), 0);
    }
}

pub fn run() -> Result<(), String> {
    let class = AppClass::register(
        "LyfeOS.Calculator.Window",
        IconKind::Calculator,
        Some(window_proc),
    )?;
    let hwnd = class.create("Calculator", 632, 640, null())?;
    unsafe {
        if let Some(state) = state_of(hwnd) {
            state.refresh_theme(hwnd);
            state.refresh(hwnd);
        }
        take_shortcut(hwnd);
    }
    win32::message_loop()
}

fn take_shortcut(hwnd: HWND) {
    if let Err(keys) = hotkeys::windows::take(hwnd, COPY_HOTKEY_ID, Shortcut::CopyResult) {
        let words = format!(
            "Another app uses {keys}. The Copy button still works, and you can pick other keys in Settings, under Shortcuts."
        );
        win32::show_error(hwnd, &words);
    }
}

pub(crate) fn copy_text(hwnd: HWND, value: &str) -> Result<(), String> {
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

fn paste_text(hwnd: HWND) -> Result<String, String> {
    unsafe {
        if data_exchange::OpenClipboard(hwnd) == 0 {
            return Err("clipboard is busy; try again".into());
        }
        let handle = data_exchange::GetClipboardData(CF_UNICODETEXT);
        let source = if handle.is_null() {
            null_mut()
        } else {
            memory::GlobalLock(handle)
        };
        let text = if source.is_null() {
            Err("There is no text to paste.".into())
        } else {
            let length = memory::GlobalSize(handle) / size_of::<u16>();
            let units = std::slice::from_raw_parts(source as *const u16, length);
            let end = units.iter().position(|unit| *unit == 0).unwrap_or(length);
            let text = String::from_utf16_lossy(&units[..end]);
            memory::GlobalUnlock(handle);
            Ok(text)
        };
        data_exchange::CloseClipboard();
        text
    }
}

/// Whether numbers are written `3,5` in this Windows' region.
fn comma_is_decimal() -> bool {
    let mut sign = [0u16; 4];
    unsafe {
        globalization::GetLocaleInfoEx(
            null(),
            globalization::LOCALE_SDECIMAL,
            sign.as_mut_ptr(),
            sign.len() as i32,
        );
    }
    sign[0] == u16::from(b',')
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
        ui::WM_SIZE => {
            state.arrange(hwnd);
            redraw(hwnd);
        }
        ui::WM_DPICHANGED => {
            state.dpi = (wparam & 0xffff) as u32;
            state.fonts = Fonts::new(state.dpi);
            let to = &*(lparam as *const RECT);
            let (width, height) = (to.right - to.left, to.bottom - to.top);
            let how = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
            ui::SetWindowPos(hwnd, null_mut(), to.left, to.top, width, height, how);
            state.print_tape();
            state.refresh(hwnd);
        }
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            (info.ptMinTrackSize.x, info.ptMinTrackSize.y) = state.size();
        }
        ui::WM_COMMAND => {
            let id = (wparam & 0xffff) as i32;
            let notification = (wparam >> 16) as u32;
            // IsDialogMessageW turns Enter and Esc into these.
            if id == ui::IDOK {
                state.run_action(hwnd, Action::Equals);
            } else if id == ui::IDCANCEL {
                state.run_action(hwnd, Action::Clear);
            } else if id == IDC_MINI {
                state.toggle_mini(hwnd);
            } else if id == IDC_COPY {
                state.copy_result(hwnd);
                win32::focus(hwnd);
            } else if id == IDC_BASE {
                state.cycle_base(hwnd);
            } else if id == IDC_PAGE {
                if let Err(error) = crate::page::open(false) {
                    state.done(hwnd, Err(error));
                }
            } else if id == IDC_HISTORY {
                let chosen = ui::SendMessageW(state.history, ui::LB_GETCURSEL, 0, 0);
                let newest = state.session.history().len() as isize - 1;
                if notification == ui::LBN_SELCHANGE && (0..=newest).contains(&chosen) {
                    let result = state.session.recall((newest - chosen) as usize);
                    let error = result.err().map(|error| (error.to_string(), true));
                    state.notice = error;
                    redraw(hwnd);
                }
            } else if let Some(mode) = usize::try_from(id - IDC_MODE)
                .ok()
                .and_then(|index| MODES.get(index))
            {
                state.set_mode(hwnd, *mode);
            } else if let Some(button) = usize::try_from(id - IDC_KEY)
                .ok()
                .and_then(|index| state.buttons.get(index))
            {
                let action = button.action;
                state.run_action(hwnd, action);
            }
        }
        changed if changed == hotkeys::windows::changed() => {
            // Settings made sure that the new keys are free.
            let _ = hotkeys::windows::take(hwnd, COPY_HOTKEY_ID, Shortcut::CopyResult);
        }
        ui::WM_HOTKEY if wparam == COPY_HOTKEY_ID as usize => state.copy_result(hwnd),
        ui::WM_CHAR => match char::from_u32(wparam as u32) {
            Some('\r' | '=') => state.run_action(hwnd, Action::Equals),
            Some('\u{08}') => state.run_action(hwnd, Action::Backspace),
            Some('\u{1b}') => state.run_action(hwnd, Action::Clear),
            // Ctrl+V.
            Some('\u{16}') => match paste_text(hwnd) {
                Ok(text) => state.write(hwnd, &text),
                Err(error) => state.done(hwnd, Err(error)),
            },
            Some(' ') => state.push_text(hwnd, " "),
            Some(character) if !character.is_control() => {
                state.write(hwnd, character.encode_utf8(&mut [0; 4]));
            }
            _ => {}
        },
        ui::WM_KEYDOWN if wparam == usize::from(input::VK_DELETE) => {
            state.run_action(hwnd, Action::Clear);
        }
        ui::WM_KEYDOWN if wparam == usize::from(input::VK_F2) => {
            let now = MODES.iter().position(|mode| *mode == state.session.mode());
            state.set_mode(hwnd, MODES[(now.unwrap_or(0) + 1) % MODES.len()]);
        }
        ui::WM_KEYDOWN
            if wparam == 0x43 && input::GetKeyState(i32::from(input::VK_CONTROL)) < 0 =>
        {
            state.copy_result(hwnd);
        }
        ui::WM_DRAWITEM => {
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            if item.CtlID as i32 == IDC_HISTORY {
                state.paint_entry(item);
            } else {
                state.paint_button(item);
            }
            return 1;
        }
        ui::WM_PAINT => {
            let mut paint = std::mem::zeroed();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            let mut client = RECT::default();
            ui::GetClientRect(hwnd, &mut client);
            let theme = state.brushes.theme();
            let canvas = Canvas::new(client.right, client.bottom, theme, state.dpi);
            if let Some(mut canvas) = canvas {
                state.paint(hwnd, &mut canvas);
                canvas.present(hdc, 0, 0);
            }
            gdi::EndPaint(hwnd, &paint);
        }
        ui::WM_ERASEBKGND => return 1,
        ui::WM_CTLCOLORLISTBOX => {
            let hdc = wparam as gdi::HDC;
            let surface = colorref(state.brushes.theme().surface);
            gdi::SetDCBrushColor(hdc, surface);
            return gdi::GetStockObject(gdi::DC_BRUSH) as isize;
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => state.refresh_theme(hwnd),
        ui::WM_DESTROY => {
            crate::page::close();
            hotkeys::windows::let_go(hwnd, COPY_HOTKEY_ID);
            ui::PostQuitMessage(0);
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
