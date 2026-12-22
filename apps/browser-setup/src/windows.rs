#![allow(unsafe_code)]

use crate::draw::{buffered, Fonts, Painter};
use crate::{Change, EXTRAS, POLICY_KEY, STEPS};
use design_tokens::ui::win32::{self, wide, AppClass, Brushes, IconKind};
use design_tokens::ui::{colorref, Metrics};
use std::cell::Cell;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND, RECT,
};
use windows_sys::Win32::Graphics::Dwm as dwm;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_LOCAL_MACHINE, REG_DWORD,
    RRF_RT_REG_DWORD,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetActiveWindow, GetFocus};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteExW, ShellExecuteW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

const CLASS: &str = "LyfeOS.BrowserSetup.Window";
const TITLE: &str = "Browser setup";
const DOWNLOAD_PAGE: &str = "https://brave.com/download/";
const WINGET: &[&str] = &[
    "install",
    "--id",
    "Brave.Brave",
    "--exact",
    "--source",
    "winget",
];
const CREATE_NEW_CONSOLE: u32 = 0x10;
/// WinGet is done; `wparam` says whether it could start.
const WM_INSTALLED: u32 = ui::WM_APP;
// Label style, from winuser.h.
const SS_NOPREFIX: u32 = 0x80;

/// The inside of the window, in 96-DPI pixels.
const WIDTH: i32 = 888;
const HEIGHT: i32 = 552;
const MARGIN: i32 = 24;
/// Width of the picture, and where the cards start.
const PICTURE: i32 = 452;
const CARDS: i32 = MARGIN + PICTURE + 20;
const ROW: i32 = 42;
/// The first extra of the second card.
const LIGHTER: usize = 7;
const STEP: i32 = 80;

const IDC_LABEL: i32 = 100;
const IDC_SWITCH: i32 = 200;
const IDC_MAIN: i32 = 300;
const IDC_FINISH: i32 = 301;
const IDC_PUT_BACK: i32 = 302;

struct State {
    hwnd: HWND,
    brushes: Brushes,
    dpi: u32,
    fonts: Fonts,
    heading: HWND,
    status: HWND,
    note: HWND,
    main: HWND,
    finish: HWND,
    put_back: HWND,
    titles: [HWND; 2],
    switches: Vec<HWND>,
    /// Title and explanation.
    steps: Vec<(HWND, HWND)>,
    showing_steps: bool,
    busy: bool,
    there: bool,
    /// Which extras have their policies set, and what the person picked
    /// instead, until it is saved.
    set: Vec<bool>,
    picked: Vec<Option<bool>>,
    /// The outcome of the last action, until the next one.
    said: Option<String>,
    picture: Cell<RECT>,
    cards: Cell<[RECT; 2]>,
}

pub fn run() -> Result<(), String> {
    let class_name = wide(CLASS);
    let existing = unsafe { ui::FindWindowW(class_name.as_ptr(), null()) };
    if !existing.is_null() {
        unsafe {
            ui::ShowWindow(existing, ui::SW_RESTORE);
            ui::SetForegroundWindow(existing);
        }
        return Ok(());
    }
    let class = AppClass::register(CLASS, IconKind::Browser, Some(window_proc))?;
    class.create(TITLE, WIDTH, HEIGHT, null())?;
    win32::message_loop()
}

/// Brave installs for everyone or for one person, always in the same folder.
fn brave() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|root| PathBuf::from(root).join(r"BraveSoftware\Brave-Browser\Application\brave.exe"))
        .find(|path| path.is_file())
}

fn policy(name: &str) -> Option<u32> {
    let (key, name) = (wide(POLICY_KEY), wide(name));
    let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (result == ERROR_SUCCESS).then_some(value)
}

