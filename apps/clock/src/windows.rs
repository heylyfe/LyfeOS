#![allow(unsafe_code)]

use daily_core::app::format_duration;
use daily_core::app::{parse_command, Command, Daily};
use daily_core::runtime::{system_app, SystemBackend};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::Metrics;
use std::ptr::null;
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const IDC_COMMAND: i32 = 100;
const IDC_RUN: i32 = 101;
const IDC_OUTPUT: i32 = 102;
const IDC_DISPLAY: i32 = 103;
const IDC_TIMER: i32 = 200;
const IDC_WATCH_START: i32 = 201;
const IDC_WATCH_PAUSE: i32 = 202;
const IDC_ALARM: i32 = 203;
const IDC_STATUS: i32 = 204;
const IDC_WORLD: i32 = 205;
const IDC_FOCUS: i32 = 206;
const IDC_REPEAT: i32 = 207;
const TIMER_ID: usize = 1;
const GWLP_USERDATA: i32 = -21;

struct State {
    app: Option<Daily<SystemBackend>>,
    command: foundation::HWND,
    run: foundation::HWND,
    output: foundation::HWND,
    display: foundation::HWND,
    active_button: i32,
    buttons: [foundation::HWND; 8],
    brushes: Brushes,
    font: gdi::HFONT,
    display_font: gdi::HFONT,
    notice: String,
    last_output: String,
    last_display: String,
}

impl State {
    fn create(hwnd: foundation::HWND) -> Option<Box<Self>> {
        let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
        let metrics = Metrics::standard();
        let font = win32::create_font(dpi, metrics.font_body, false);
        let display_font = win32::create_font(dpi, 24, true);
        if font.is_null() || display_font.is_null() {
            unsafe {
                gdi::DeleteObject(font);
                gdi::DeleteObject(display_font);
            }
            return None;
        }
        let (app, notice) = match system_app() {
            Ok(app) => (Some(app), String::new()),
            Err(error) => (None, error.to_string()),
        };
        let mut state = Box::new(Self {
            app,
            command: win32::edit(hwnd, IDC_COMMAND, "", 0, 0, 1, 1, false, false),
            run: win32::button(hwnd, IDC_RUN, "Run", 0, 0, 1, 1),
            output: win32::edit(hwnd, IDC_OUTPUT, "", 0, 0, 1, 1, true, true),
            display: win32::static_control(hwnd, IDC_DISPLAY, "Stopwatch", 0, 0, 1, 1),
            active_button: IDC_STATUS,
            buttons: [
                win32::button(hwnd, IDC_TIMER, "Timer 5m", 0, 0, 1, 1),
                win32::button(hwnd, IDC_WATCH_START, "Watch start", 0, 0, 1, 1),
                win32::button(hwnd, IDC_WATCH_PAUSE, "Watch pause", 0, 0, 1, 1),
                win32::button(hwnd, IDC_ALARM, "Alarm +5m", 0, 0, 1, 1),
                win32::button(hwnd, IDC_STATUS, "Status", 0, 0, 1, 1),
                win32::button(hwnd, IDC_WORLD, "World clocks", 0, 0, 1, 1),
                win32::button(hwnd, IDC_FOCUS, "Focus 25m", 0, 0, 1, 1),
                win32::button(hwnd, IDC_REPEAT, "Repeat alarm", 0, 0, 1, 1),
            ],
            brushes: Brushes::new(),
            font,
            display_font,
            notice,
            last_output: String::new(),
            last_display: String::new(),
        });
        if state.command.is_null()
            || state.run.is_null()
            || state.output.is_null()
            || state.display.is_null()
            || state.buttons.iter().any(|button| button.is_null())
        {
            return None;
        }
        for control in std::iter::once(state.command)
            .chain(std::iter::once(state.run))
            .chain(std::iter::once(state.output))
            .chain(state.buttons)
        {
            win32::set_font(control, state.font);
        }
        win32::set_font(state.display, state.display_font);
        state.refresh_output(hwnd);
        Some(state)
    }

    fn run_line(&mut self, hwnd: foundation::HWND, line: &str) {
        let result = parse_command(line)
            .map_err(|error| error.to_string())
            .and_then(|command| {
                let now = daily_core::time::system_now();
                let active = match &command {
                    Command::WorldList => Some(IDC_WORLD),
                    Command::Status => Some(IDC_STATUS),
                    _ => None,
                };
                let result = match self.app.as_mut() {
                    Some(app) => crate::execute(app, command, now),
                    None => Err(self.notice.clone()),
                };
                if let Some(id) = active {
                    self.active_button = id;
                }
                result
            });
        match result {
            Ok(response) => {
                self.notice = response.lines.join("\n");
                win32::set_text(self.command, "");
            }
            Err(error) => self.notice = error,
        }
        win32::invalidate_tree(hwnd);
        self.refresh_output(hwnd);
    }

    fn edit_template(&mut self, hwnd: foundation::HWND, text: &str) {
        win32::set_text(self.command, text);
        self.notice = "Edit the command, then press Run.".into();
        win32::focus(self.command);
        self.refresh_output(hwnd);
    }

