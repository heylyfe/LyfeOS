#![allow(unsafe_code)]

use audio_core::{ApplicationVolume, AudioBackend, AudioResult, Volume, WindowsAudioBackend};
use control_centre_core::{
    capture_layout, connection_text, layout_path, layouts, save_layout, set_theme, theme, THEMES,
};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::Metrics;
use settings::PerUserConfigBackend;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::Threading as threading;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetCapture};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;
use workspaces_core::{apply, DenyList, History, Outcome, WindowsDesktop, Workspace};

const CLASS: &str = "LyfeOS.ControlCentre.Window";
// shortcut: six apps making sound at once, add scrolling when that is too few.
const MIXER_ROWS: usize = 6;
const WIDTH: i32 = 460;
const TIMER: usize = 1;

// WM_USER; windows-sys leaves this one out.
const TBM_GETPOS: u32 = ui::WM_USER;

const IDC_STATIC: i32 = 100;
const IDC_MUTE: i32 = 200;
const IDC_SLIDER: i32 = 300;
const IDC_THEME: i32 = 400;
const IDC_LAYOUTS: i32 = 500;
const IDC_APPLY: i32 = 501;
const IDC_UNDO: i32 = 502;
const IDC_NAME: i32 = 503;
const IDC_SAVE: i32 = 504;
const IDC_SOUND: i32 = 600;
const IDC_NETWORK: i32 = 601;
const IDC_SETTINGS: i32 = 602;

struct MixerRow {
    name: HWND,
    slider: HWND,
    mute: HWND,
}

struct State {
    hwnd: HWND,
    settings_file: PathBuf,
    layouts_folder: PathBuf,
    settings_app: Option<PathBuf>,
    audio: AudioResult<WindowsAudioBackend>,
    applications: Vec<ApplicationVolume>,
    rows: Vec<MixerRow>,
    volume_title: HWND,
    volume_note: HWND,
    theme_title: HWND,
    themes: Vec<HWND>,
    theme: String,
    connection_title: HWND,
    connection: HWND,
    layouts_title: HWND,
    layout_list: HWND,
    apply: HWND,
    undo: HWND,
    name_label: HWND,
    name: HWND,
    save: HWND,
    links: [HWND; 3],
    status: HWND,
    layouts: Vec<Workspace>,
    desktop: WindowsDesktop,
    deny: DenyList,
    history: History,
    brushes: Brushes,
    font: gdi::HFONT,
    title_font: gdi::HFONT,
}

pub fn run() -> Result<(), String> {
    let class_name = win32::wide(CLASS);
    let existing = unsafe { ui::FindWindowW(class_name.as_ptr(), null()) };
    if !existing.is_null() {
        unsafe {
            ui::ShowWindow(existing, ui::SW_RESTORE);
            ui::SetForegroundWindow(existing);
        }
        return Ok(());
    }
    unsafe {
        controls::InitCommonControlsEx(&controls::INITCOMMONCONTROLSEX {
            dwSize: size_of::<controls::INITCOMMONCONTROLSEX>() as u32,
            dwICC: controls::ICC_BAR_CLASSES,
        });
    }
    let class = AppClass::register(CLASS, IconKind::Controls, Some(window_proc))?;
    let hwnd = class.create("Control Centre", WIDTH, 640, null())?;
    unsafe {
        // Look every 2 seconds, and only while not minimised.
        ui::SetTimer(hwnd, TIMER, 2000, None);
    }
    win32::message_loop()
}