/// Writes the policies. Needs administrator rights.
pub fn apply(change: &Change) -> Result<(), String> {
    let key = wide(POLICY_KEY);
    let mut result = Ok(());
    for (set, (name, value)) in change
        .extras()
        .flat_map(|(extra, set)| extra.policies.iter().map(move |policy| (set, policy)))
    {
        let name = wide(name);
        let code = unsafe {
            if set {
                RegSetKeyValueW(
                    HKEY_LOCAL_MACHINE,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_DWORD,
                    (&raw const *value).cast(),
                    size_of::<u32>() as u32,
                )
            } else {
                RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr())
            }
        };
        // Already gone is what putting back asks for.
        if code != ERROR_SUCCESS && (set || code != ERROR_FILE_NOT_FOUND) {
            result = Err(format!("Windows error {code}"));
        }
    }
    result
}

/// Starts this program as administrator for one save. Windows asks first.
/// `Ok(false)` when the person said no.
fn apply_as_administrator(change: &Change) -> Result<bool, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let (program, args) = (wide(&program.to_string_lossy()), wide(&change.args()));
    let verb = wide("runas");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        hwnd: unsafe { GetActiveWindow() },
        lpVerb: verb.as_ptr(),
        lpFile: program.as_ptr(),
        lpParameters: args.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return match GetLastError() {
                ERROR_CANCELLED => Ok(false),
                code => Err(format!("Windows error {code}")),
            };
        }
        // A handful of registry writes, so the window can wait.
        let mut code = 1;
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        if code == 0 {
            Ok(true)
        } else {
            Err("Windows refused the change".into())
        }
    }
}

fn open_web(address: &str) {
    let (verb, address) = (wide("open"), wide(address));
    unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            address.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}

impl State {
    fn create(hwnd: HWND) -> Box<Self> {
        let label = |text: &str| {
            let style = ui::WS_CHILD | ui::WS_VISIBLE | SS_NOPREFIX;
            win32::control(hwnd, IDC_LABEL, "Static", text, style, 0, 0, 1, 1)
        };
        let button = |id: i32, text: &str| win32::button(hwnd, id, text, 0, 0, 1, 1);
        // In the order that Tab and a screen reader follow.
        let heading = label("Brave without the crypto and the VPN");
        let status = label("");
        let main = button(IDC_MAIN, "");
        let finish = button(IDC_FINISH, "");
        let put_back = button(IDC_PUT_BACK, "Put all back");
        let note = label(
            "Windows asks for permission once each time you save. Brave's menu will say \"Managed by your organization\". That just means this tool.",
        );
        let titles = [label("Comes with Brave"), label("Keeps Brave light")];
        let switches = (0..EXTRAS.len() as i32)
            .map(|index| button(IDC_SWITCH + index, ""))
            .collect();
        let steps = STEPS
            .iter()
            .map(|(title, how)| (label(title), label(how)))
            .collect();
        let none = null_mut();
        let mut state = Box::new(Self {
            hwnd,
            brushes: Brushes::new(),
            dpi: 96,
            fonts: Fonts {
                body: none,
                bold: none,
                small: none,
                title: none,
            },
            heading,
            status,
            note,
            main,
            finish,
            put_back,
            titles,
            switches,
            steps,
            showing_steps: false,
            busy: false,
            there: false,
            set: Vec::new(),
            picked: vec![None; EXTRAS.len()],
            said: None,
            picture: Cell::default(),
            cards: Cell::default(),
        });
        state.fit();
        state.refresh_theme();
        state.refresh();
        state
    }

    fn painter(&self) -> Painter {
        Painter {
            theme: self.brushes.theme(),
            dpi: self.dpi,
            fonts: self.fonts,
        }
    }

