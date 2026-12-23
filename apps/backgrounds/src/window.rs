#![allow(unsafe_code)]

use crate::{flower, glyphs, photo, wallpaper};
use backgrounds_core::paint::Canvas as Paper;
use backgrounds_core::{pictures, rose, Picture};
use design_tokens::ui::win32::canvas::{self, Canvas, Look, LEFT};
use design_tokens::ui::win32::smooth::inset;
use design_tokens::ui::win32::{self, wide, AppClass, IconKind};
use design_tokens::ui::{Metrics, UiTheme};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const CLASS: &str = "LyfeOS.Backgrounds.Window";
/// A picture is ready: `wparam` is its number, `lparam` its boxed pixels.
const WM_PICTURE: u32 = ui::WM_APP;
/// A change is done: `lparam` is a boxed `Result` with words for the user.
const WM_DONE: u32 = ui::WM_APP + 1;

/// The inside of the window, in 96-DPI pixels.
const WIDTH: i32 = 976;
const HEIGHT: i32 = 540;
const MARGIN: i32 = 24;
const WIDE: i32 = 640;
const HIGH: i32 = 360;
/// The small pictures: two beside each other, each with room for its ring.
const SMALL: (i32, i32) = (136, 78);
const STEP: (i32, i32) = (140, 82);
const COLUMNS: i32 = 2;
/// How large every picture is kept: enough for the big one on most screens.
const KEPT: (i32, i32) = (960, 540);

const IDC_NAME: i32 = 100;
const IDC_STATUS: i32 = 101;
const IDC_DESKTOP: i32 = 102;
const IDC_LOCK: i32 = 103;
const IDC_BACK: i32 = 104;
const IDC_PICTURE: i32 = 200;
const SS_NOPREFIX: u32 = 0x80;

struct Shown {
    picture: Picture,
    button: HWND,
    pixels: Option<Vec<u32>>,
}

struct Fonts {
    body: gdi::HFONT,
    bold: gdi::HFONT,
    title: gdi::HFONT,
}

struct State {
    hwnd: HWND,
    theme: UiTheme,
    dpi: u32,
    fonts: Fonts,
    all: Vec<Shown>,
    chosen: usize,
    name: HWND,
    status: HWND,
    desktop: HWND,
    lock: HWND,
    back: HWND,
    focus: HWND,
    busy: bool,
}

/// The photos that came with the app.
fn photos() -> PathBuf {
    let me = std::env::current_exe().unwrap_or_default();
    me.with_file_name("pictures")
}

pub fn run(after_flower: bool) -> Result<(), String> {
    let class_name = wide(CLASS);
    let existing = unsafe { ui::FindWindowW(class_name.as_ptr(), null()) };
    if !existing.is_null() {
        unsafe {
            ui::ShowWindow(existing, ui::SW_RESTORE);
            ui::SetForegroundWindow(existing);
        }
        return Ok(());
    }
    let class = AppClass::register(CLASS, IconKind::Backgrounds, Some(window_proc))?;
    let hwnd = class.create("Backgrounds", WIDTH, HEIGHT, null())?;
    if let Some(state) = unsafe { state_of(hwnd) } {
        if after_flower {
            state.say("Pick a background, or close this to keep yours.");
        }
        win32::focus(state.all[state.chosen].button);
    }
    win32::message_loop()
}

impl State {
    fn create(hwnd: HWND) -> Box<Self> {
        let button = |id: i32, text: &str| {
            let button = win32::button(hwnd, id, text, 0, 0, 1, 1);
            canvas::watch_mouse(button);
            button
        };
        let label = |id: i32| {
            let style = ui::WS_CHILD | ui::WS_VISIBLE | SS_NOPREFIX;
            win32::control(hwnd, id, "Static", "", style, 0, 0, 1, 1)
        };
        // In the order that Tab and a screen reader follow.
        let all: Vec<Shown> = (0..)
            .zip(pictures(&photos()))
            .map(|(index, picture)| Shown {
                button: button(IDC_PICTURE + index, &picture.name),
                picture,
                pixels: None,
            })
            .collect();
        let none = null_mut();
        let mut state = Box::new(Self {
            hwnd,
            theme: win32::system_theme(),
            dpi: 96,
            fonts: Fonts {
                body: none,
                bold: none,
                title: none,
            },
            all,
            chosen: 0,
            name: label(IDC_NAME),
            status: label(IDC_STATUS),
            desktop: button(IDC_DESKTOP, "Use on desktop"),
            lock: button(IDC_LOCK, "Use on lock screen"),
            back: button(IDC_BACK, "Put mine back"),
            focus: none,
            busy: false,
        });
        state.fit();
        state.refresh_theme();
        state.choose(0);
        state.enable();
        if state.all.len() == 1 {
            state.say("The photos are not here. Run Setup's repair.");
        }
        state.load();
        state
    }