impl State {
    fn create(hwnd: HWND) -> Result<Box<Self>, String> {
        let folder = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .ok_or_else(|| format!("{name} is not set"))
        };
        let settings_app =
            setup_launcher::resolve(&folder("LOCALAPPDATA")?.join("Programs\\LyfeOS\\settings"))
                .ok()
                .filter(|exe| exe.is_file());
        let label = |text: &str| win32::static_control(hwnd, IDC_STATIC, text, 0, 0, 1, 1);
        let button = |id: i32, text: &str| win32::button(hwnd, id, text, 0, 0, 1, 1);
        let volume_title = label("Volume");
        let volume_note = label("");
        // Each slider follows its name, which is how Narrator names it.
        let rows = (0..MIXER_ROWS as i32)
            .map(|index| MixerRow {
                name: label(""),
                slider: slider(hwnd, IDC_SLIDER + index),
                mute: button(IDC_MUTE + index, "Mute"),
            })
            .collect();
        let theme_title = label("Theme");
        let themes = (0..)
            .zip(THEMES)
            .map(|(index, (_, text))| button(IDC_THEME + index, text))
            .collect();
        let connection_title = label("Connection");
        let connection = label("");
        let layouts_title = label("Window layouts");
        let layout_list = win32::listbox(hwnd, IDC_LAYOUTS, 0, 0, 1, 1);
        let apply = button(IDC_APPLY, "Apply");
        let undo = button(IDC_UNDO, "Undo");
        // Just before the box, so Narrator reads it as the box's name.
        let name_label = label("New layout");
        let name = win32::edit(hwnd, IDC_NAME, "", 0, 0, 1, 1, false, false);
        let save = button(IDC_SAVE, "Save current");
        let links = [
            button(IDC_SOUND, "Sound"),
            button(IDC_NETWORK, "Network"),
            button(
                IDC_SETTINGS,
                if settings_app.is_some() {
                    "Settings"
                } else {
                    "Windows Settings"
                },
            ),
        ];
        let status = label("");
        let mut deny = DenyList::default();
        // This window is not part of the arrangement.
        deny.names.push("control-centre.exe".into());
        let mut state = Box::new(Self {
            hwnd,
            settings_file: PerUserConfigBackend::default_path()
                .map_err(|error| error.to_string())?,
            layouts_folder: folder("APPDATA")?.join("LyfeOS\\Workspaces"),
            settings_app,
            audio: WindowsAudioBackend::new(),
            applications: Vec::new(),
            rows,
            volume_title,
            volume_note,
            theme_title,
            themes,
            theme: String::new(),
            connection_title,
            connection,
            layouts_title,
            layout_list,
            apply,
            undo,
            name_label,
            name,
            save,
            links,
            status,
            layouts: Vec::new(),
            desktop: WindowsDesktop::new(),
            deny,
            history: History::default(),
            brushes: Brushes::new(),
            font: null_mut(),
            title_font: null_mut(),
        });
        state.set_fonts();
        state.refresh_theme();
        state.refresh_volume();
        state.refresh_connection();
        state.refresh_layouts();
        Ok(state)
    }

    fn set_fonts(&mut self) {
        let dpi = unsafe { GetDpiForWindow(self.hwnd) };
        let metrics = Metrics::standard();
        let old = (self.font, self.title_font);
        self.font = win32::create_font(dpi, metrics.font_body, false);
        self.title_font = win32::create_font(dpi, metrics.font_body, true);
        unsafe {
            ui::EnumChildWindows(self.hwnd, Some(set_child_font), self.font as isize);
        }
        for title in self.titles() {
            win32::set_font(title, self.title_font);
        }
        unsafe {
            gdi::DeleteObject(old.0);
            gdi::DeleteObject(old.1);
        }
    }

    fn titles(&self) -> [HWND; 4] {
        [
            self.volume_title,
            self.theme_title,
            self.connection_title,
            self.layouts_title,
        ]
    }

    fn say(&self, text: &str) {
        win32::set_text(self.status, text);
    }

    fn refresh_volume(&mut self) {
        // Not while a slider is being dragged.
        let dragging = unsafe { GetCapture() };
        if self.rows.iter().any(|row| row.slider == dragging) {
            return;
        }
        let read = self.audio.as_ref().map_err(|error| error.to_string());
        let read = read.and_then(|audio| {
            let outputs = audio.output_devices().map_err(|error| error.to_string())?;
            let Some(id) = outputs.default_output_id else {
                return Ok(("No sound output is connected".to_owned(), Vec::new()));
            };
            let applications = audio.applications(&id).map_err(|error| error.to_string())?;
            let device = outputs.devices.iter().find(|device| device.id == id);
            let device = device.map(|device| device.name.clone()).unwrap_or_default();
            Ok((device, applications))
        });
        let (note, mut applications) = match read {
            Ok((device, applications)) if applications.is_empty() && !device.starts_with("No ") => {
                (format!("{device}: nothing is playing"), applications)
            }
            Ok(read) => read,
            Err(error) => (format!("Volume is unavailable: {error}"), Vec::new()),
        };
        for application in &mut applications {
            if application.display_name.starts_with('@') {
                application.display_name = "System sounds".into();
            } else if application.display_name.starts_with("Process ") {
                if let Some(name) = process_name(application.id.process_id()) {
                    application.display_name = name;
                }
            }
        }
        applications.sort_by_key(|application| application.display_name.to_lowercase());
        applications.truncate(MIXER_ROWS);
        if win32::window_text(self.volume_note) != note {
            win32::set_text(self.volume_note, &note);
        }
        if applications == self.applications {
            return;
        }
        let rows_changed = applications.len() != self.applications.len();
        self.applications = applications;
        for (index, row) in self.rows.iter().enumerate() {
            let application = self.applications.get(index);
            if let Some(application) = application {
                win32::set_text(row.name, &application.display_name);
                let percent = (application.volume.get() * 100.0).round() as isize;
                unsafe {
                    ui::SendMessageW(row.slider, controls::TBM_SETPOS, 1, percent);
                }
                let mute = if application.muted { "Unmute" } else { "Mute" };
                win32::set_text(row.mute, mute);
            }
            let show = if application.is_some() {
                ui::SW_SHOWNA
            } else {
                ui::SW_HIDE
            };
            for control in [row.name, row.slider, row.mute] {
                unsafe {
                    ui::ShowWindow(control, show);
                }
            }
        }
        if rows_changed {
            self.fit_window();
        }
        win32::invalidate_tree(self.hwnd);
    }

    fn set_volume(&mut self, slider: HWND) {
        let Some(index) = self.rows.iter().position(|row| row.slider == slider) else {
            return;
        };
        let (Some(application), Ok(audio)) = (self.applications.get_mut(index), &self.audio) else {
            return;
        };
        let position = unsafe { ui::SendMessageW(slider, TBM_GETPOS, 0, 0) };
        let Ok(volume) = Volume::new(position as f32 / 100.0) else {
            return;
        };
        match audio.set_application_volume(&application.id, volume) {
            Ok(()) => application.volume = volume,
            Err(error) => self.say(&format!("Volume did not change: {error}")),
        }
    }

    fn toggle_mute(&mut self, index: usize) {
        let (Some(application), Ok(audio)) = (self.applications.get(index), &self.audio) else {
            return;
        };
        if let Err(error) = audio.set_application_mute(&application.id, !application.muted) {
            self.say(&format!("Mute did not change: {error}"));
        }
        self.refresh_volume();
    }

    fn refresh_theme(&mut self) {
        match theme(&self.settings_file) {
            Ok(theme) => self.theme = theme,
            Err(error) => self.say(&format!("Settings could not be read: {error}")),
        }
        self.brushes.refresh();
        win32::invalidate_tree(self.hwnd);
    }

    fn choose_theme(&mut self, index: usize) {
        let Some((id, _)) = THEMES.get(index) else {
            return;
        };
        if let Err(error) = set_theme(&self.settings_file, id) {
            self.say(&format!("Theme was not saved: {error}"));
            return;
        }
        self.refresh_theme();
        unsafe {
            // Ask our own open windows, and nobody else's, to redraw.
            ui::EnumWindows(Some(tell_theme_changed), 0);
        }
    }

    fn refresh_connection(&self) {
        let text = match network_diagnostics::connection() {
            Ok((adapters, connectivity)) => connection_text(&adapters, connectivity),
            Err(error) => format!("Connection is unknown: {}", error.message),
        };
        if win32::window_text(self.connection) != text {
            win32::set_text(self.connection, &text);
        }
    }

    fn refresh_layouts(&mut self) {
        let (layouts, problems) = layouts(&self.layouts_folder);
        self.layouts = layouts;
        unsafe {
            let selected = ui::SendMessageW(self.layout_list, ui::LB_GETCURSEL, 0, 0).max(0);
            ui::SendMessageW(self.layout_list, ui::LB_RESETCONTENT, 0, 0);
            for layout in &self.layouts {
                let name = win32::wide(&layout.name);
                ui::SendMessageW(
                    self.layout_list,
                    ui::LB_ADDSTRING,
                    0,
                    name.as_ptr() as isize,
                );
            }
            ui::SendMessageW(self.layout_list, ui::LB_SETCURSEL, selected as usize, 0);
            EnableWindow(self.apply, i32::from(!self.layouts.is_empty()));
            EnableWindow(self.undo, i32::from(!self.history.is_empty()));
        }
        if let Some(problem) = problems.first() {
            self.say(problem);
        }
    }

    fn apply_layout(&mut self) {
        let selected = unsafe { ui::SendMessageW(self.layout_list, ui::LB_GETCURSEL, 0, 0) };
        let Some(layout) = usize::try_from(selected)
            .ok()
            .and_then(|index| self.layouts.get(index))
        else {
            self.say("Choose a layout first.");
            return;
        };
        let name = layout.name.clone();
        match apply(layout, &mut self.desktop, &self.deny) {
            Ok(report) => {
                let placed = report
                    .windows
                    .iter()
                    .filter(|window| matches!(window.outcome, Outcome::Placed { .. }))
                    .count();
                let left = report.windows.len() - placed;
                self.say(&match report.paused {
                    Some(reason) => format!("{}. Nothing was moved.", reason.label()),
                    None if report.windows.is_empty() => {
                        format!("None of the apps in {name} are open.")
                    }
                    None if left > 0 => format!("{name}: {placed} moved, {left} could not be."),
                    None => format!("{name}: {placed} moved."),
                });
                self.history.push(report.undo);
            }
            Err(error) => self.say(&format!("{name} was not applied: {error}")),
        }
        self.refresh_layouts();
    }

    fn undo_layout(&mut self) {
        let result = self.history.undo(&mut self.desktop, &self.deny);
        self.say(&match result {
            Ok(Some(_)) => "Windows are back where they were.".to_owned(),
            Ok(None) => "Nothing to undo.".to_owned(),
            Err(reason) => format!("{}. Nothing was moved.", reason.label()),
        });
        self.refresh_layouts();
    }

    fn save_layout(&mut self) {
        let name = win32::window_text(self.name).trim().to_owned();
        if name.is_empty() {
            self.say("Type a name for this layout first.");
            win32::focus(self.name);
            return;
        }
        if layout_path(&self.layouts_folder, &name).exists()
            && !self.confirm(&format!("Replace the layout {name}?"))
        {
            return;
        }
        let saved = capture_layout(&self.desktop, &name, &self.deny).and_then(|layout| {
            save_layout(&self.layouts_folder, &layout).map_err(|error| error.to_string())?;
            Ok(layout.rules.len())
        });
        match saved {
            Ok(apps) => {
                win32::set_text(self.name, "");
                let apps = if apps == 1 {
                    "1 app".to_owned()
                } else {
                    format!("{apps} apps")
                };
                self.say(&format!("Saved {name} with {apps}."));
            }
            Err(error) => self.say(&format!("{name} was not saved: {error}")),
        }
        self.refresh_layouts();
    }

    fn confirm(&self, question: &str) -> bool {
        let question = win32::wide(question);
        let title = win32::wide("Control Centre");
        let answer = unsafe {
            ui::MessageBoxW(
                self.hwnd,
                question.as_ptr(),
                title.as_ptr(),
                ui::MB_YESNO | ui::MB_ICONQUESTION | ui::MB_DEFBUTTON2,
            )
        };
        answer == ui::IDYES
    }

    fn open(&self, target: &str) {
        let target = win32::wide(target);
        let result = unsafe {
            ShellExecuteW(
                self.hwnd,
                null(),
                target.as_ptr(),
                null(),
                null(),
                ui::SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            self.say("Windows could not open that.");
        }
    }

    fn command(&mut self, id: i32, notification: u32) {
        match id {
            // Esc
            2 => unsafe {
                ui::DestroyWindow(self.hwnd);
            },
            IDC_MUTE..IDC_SLIDER => self.toggle_mute((id - IDC_MUTE) as usize),
            IDC_THEME..IDC_LAYOUTS => self.choose_theme((id - IDC_THEME) as usize),
            IDC_LAYOUTS if notification == ui::LBN_DBLCLK => self.apply_layout(),
            IDC_APPLY => self.apply_layout(),
            IDC_UNDO => self.undo_layout(),
            IDC_SAVE => self.save_layout(),
            IDC_SOUND => self.open("ms-settings:apps-volume"),
            IDC_NETWORK => self.open("ms-settings:network-status"),
            IDC_SETTINGS => match &self.settings_app {
                Some(exe) => self.open(&exe.to_string_lossy()),
                None => self.open("ms-settings:"),
            },
            _ => {}
        }
    }

    /// Place every control and return the height the window needs.
    fn layout(&self) -> i32 {
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let scale = |value| Metrics::scale(value, dpi);
        let metrics = Metrics::standard();
        let (padding, gap) = (scale(metrics.window_padding), scale(metrics.gap));
        let line = scale(metrics.control_height);
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        let width = client.right - 2 * padding;
        let mut y = padding;
        let place = |hwnd: HWND, x: i32, y: i32, width: i32, height: i32| unsafe {
            ui::MoveWindow(hwnd, padding + x, y, width, height, 1);
        };
        let row = |controls: &[HWND], y: i32| {
            let count = controls.len() as i32;
            let each = (width - gap * (count - 1)) / count;
            for (index, control) in (0..).zip(controls) {
                place(*control, index * (each + gap), y, each, line);
            }
        };

        let title = scale(88);
        place(self.volume_title, 0, y, title, line);
        place(self.volume_note, title, y, width - title, line);
        y += line;
        let (name, mute) = (scale(136), scale(80));
        for row in &self.rows[..self.applications.len()] {
            place(row.name, 0, y, name, line);
            place(row.slider, name, y, width - name - mute - gap, line);
            place(row.mute, width - mute, y, mute, line);
            y += line + gap;
        }
        y += gap;
        place(self.theme_title, 0, y, width, line);
        y += line;
        row(&self.themes, y);
        y += line + 2 * gap;
        place(self.connection_title, 0, y, title, line);
        place(self.connection, title, y, width - title, line);
        y += line + gap;
        place(self.layouts_title, 0, y, width, line);
        y += line;
        let (list, side) = (3 * line + gap, scale(120));
        place(self.layout_list, 0, y, width - side - gap, list);
        place(self.apply, width - side, y, side, line);
        place(self.undo, width - side, y + line + gap, side, line);
        y += list + gap;
        place(self.name_label, 0, y, title, line);
        place(self.name, title, y, width - title - side - gap, line);
        place(self.save, width - side, y, side, line);
        y += line + 2 * gap;
        row(&self.links, y);
        y += line + gap;
        place(self.status, 0, y, width, line);
        y + line + padding
    }

    fn fit_window(&self) {
        let height = self.layout();
        let mut frame = RECT::default();
        let mut client = RECT::default();
        unsafe {
            ui::GetWindowRect(self.hwnd, &mut frame);
            ui::GetClientRect(self.hwnd, &mut client);
            let border = (frame.bottom - frame.top) - (client.bottom - client.top);
            ui::SetWindowPos(
                self.hwnd,
                null_mut(),
                0,
                0,
                frame.right - frame.left,
                height + border,
                ui::SWP_NOMOVE | ui::SWP_NOZORDER | ui::SWP_NOACTIVATE,
            );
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

fn slider(parent: HWND, id: i32) -> HWND {
    let class = win32::wide("msctls_trackbar32");
    let name = win32::wide("");
    unsafe {
        let hwnd = ui::CreateWindowExW(
            0,
            class.as_ptr(),
            name.as_ptr(),
            ui::WS_CHILD | ui::WS_TABSTOP | controls::TBS_NOTICKS,
            0,
            0,
            1,
            1,
            parent,
            id as isize as ui::HMENU,
            null_mut(),
            null(),
        );
        ui::SendMessageW(hwnd, controls::TBM_SETRANGEMAX, 1, 100);
        ui::SendMessageW(hwnd, controls::TBM_SETPAGESIZE, 0, 10);
        hwnd
    }
}

/// "firefox" for a process that gave its sound no name.
fn process_name(process: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    unsafe {
        let handle =
            threading::OpenProcess(threading::PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return None;
        }
        let found =
            threading::QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length);
        CloseHandle(handle);
        if found == 0 {
            return None;
        }
    }
    let path = PathBuf::from(String::from_utf16_lossy(&path[..length as usize]));
    Some(path.file_stem()?.to_string_lossy().into_owned())
}

unsafe extern "system" fn set_child_font(hwnd: HWND, font: isize) -> i32 {
    win32::set_font(hwnd, font as gdi::HFONT);
    1
}

unsafe extern "system" fn tell_theme_changed(hwnd: HWND, _: isize) -> i32 {
    let mut class = [0u16; 64];
    let length = ui::GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
    if String::from_utf16_lossy(&class[..length.max(0) as usize]).starts_with("LyfeOS") {
        ui::PostMessageW(hwnd, ui::WM_SETTINGCHANGE, 0, 0);
    }
    1
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let state = (ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA) as *mut State).as_mut();
    if message == ui::WM_CREATE {
        return match State::create(hwnd) {
            Ok(state) => {
                let state = Box::into_raw(state);
                ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, state as isize);
                (*state).fit_window();
                0
            }
            Err(error) => {
                win32::show_error(hwnd, &error);
                -1
            }
        };
    }
    let Some(state) = state else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_SIZE => {
            state.layout();
            0
        }
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd).max(96);
            info.ptMinTrackSize.x = Metrics::scale(WIDTH, dpi);
            0
        }
        ui::WM_DPICHANGED => {
            let suggested = &*(lparam as *const RECT);
            ui::SetWindowPos(
                hwnd,
                null_mut(),
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                ui::SWP_NOZORDER | ui::SWP_NOACTIVATE,
            );
            state.set_fonts();
            state.fit_window();
            0
        }
        ui::WM_TIMER => {
            if ui::IsIconic(hwnd) == 0 {
                state.refresh_volume();
                state.refresh_connection();
            }
            0
        }
        ui::WM_HSCROLL => {
            state.set_volume(lparam as HWND);
            0
        }
        ui::WM_COMMAND => {
            state.command((wparam & 0xFFFF) as i32, (wparam >> 16) as u32);
            0
        }
        ui::WM_DRAWITEM => {
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            let active = state
                .themes
                .iter()
                .zip(THEMES)
                .any(|(button, (id, _))| *button == item.hwndItem && id == state.theme);
            win32::draw_button(item, &state.brushes, GetDpiForWindow(hwnd), false, active);
            1
        }
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORLISTBOX => {
            win32::static_colors(&state.brushes, wparam as gdi::HDC, true, false) as isize
        }
        ui::WM_CTLCOLORSTATIC => {
            let muted = [state.volume_note, state.status].contains(&(lparam as HWND));
            win32::static_colors(&state.brushes, wparam as gdi::HDC, false, muted) as isize
        }
        ui::WM_ERASEBKGND => {
            win32::erase_background(hwnd, wparam as gdi::HDC, &state.brushes) as isize
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => {
            state.refresh_theme();
            0
        }
        ui::WM_DESTROY => {
            ui::KillTimer(hwnd, TIMER);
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