    fn refresh_output(&mut self, _hwnd: foundation::HWND) {
        let now = daily_core::time::system_now();
        let mut lines = Vec::new();
        if !self.notice.is_empty() {
            lines.push(self.notice.clone());
            lines.push(String::new());
        }
        let mut display = "Stopwatch".to_string();
        if let Some(app) = self.app.as_mut() {
            match app.tick_clock(now) {
                Ok(fired) if !fired.is_empty() => {
                    self.notice = fired.join("\n");
                    lines.push(self.notice.clone());
                }
                Ok(_) => {}
                Err(error) => lines.push(error.to_string()),
            }
            for command in [Command::Status, Command::WorldList] {
                match crate::execute(app, command, now) {
                    Ok(response) => lines.extend(response.lines),
                    Err(error) => lines.push(error),
                }
            }
            display = format!(
                "Stopwatch  {}",
                format_duration(app.clock().stopwatch().elapsed(now.unix_ms))
            );
        }
        let output = lines.join("\n");
        if output != self.last_output {
            win32::set_text(self.output, &output);
            self.last_output = output;
        }
        if display != self.last_display {
            win32::set_text(self.display, &display);
            self.last_display = display;
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.font);
            gdi::DeleteObject(self.display_font);
        }
    }
}

pub fn run() -> Result<(), String> {
    let class = AppClass::register("LyfeOS.Clock.Window", IconKind::Clock, Some(window_proc))?;
    let hwnd = class.create("Clock", 680, 600, null())?;
    unsafe {
        ui::SetTimer(hwnd, TIMER_ID, 1000, None);
    }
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
    let width = (client.right - client.left).max(scale(480));
    let content = width - 2 * padding;
    let display_height = scale(56);
    let command_height = scale(40);
    let button_height = scale(40);
    unsafe {
        ui::MoveWindow(state.display, padding, padding, content, display_height, 1);
        let command_y = padding + display_height + gap;
        let run_width = scale(96);
        ui::MoveWindow(
            state.command,
            padding,
            command_y,
            content - run_width - gap,
            command_height,
            1,
        );
        ui::MoveWindow(
            state.run,
            padding + content - run_width,
            command_y,
            run_width,
            command_height,
            1,
        );
    }
    let quick_y = padding + display_height + gap + command_height + gap;
    let quick_width = (content - 2 * gap) / 3;
    for (index, button) in state.buttons.iter().enumerate() {
        let row = index / 3;
        let column = index % 3;
        unsafe {
            ui::MoveWindow(
                *button,
                padding + column as i32 * (quick_width + gap),
                quick_y + row as i32 * (button_height + gap),
                quick_width,
                button_height,
                1,
            );
        }
    }
    let quick_rows = state.buttons.len().div_ceil(3) as i32;
    let output_y = quick_y + quick_rows * (button_height + gap);
    unsafe {
        ui::MoveWindow(
            state.output,
            padding,
            output_y,
            content,
            (client.bottom - output_y - padding).max(scale(120)),
            1,
        );
    }
}

unsafe fn state_of<'a>(hwnd: foundation::HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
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
            info.ptMinTrackSize.x = Metrics::scale(560, dpi);
            info.ptMinTrackSize.y = Metrics::scale(560, dpi);
            0
        }
        ui::WM_TIMER => {
            if let Some(state) = state_of(hwnd) {
                state.refresh_output(hwnd);
            }
            0
        }
        ui::WM_COMMAND => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let id = (wparam & 0xffff) as i32;
            match id {
                IDC_RUN => {
                    let line = win32::window_text(state.command);
                    state.run_line(hwnd, &line);
                }
                IDC_TIMER => state.run_line(hwnd, "timer start 5m tea"),
                IDC_WATCH_START => state.run_line(hwnd, "stopwatch start"),
                IDC_WATCH_PAUSE => state.run_line(hwnd, "stopwatch pause"),
                IDC_ALARM => {
                    let deadline = daily_core::time::system_now()
                        .unix_ms
                        .saturating_add(300_000);
                    state.run_line(hwnd, &format!("alarm add @{deadline} Quick alarm"));
                }
                IDC_STATUS => {
                    state.active_button = IDC_STATUS;
                    win32::invalidate_tree(hwnd);
                    state.refresh_output(hwnd);
                }
                IDC_WORLD => state.run_line(hwnd, "world list"),
                IDC_FOCUS => state.run_line(hwnd, "timer pomodoro"),
                IDC_REPEAT => {
                    state.edit_template(hwnd, "alarm repeat 07:30 Mon,Wed,Fri UTC Stretch")
                }
                _ => {}
            }
            0
        }
        ui::WM_DRAWITEM => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            win32::draw_button(
                item,
                &state.brushes,
                hidpi::GetDpiForWindow(hwnd),
                item.CtlID as i32 == IDC_RUN,
                item.CtlID as i32 == state.active_button,
            );
            1
        }
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORSTATIC => {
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
                for control in std::iter::once(state.command)
                    .chain(std::iter::once(state.run))
                    .chain(std::iter::once(state.output))
                    .chain(std::iter::once(state.display))
                    .chain(state.buttons)
                {
                    gdi::InvalidateRect(control, null(), 1);
                }
            }
            0
        }
        ui::WM_DESTROY => {
            ui::KillTimer(hwnd, TIMER_ID);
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