    /// Sizes the window for its screen. Where it would not fit, everything
    /// gets smaller together.
    fn fit(&mut self) {
        let (mut frame, mut client) = (RECT::default(), RECT::default());
        let mut screen = gdi::MONITORINFO {
            cbSize: size_of::<gdi::MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            // Nothing in here grows, so the window does not either.
            let style = ui::GetWindowLongPtrW(self.hwnd, ui::GWL_STYLE);
            let fixed = !((ui::WS_THICKFRAME | ui::WS_MAXIMIZEBOX) as isize);
            ui::SetWindowLongPtrW(self.hwnd, ui::GWL_STYLE, style & fixed);
            let flags = ui::SWP_NOMOVE | ui::SWP_NOSIZE | ui::SWP_NOZORDER | ui::SWP_FRAMECHANGED;
            ui::SetWindowPos(self.hwnd, null_mut(), 0, 0, 0, 0, flags);
            ui::GetWindowRect(self.hwnd, &mut frame);
            ui::GetClientRect(self.hwnd, &mut client);
            let monitor = gdi::MonitorFromWindow(self.hwnd, gdi::MONITOR_DEFAULTTONEAREST);
            gdi::GetMonitorInfoW(monitor, &mut screen);
        }
        let work = screen.rcWork;
        let across = (frame.right - frame.left) - client.right;
        let down = (frame.bottom - frame.top) - client.bottom;
        let room = |space: i32, needed: i32| (space.max(1) * 96 / needed) as u32;
        self.dpi = unsafe { GetDpiForWindow(self.hwnd) }
            .max(96)
            .min(room(work.right - work.left - across, WIDTH))
            .min(room(work.bottom - work.top - down, HEIGHT))
            .max(48);
        let width = self.painter().px(WIDTH) + across;
        let height = self.painter().px(HEIGHT) + down;
        let left = frame.left.min(work.right - width).max(work.left);
        let top = frame.top.min(work.bottom - height).max(work.top);
        self.set_fonts();
        self.layout();
        unsafe {
            let flags = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
            ui::SetWindowPos(self.hwnd, null_mut(), left, top, width, height, flags);
        }
    }

    fn set_fonts(&mut self) {
        let metrics = Metrics::standard();
        // `create_font` works from 96 DPI up; the size goes down instead.
        let font = |size: i32, bold| {
            let size = if self.dpi < 96 {
                Metrics::scale(size, self.dpi)
            } else {
                size
            };
            win32::create_font(self.dpi, size, bold)
        };
        let fonts = Fonts {
            body: font(metrics.font_body, false),
            bold: font(metrics.font_body, true),
            small: font(metrics.font_small, false),
            title: font(24, true),
        };
        let old = std::mem::replace(&mut self.fonts, fonts);
        win32::set_font(self.heading, fonts.title);
        win32::set_font(self.status, fonts.body);
        win32::set_font(self.note, fonts.small);
        for title in self.titles {
            win32::set_font(title, fonts.bold);
        }
        for (title, how) in &self.steps {
            win32::set_font(*title, fonts.bold);
            win32::set_font(*how, fonts.small);
        }
        delete_fonts(old);
    }

    fn layout(&self) {
        let paint = self.painter();
        let area = |left: i32, top: i32, width: i32, height: i32| RECT {
            left: paint.px(left),
            top: paint.px(top),
            right: paint.px(left + width),
            bottom: paint.px(top + height),
        };
        let place = |hwnd: HWND, left: i32, top: i32, width: i32, height: i32| {
            let at = area(left, top, width, height);
            let (width, height) = (at.right - at.left, at.bottom - at.top);
            unsafe {
                ui::MoveWindow(hwnd, at.left, at.top, width, height, 1);
            }
        };
        let cards = WIDTH - MARGIN - CARDS;
        place(self.heading, MARGIN, 20, PICTURE, 36);
        self.picture.set(area(MARGIN, 72, PICTURE, 304));
        place(self.status, MARGIN, 392, PICTURE, 24);
        // Buttons have 4 pixels around them for the focus ring.
        place(self.main, MARGIN - 4, 424, 168, 48);
        place(self.finish, MARGIN + 164, 424, 152, 48);
        place(self.put_back, MARGIN + 324, 428, 128, 40);
        place(self.note, MARGIN, 488, PICTURE, 40);

        // Both faces of the right side end where the note ends.
        let bottom = HEIGHT - MARGIN;
        let rows = |count: usize| count as i32 * ROW;
        let second = bottom - 44 - rows(EXTRAS.len() - LIGHTER) - 10;
        for (index, title) in self.titles.into_iter().enumerate() {
            let top = [MARGIN, second][index];
            place(title, CARDS + 20, top + 14, cards - 40, 24);
        }
        for (index, switch) in self.switches.iter().enumerate() {
            let (top, row) = if index < LIGHTER {
                (MARGIN, index)
            } else {
                (second, index - LIGHTER)
            };
            place(*switch, CARDS + 12, top + 44 + rows(row), cards - 24, ROW);
        }
        for (index, (title, how)) in self.steps.iter().enumerate() {
            let top = MARGIN + 24 + index as i32 * STEP;
            place(*title, CARDS + 60, top, cards - 76, 22);
            place(*how, CARDS + 60, top + 22, cards - 76, 54);
        }
        self.cards.set(if self.showing_steps {
            [area(CARDS, MARGIN, cards, bottom - MARGIN), RECT::default()]
        } else {
            [
                area(CARDS, MARGIN, cards, second - 16 - MARGIN),
                area(CARDS, second, cards, bottom - second),
            ]
        });
        for (hwnd, steps) in self
            .titles
            .iter()
            .chain(&self.switches)
            .map(|hwnd| (*hwnd, false))
            .chain(
                self.steps
                    .iter()
                    .flat_map(|(a, b)| [(*a, true), (*b, true)]),
            )
        {
            let how = if steps == self.showing_steps {
                ui::SW_SHOWNA
            } else {
                SW_HIDE
            };
            unsafe {
                ui::ShowWindow(hwnd, how);
            }
        }
    }