    /// Reads the photos beside the window, so it opens at once.
    fn load(&self) {
        let files: Vec<_> = self.all.iter().map(|s| s.picture.file.clone()).collect();
        let window = self.hwnd as isize;
        std::thread::spawn(move || {
            let Ok(_com) = wallpaper::Com32::start() else {
                return;
            };
            for (index, file) in files.iter().enumerate() {
                let (width, height) = (KEPT.0 as usize, KEPT.1 as usize);
                let pixels = match file {
                    Some(file) => photo::read(file, width as u32, height as u32).ok(),
                    None => {
                        let mut pixels = vec![0; width * height];
                        bloom(width, height).copy_to(&mut pixels);
                        Some(pixels)
                    }
                };
                if let Some(pixels) = pixels {
                    if !post(window, WM_PICTURE, index, pixels) {
                        return;
                    }
                }
            }
        });
    }

    /// Changes something in Windows, beside the window: it can take a while.
    fn change(&mut self, what: impl FnOnce() -> Result<String, String> + Send + 'static) {
        self.busy = true;
        self.enable();
        self.say("One moment");
        let window = self.hwnd as isize;
        std::thread::spawn(move || {
            let result = wallpaper::Com32::start().and_then(|_com| what());
            post(window, WM_DONE, 0, result);
        });
    }

    fn done(&mut self, result: Result<String, String>) {
        self.busy = false;
        self.enable();
        match result {
            Ok(words) => self.say(&words),
            Err(error) => self.say(&format!("Windows said no: {error}")),
        }
    }

    fn enable(&self) {
        let on = [
            (self.desktop, !self.busy),
            (self.lock, !self.busy),
            (self.back, !self.busy && wallpaper::changed()),
        ];
        // A button that turns off under the keyboard would swallow it.
        let focus = unsafe { GetFocus() };
        if on.iter().any(|(button, on)| *button == focus && !on) {
            win32::focus(self.all[self.chosen].button);
        }
        for (button, on) in on {
            unsafe {
                EnableWindow(button, i32::from(on));
                gdi::InvalidateRect(button, null(), 0);
            }
        }
    }

    fn say(&self, words: &str) {
        win32::set_text(self.status, words);
        unsafe {
            gdi::InvalidateRect(self.hwnd, &self.below(), 0);
        }
    }

