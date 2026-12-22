#![allow(unsafe_code)]

use std::ptr::null;

use crate::{is_check_command, IDC_CHECK};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::Metrics;
use network_diagnostics::{
    run_slow_check, website_probe_target, CheckError, WindowsDiagnostics, WindowsPingProbe,
};
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const IDC_TITLE: i32 = 100;
const IDC_WEBSITE_LABEL: i32 = 101;
const IDC_WEBSITE: i32 = 102;
const IDC_ANSWER: i32 = 104;
const IDC_DETAILS: i32 = 105;
const GWLP_USERDATA: i32 = -21;
const CHECK_LABEL: &str = "Why is it slow?";
const INTRODUCTION: &str = concat!(
    "Nothing runs until you press the button.\n\n",
    "One click reads adapter/DNS state and sends up to three ICMP echo probes: ",
    "your IPv4 router, Cloudflare public DNS (1.1.1.1), and the website hostname. ",
    "External probes stop early when local evidence is enough.\n\n",
    "Read-only: no settings changes, background monitoring, history files, or uploads. ",
    "No administrator prompt is requested.\n",
    "ICMP timeouts can mean blocking; verdicts are heuristic."
);

struct State {
    title: foundation::HWND,
    website_label: foundation::HWND,
    website: foundation::HWND,
    check: foundation::HWND,
    answer: foundation::HWND,
    details: foundation::HWND,
    brushes: Brushes,
    font: gdi::HFONT,
    title_font: gdi::HFONT,
}

impl State {
    fn create(hwnd: foundation::HWND) -> Option<Box<Self>> {
        let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
        let metrics = Metrics::standard();
        let font = win32::create_font(dpi, metrics.font_body, false);
        let title_font = win32::create_font(dpi, metrics.font_title, true);
        if font.is_null() || title_font.is_null() {
            unsafe {
                gdi::DeleteObject(font);
                gdi::DeleteObject(title_font);
            }
            return None;
        }
        let state = Box::new(Self {
            title: win32::static_control(hwnd, IDC_TITLE, "Network", 0, 0, 1, 1),
            website_label: win32::static_control(
                hwnd,
                IDC_WEBSITE_LABEL,
                "Website hostname (not a URL)",
                0,
                0,
                1,
                1,
            ),
            website: win32::edit(hwnd, IDC_WEBSITE, "example.com", 0, 0, 1, 1, false, false),
            check: win32::button(hwnd, IDC_CHECK, CHECK_LABEL, 0, 0, 1, 1),
            answer: win32::static_control(hwnd, IDC_ANSWER, "Ready when you are.", 0, 0, 1, 1),
            details: win32::edit(hwnd, IDC_DETAILS, INTRODUCTION, 0, 0, 1, 1, true, true),
            brushes: Brushes::new(),
            font,
            title_font,
        });
        if [
            state.title,
            state.website_label,
            state.website,
            state.check,
            state.answer,
            state.details,
        ]
        .iter()
        .any(|control| control.is_null())
        {
            return None;
        }
        for control in [
            state.website_label,
            state.website,
            state.check,
            state.details,
        ] {
            win32::set_font(control, state.font);
        }
        for control in [state.title, state.answer] {
            win32::set_font(control, state.title_font);
        }
        Some(state)
    }

    fn run_check(&mut self, hwnd: foundation::HWND) {
        let website = win32::window_text(self.website);
        let website = website.trim();
        if let Err(error) = website_probe_target(website) {
            self.show_text(
                "Check not run.",
                &format!("Invalid website hostname: {error}\n\nUse letters, numbers, dots, and hyphens only, such as example.com; do not enter a URL. No network sample or probe was sent."),
            );
            return;
        }

        unsafe {
            input::EnableWindow(self.check, 0);
        }
        win32::set_text(self.check, "Checking...");
        self.show_text(
            "Checking...",
            "Reading local state and running only the disclosed DNS/ICMP probes. The window may pause briefly; no worker or background monitor is started.",
        );

        let result = WindowsDiagnostics::with_dns_query(website)
            .map_err(CheckError::Collection)
            .and_then(|mut diagnostics| {
                let mut ping = WindowsPingProbe;
                run_slow_check(&mut diagnostics, &mut ping, website)
            });

        unsafe {
            input::EnableWindow(self.check, 1);
        }
        win32::set_text(self.check, CHECK_LABEL);
        match result {
            Ok(result) => self.show_text(result.answer, &result.evidence_text()),
            Err(error) => self.show_text(
                "The check could not finish.",
                &format!("{error}\n\nNo settings were changed and no results were uploaded."),
            ),
        }
        win32::invalidate_tree(hwnd);
    }

    fn show_text(&self, answer: &str, details: &str) {
        win32::set_text(self.answer, answer);
        win32::set_text(self.details, details);
        unsafe {
            gdi::UpdateWindow(self.answer);
            gdi::UpdateWindow(self.details);
            gdi::UpdateWindow(self.check);
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.font);
            gdi::DeleteObject(self.title_font);
        }
    }
}

pub fn run() -> Result<(), String> {
    let class = AppClass::register(
        "LyfeOS.Network.Window",
        IconKind::Controls,
        Some(window_proc),
    )?;
    class.create("Network - why is it slow?", 680, 520, null())?;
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
    let metrics = Metrics::standard();
    let padding = scale(metrics.window_padding);
    let gap = scale(metrics.gap);
    let control_height = scale(metrics.control_height);
    let width = (client.right - client.left).max(scale(520));
    let content = width - 2 * padding;
    let title_height = scale(36);
    let answer_height = scale(60);
    let button_height = scale(40);

    unsafe {
        ui::MoveWindow(state.title, padding, padding, content, title_height, 1);
    }
    let website_y = padding + title_height + gap;
    let label_width = scale(220);
    unsafe {
        ui::MoveWindow(
            state.website_label,
            padding,
            website_y,
            label_width,
            control_height,
            1,
        );
        ui::MoveWindow(
            state.website,
            padding + label_width + gap,
            website_y,
            (content - label_width - gap).max(scale(120)),
            control_height,
            1,
        );
    }
    let check_y = website_y + control_height + gap;
    unsafe {
        ui::MoveWindow(state.check, padding, check_y, content, button_height, 1);
    }
    let answer_y = check_y + button_height + gap;
    unsafe {
        ui::MoveWindow(state.answer, padding, answer_y, content, answer_height, 1);
    }
    let details_y = answer_y + answer_height + gap;
    unsafe {
        ui::MoveWindow(
            state.details,
            padding,
            details_y,
            content,
            (client.bottom - details_y - padding).max(scale(140)),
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
            info.ptMinTrackSize.x = Metrics::scale(600, dpi);
            info.ptMinTrackSize.y = Metrics::scale(480, dpi);
            0
        }
        ui::WM_COMMAND => {
            if is_check_command(wparam) {
                if let Some(state) = state_of(hwnd) {
                    state.run_check(hwnd);
                }
            }
            0
        }
        ui::WM_DRAWITEM => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            if item.CtlID as i32 == IDC_CHECK {
                win32::draw_button(
                    item,
                    &state.brushes,
                    hidpi::GetDpiForWindow(hwnd),
                    true,
                    false,
                );
                return 1;
            }
            0
        }
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORSTATIC => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let raised = [state.details, state.website].contains(&(lparam as foundation::HWND));
            win32::static_colors(&state.brushes, wparam as gdi::HDC, raised, false) as isize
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