    /// Whether the policies of an extra will be set after saving.
    fn wanted(&self, index: usize) -> bool {
        self.picked[index].unwrap_or(self.set[index])
    }

    fn is_on(&self, index: usize) -> bool {
        self.wanted(index) == EXTRAS[index].on_when_set
    }

    fn unsaved(&self) -> bool {
        self.picked.iter().any(Option::is_some)
    }

    /// Reads Brave and the registry again and shows what they say.
    fn refresh(&mut self) {
        self.there = brave().is_some();
        self.set = EXTRAS.iter().map(|extra| extra.is_set(policy)).collect();
        for (picked, set) in self.picked.iter_mut().zip(&self.set) {
            *picked = picked.filter(|picked| picked != set);
        }
        self.show();
    }

    fn show(&self) {
        let clean = (0..EXTRAS.len()).all(|index| self.wanted(index));
        let nothing_left = clean && !self.unsaved() && self.there;
        let main = if !self.there {
            "Install Brave"
        } else if self.unsaved() {
            "Save changes"
        } else if nothing_left {
            "Brave is clean"
        } else {
            "Clean up Brave"
        };
        let finish = if self.showing_steps {
            "Back to switches"
        } else {
            "Finish in Brave"
        };
        change_text(self.main, main);
        change_text(self.finish, finish);
        for (index, switch) in self.switches.iter().enumerate() {
            let state = if self.is_on(index) { "on" } else { "off" };
            change_text(*switch, &format!("{}, {state}", EXTRAS[index].name));
        }
        let left = (0..LIGHTER).filter(|index| self.is_on(*index)).count();
        let status = match (&self.said, left) {
            (Some(said), _) => said.clone(),
            _ if !self.there => "Brave is not on this PC yet".into(),
            (_, 0) if self.unsaved() => "All extras off, not saved yet".into(),
            (_, 0) => "All extras off".into(),
            _ if self.unsaved() => format!("{left} of {LIGHTER} extras on, not saved yet"),
            _ => format!("{left} of {LIGHTER} extras on"),
        };
        change_text(self.status, &status);
        enable(self.finish, self.there);
        // Before the button in focus goes grey, or the keyboard is lost.
        let stuck = unsafe { GetFocus() } == self.main;
        if nothing_left && stuck {
            win32::focus(self.finish);
        }
        enable(self.main, !nothing_left && !self.busy);
        enable(self.put_back, !self.busy && !self.changes(false).is_empty());
        unsafe {
            gdi::InvalidateRect(self.hwnd, &self.picture.get(), 0);
        }
    }

    /// What saving has to do: everything on the way to clean, or everything
    /// back to Brave's own.
    fn changes(&self, clean: bool) -> Change {
        let touched = |index: usize| {
            let mut policies = EXTRAS[index].policies.iter();
            policies.any(|(name, _)| policy(name).is_some())
        };
        Change::new(
            (0..EXTRAS.len())
                .filter(|index| {
                    if clean {
                        !self.set[*index]
                    } else {
                        touched(*index)
                    }
                })
                .map(|index| (index, clean)),
        )
    }