    fn choose(&mut self, index: usize) {
        let old = std::mem::replace(&mut self.chosen, index);
        let picture = &self.all[index].picture;
        let by = |by: &String| format!("{}, photo by {by}", picture.name);
        let name = picture.by.as_ref().map_or(picture.name.clone(), by);
        win32::set_text(self.name, &name);
        unsafe {
            gdi::InvalidateRect(self.all[old].button, null(), 0);
            gdi::InvalidateRect(self.all[index].button, null(), 0);
            gdi::InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn command(&mut self, id: i32) {
        let picture = &self.all[self.chosen].picture;
        match id {
            IDC_DESKTOP | IDC_LOCK => {
                let picture = picture.clone();
                self.change(move || {
                    let folder = wallpaper::folder()?;
                    let file = ready(&picture, &folder.ours()).map_err(|e| e.to_string())?;
                    if id == IDC_DESKTOP {
                        wallpaper::use_on_desktop(&folder, &file)
                    } else {
                        wallpaper::use_on_lock_screen(&folder, &file)
                    }
                });
            }
            IDC_BACK => self.change(|| wallpaper::put_back(&wallpaper::folder()?)),
            _ if id >= IDC_PICTURE && ((id - IDC_PICTURE) as usize) < self.all.len() => {
                self.choose((id - IDC_PICTURE) as usize);
            }
            _ => {}
        }
    }

    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    fn area(&self, left: i32, top: i32, width: i32, height: i32) -> RECT {
        RECT {
            left: self.px(left),
            top: self.px(top),
            right: self.px(left + width),
            bottom: self.px(top + height),
        }
    }

    /// Where the name and the status are.
    fn below(&self) -> RECT {
        self.area(MARGIN, MARGIN + HIGH, WIDE, 76)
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
            let flags = ui::SWP_NOMOVE
                | ui::SWP_NOSIZE
                | ui::SWP_NOZORDER
                | ui::SWP_NOACTIVATE
                | ui::SWP_FRAMECHANGED;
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
        let (width, height) = (self.px(WIDTH) + across, self.px(HEIGHT) + down);
        let left = frame.left.min(work.right - width).max(work.left);
        let top = frame.top.min(work.bottom - height).max(work.top);
        let metrics = Metrics::standard();
        // The size is in pixels already, so the font is not scaled again.
        let font = |size: i32, bold| win32::create_font(96, self.px(size), bold);
        let fonts = Fonts {
            body: font(metrics.font_body, false),
            bold: font(metrics.font_body, true),
            title: font(metrics.font_title, true),
        };
        delete_fonts(&std::mem::replace(&mut self.fonts, fonts));
        self.layout();
        unsafe {
            let flags = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
            ui::SetWindowPos(self.hwnd, null_mut(), left, top, width, height, flags);
        }
    }

    fn layout(&self) {
        let place = |hwnd: HWND, left: i32, top: i32, width: i32, height: i32| {
            let at = self.area(left, top, width, height);
            let (width, height) = (at.right - at.left, at.bottom - at.top);
            unsafe {
                ui::MoveWindow(hwnd, at.left, at.top, width, height, 1);
            }
        };
        // The window draws these words itself; the labels are for Narrator.
        place(self.name, 0, 0, 0, 0);
        place(self.status, 0, 0, 0, 0);
        let left = WIDTH - MARGIN - COLUMNS * STEP.0 + (STEP.0 - SMALL.0);
        for (index, shown) in (0..).zip(&self.all) {
            let (x, y) = (index % COLUMNS * STEP.0, index / COLUMNS * STEP.1);
            place(shown.button, left + x, MARGIN + y, SMALL.0, SMALL.1);
        }
        let top = HEIGHT - MARGIN - 48;
        place(self.desktop, MARGIN, top, 160, 48);
        place(self.lock, MARGIN + 172, top, 184, 48);
        place(self.back, MARGIN + WIDE - 148, top, 148, 48);
    }

    fn draw(&self, hdc: gdi::HDC) {
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        let Some(mut paint) = Canvas::new(client.right, client.bottom, self.theme, self.dpi) else {
            return;
        };
        let theme = self.theme;
        paint.fill(paint.all, theme.background);
        let big = self.area(MARGIN, MARGIN, WIDE, HIGH);
        match &self.all[self.chosen].pixels {
            Some(pixels) => paint.picture(big, pixels, KEPT.0, KEPT.1),
            None => paint.fill(big, theme.surface),
        }
        let line = self.area(MARGIN, MARGIN + HIGH + 12, WIDE, 28);
        let name = win32::window_text(self.name);
        paint.text(&name, line, self.fonts.title, theme.text, LEFT);
        let words = self.area(MARGIN, MARGIN + HIGH + 42, WIDE, 34);
        let status = win32::window_text(self.status);
        paint.lines(&status, words, self.fonts.body, theme.text_muted);
        paint.present(hdc, 0, 0);
    }

    fn draw_item(&self, item: &controls::DRAWITEMSTRUCT) {
        let behind = self.theme.background;
        let shown = self.all.iter().position(|s| s.button == item.hwndItem);
        let Some(index) = shown else {
            let look = match item.CtlID as i32 {
                IDC_DESKTOP => Look::Primary,
                IDC_LOCK => Look::Soft,
                _ => Look::Quiet,
            };
            let words = win32::window_text(item.hwndItem);
            let radius = Metrics::standard().radius;
            let face = canvas::button_face(item, look, radius, behind, self.theme, self.dpi);
            if let Some((mut paint, color)) = face {
                paint.text(&words, paint.all, self.fonts.bold, color, canvas::CENTER);
                paint.present(item.hDC, item.rcItem.left, item.rcItem.top);
            }
            return;
        };
        let all = item.rcItem;
        let Some(mut paint) = Canvas::new(all.right, all.bottom, self.theme, self.dpi) else {
            return;
        };
        paint.fill(paint.all, behind);
        let is = |state: u32| item.itemState & state != 0;
        let focused = is(controls::ODS_FOCUS) && !is(controls::ODS_NOFOCUSRECT);
        let ring = paint.px(2).max(1);
        if index == self.chosen {
            paint.fill(paint.all, self.theme.accent);
        }
        if focused {
            paint.fill(paint.all, self.theme.focus_ring);
        }
        let gap = inset(paint.all, ring);
        paint.fill(gap, behind);
        let small = inset(gap, ring);
        match &self.all[index].pixels {
            Some(pixels) => paint.picture(small, pixels, KEPT.0, KEPT.1),
            None => paint.fill(small, self.theme.surface),
        }
        paint.present(item.hDC, all.left, all.top);
    }

    fn refresh_theme(&mut self) {
        self.theme = win32::system_theme();
        canvas::blend_title_bar(self.hwnd, &self.theme);
        win32::invalidate_tree(self.hwnd);
    }
}

impl Drop for State {
    fn drop(&mut self) {
        delete_fonts(&self.fonts);
    }
}

fn delete_fonts(fonts: &Fonts) {
    for font in [fonts.body, fonts.bold, fonts.title] {
        unsafe {
            gdi::DeleteObject(font);
        }
    }
}

fn bloom(width: usize, height: usize) -> Paper {
    let mut paper = Paper::new(width, height);
    rose::still(&mut paper, &glyphs::make((height / 90).max(4)));
    paper
}

/// The picture as a file in our own folder, which stays when the app goes.
fn ready(picture: &Picture, folder: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    match &picture.file {
        Some(from) => {
            let to = folder.join(from.file_name().unwrap_or_default());
            std::fs::copy(from, &to)?;
            Ok(to)
        }
        None => {
            let (width, height) = flower::main_screen();
            // The size is in the name: Windows may keep an old one of the same name.
            let to = folder.join(format!("{} {width}x{height}.png", picture.name));
            std::fs::write(&to, bloom(width, height).png())?;
            Ok(to)
        }
    }
}

/// Hands `value` to the window. `false` when the window is gone.
fn post<T>(window: isize, message: u32, number: usize, value: T) -> bool {
    let value = Box::into_raw(Box::new(value));
    unsafe {
        let sent = ui::PostMessageW(window as HWND, message, number, value as isize) != 0;
        if !sent {
            drop(Box::from_raw(value));
        }
        sent
    }
}

unsafe fn state_of<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA) as *mut State).as_mut()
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
    let Some(state) = state_of(hwnd) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        WM_PICTURE => {
            state.all[wparam].pixels = Some(*Box::from_raw(lparam as *mut Vec<u32>));
            gdi::InvalidateRect(state.all[wparam].button, null(), 0);
            if wparam == state.chosen {
                gdi::InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_DONE => {
            state.done(*Box::from_raw(lparam as *mut Result<String, String>));
            0
        }
        ui::WM_DPICHANGED => {
            let suggested = &*(lparam as *const RECT);
            let flags = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE | ui::SWP_NOSIZE;
            let (left, top) = (suggested.left, suggested.top);
            ui::SetWindowPos(hwnd, null_mut(), left, top, 0, 0, flags);
            state.fit();
            win32::invalidate_tree(hwnd);
            0
        }
        ui::WM_ACTIVATE => {
            if wparam & 0xFFFF == ui::WA_INACTIVE as usize {
                state.focus = GetFocus();
            }
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        ui::WM_SETFOCUS => {
            let last = state.focus;
            let there = ui::GetParent(last) == hwnd;
            win32::focus(if there {
                last
            } else {
                state.all[state.chosen].button
            });
            0
        }
        ui::WM_COMMAND => {
            let (id, code) = ((wparam & 0xFFFF) as i32, (wparam >> 16) as u32);
            // Enter presses the button in focus.
            let id = if id == 1 {
                ui::GetDlgCtrlID(GetFocus())
            } else {
                id
            };
            if [ui::BN_CLICKED, ui::BN_DOUBLECLICKED].contains(&code) {
                state.command(id);
            }
            0
        }
        ui::WM_DRAWITEM => {
            state.draw_item(&*(lparam as *const controls::DRAWITEMSTRUCT));
            1
        }
        // Painting covers everything, so there is nothing to erase.
        ui::WM_ERASEBKGND => 1,
        ui::WM_PAINT => {
            let mut paint = gdi::PAINTSTRUCT::default();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            state.draw(hdc);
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