    fn save(&mut self, change: Change) {
        // The permission question lets clicks through to this window.
        self.busy = true;
        let result = apply_as_administrator(&change);
        self.busy = false;
        if result == Ok(true) {
            self.picked.fill(None);
        }
        self.said = Some(match result {
            Ok(true) => "Saved. Close Brave and open it again to see it".into(),
            Ok(false) => "Nothing changed, because Windows did not get permission".into(),
            Err(error) => format!("Not everything was saved: {error}"),
        });
        self.refresh();
    }

    fn command(&mut self, id: i32) {
        if self.busy {
            return;
        }
        self.said = None;
        match id {
            IDC_MAIN if !self.there => self.install(),
            IDC_MAIN if self.unsaved() => {
                let picks = self.picked.iter().enumerate();
                let change = picks.filter_map(|(index, set)| Some((index, (*set)?)));
                self.save(Change::new(change));
            }
            IDC_MAIN => self.save(self.changes(true)),
            IDC_PUT_BACK => self.save(self.changes(false)),
            IDC_FINISH => self.finish(),
            _ => {
                let index = (id - IDC_SWITCH) as usize;
                if index < EXTRAS.len() {
                    let set = !self.wanted(index);
                    self.picked[index] = Some(set).filter(|set| *set != self.set[index]);
                    self.show();
                }
            }
        }
    }

    fn install(&mut self) {
        self.busy = true;
        self.said = Some("Installing in the WinGet window".into());
        self.show();
        let window = self.hwnd as isize;
        std::thread::spawn(move || {
            let started = Command::new("winget")
                .args(WINGET)
                .creation_flags(CREATE_NEW_CONSOLE)
                .status()
                .is_ok();
            unsafe {
                ui::PostMessageW(window as HWND, WM_INSTALLED, started as usize, 0);
            }
        });
    }

    fn installed(&mut self, started: bool) {
        self.busy = false;
        // Whether Brave is there now says more than the exit code.
        self.said = Some(if brave().is_some() {
            "Brave is installed. Next, clean it up".into()
        } else if started {
            "Brave was not installed. Press Install Brave to try again".into()
        } else {
            open_web(DOWNLOAD_PAGE);
            "WinGet is missing, so Brave's own download page is open".into()
        });
        self.refresh();
    }

    fn finish(&mut self) {
        self.showing_steps = !self.showing_steps;
        if self.showing_steps {
            let opened = brave().is_some_and(|path| Command::new(path).spawn().is_ok());
            self.said = Some(if opened {
                "Brave is opening. Follow the steps on the right".into()
            } else {
                "Open Brave, then follow the steps on the right".into()
            });
        }
        self.layout();
        self.show();
        win32::invalidate_tree(self.hwnd);
    }

    fn draw_item(&self, item: &controls::DRAWITEMSTRUCT) {
        let paint = self.painter();
        buffered(item.hDC, item.rcItem, |hdc| {
            let item = &controls::DRAWITEMSTRUCT { hDC: hdc, ..*item };
            let hwnd = item.hwndItem;
            if let Some(index) = self.switches.iter().position(|switch| *switch == hwnd) {
                paint.switch(item, index, self.is_on(index));
            } else if hwnd == self.put_back {
                paint.link(item, &win32::window_text(hwnd));
            } else {
                paint.button(item, &win32::window_text(hwnd), hwnd == self.main);
            }
        });
    }

    fn draw_background(&self, hdc: gdi::HDC) {
        let paint = self.painter();
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        buffered(hdc, client, |hdc| {
            win32::fill_rect(hdc, &client, paint.theme.background);
            paint.browser(hdc, self.picture.get(), |id| {
                let index = EXTRAS.iter().position(|extra| extra.id == id);
                index.is_some_and(|index| self.is_on(index))
            });
            let cards = self.cards.get();
            paint.card(hdc, cards[0]);
            if !self.showing_steps {
                paint.card(hdc, cards[1]);
                return;
            }
            for index in 0..STEPS.len() {
                let left = paint.px(CARDS + 20);
                let top = paint.px(MARGIN + 22 + index as i32 * STEP);
                let size = paint.px(26);
                let place = RECT {
                    left,
                    top,
                    right: left + size,
                    bottom: top + size,
                };
                paint.number(hdc, place, index + 1);
            }
        });
    }

    fn refresh_theme(&mut self) {
        self.brushes.refresh();
        let dark = i32::from(self.brushes.theme().name != "light");
        unsafe {
            dwm::DwmSetWindowAttribute(
                self.hwnd,
                dwm::DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&raw const dark).cast(),
                size_of::<i32>() as u32,
            );
        }
        win32::invalidate_tree(self.hwnd);
    }
}

impl Drop for State {
    fn drop(&mut self) {
        delete_fonts(self.fonts);
    }
}

fn delete_fonts(fonts: Fonts) {
    for font in [fonts.body, fonts.bold, fonts.small, fonts.title] {
        unsafe {
            gdi::DeleteObject(font);
        }
    }
}

fn enable(hwnd: HWND, enabled: bool) {
    unsafe {
        EnableWindow(hwnd, enabled as i32);
    }
}

/// Only when it differs, so that nothing is announced or painted twice.
fn change_text(hwnd: HWND, text: &str) {
    if win32::window_text(hwnd) != text {
        win32::set_text(hwnd, text);
        unsafe {
            gdi::InvalidateRect(hwnd, null(), 0);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == ui::WM_CREATE {
        let state = Box::into_raw(State::create(hwnd));
        ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, state as isize);
        return 0;
    }
    let state = (ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA) as *mut State).as_mut();
    let Some(state) = state else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_DPICHANGED => {
            let suggested = &*(lparam as *const RECT);
            let flags = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE | ui::SWP_NOSIZE;
            let (left, top) = (suggested.left, suggested.top);
            ui::SetWindowPos(hwnd, null_mut(), left, top, 0, 0, flags);
            state.fit();
            win32::invalidate_tree(hwnd);
            0
        }
        // Brave may have come or gone while another window was in front.
        ui::WM_ACTIVATE if wparam & 0xFFFF != 0 && !state.busy => {
            state.refresh();
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        ui::WM_COMMAND => {
            let code = (wparam >> 16) as u32;
            // A fast second click counts too.
            if [ui::BN_CLICKED, ui::BN_DOUBLECLICKED].contains(&code) {
                state.command((wparam & 0xFFFF) as i32);
            }
            0
        }
        WM_INSTALLED => {
            state.installed(wparam != 0);
            0
        }
        ui::WM_DRAWITEM => {
            state.draw_item(&*(lparam as *const controls::DRAWITEMSTRUCT));
            1
        }
        ui::WM_CTLCOLORSTATIC => {
            let (hdc, label) = (wparam as gdi::HDC, lparam as HWND);
            let theme = state.brushes.theme();
            let quiet = label == state.note || state.steps.iter().any(|(_, how)| *how == label);
            let on_window = [state.heading, state.status, state.note].contains(&label);
            let color = if quiet { theme.text_muted } else { theme.text };
            let behind = colorref(if on_window {
                theme.background
            } else {
                theme.surface
            });
            gdi::SetTextColor(hdc, colorref(color));
            gdi::SetBkColor(hdc, behind);
            gdi::SetDCBrushColor(hdc, behind);
            gdi::GetStockObject(gdi::DC_BRUSH) as isize
        }
        // Painting covers everything, so there is nothing to erase.
        ui::WM_ERASEBKGND => 1,
        ui::WM_PAINT => {
            let mut paint = gdi::PAINTSTRUCT::default();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            state.draw_background(hdc);
            gdi::EndPaint(hwnd, &paint);
            0
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => {
            state.refresh_theme();
            0
        }
        ui::WM_DESTROY => {
            ui::PostQuitMessage(0);
            0
        }
        ui::WM_NCDESTROY => {
            ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, 0);
            drop(Box::from_raw(state as *mut State));
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
