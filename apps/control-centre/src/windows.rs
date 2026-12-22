#![allow(unsafe_code)]

use crate::draw::{inset, text_width, Painter};
use audio_core::{ApplicationVolume, AudioBackend, AudioResult, Volume, WindowsAudioBackend};
use control_centre_core::{
    capture_layout, connection_text, layout_path, layouts, save_layout, set_theme, theme, THEMES,
};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::{colorref, Metrics};
use settings::PerUserConfigBackend;
use std::cell::Cell;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows_sys::Win32::Graphics::Dwm as dwm;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::Threading as threading;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetCapture, GetFocus};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;
use workspaces_core::{apply, DenyList, History, Outcome, WindowsDesktop, Workspace};

const CLASS: &str = "LyfeOS.ControlCentre.Window";
// shortcut: six apps making sound at once, add scrolling when that is too few.
const MIXER_ROWS: usize = 6;
const WIDTH: i32 = 500;
/// Saved layouts shown at a time; "Show more" turns the page.
const TILES: usize = 3;
const ICON: i32 = 20;
const IDLE: &str = "Esc closes this window";
const TIMER: usize = 1;

// WM_USER; windows-sys leaves this one out.
const TBM_GETPOS: u32 = ui::WM_USER;
// Label styles, from winuser.h.
const SS_RIGHT: u32 = 0x2;
const SS_NOPREFIX: u32 = 0x80;
const SS_ENDELLIPSIS: u32 = 0x4000;

const IDC_STATIC: i32 = 100;
const IDC_MUTE: i32 = 200;
const IDC_SLIDER: i32 = 300;
const IDC_THEME: i32 = 400;
const IDC_LAYOUT: i32 = 500;
const IDC_MORE: i32 = 510;
const IDC_UNDO: i32 = 511;
const IDC_NAME: i32 = 512;
const IDC_SAVE: i32 = 513;
const IDC_SOUND: i32 = 600;
const IDC_NETWORK: i32 = 601;
const IDC_SETTINGS: i32 = 602;

struct MixerRow {
    name: HWND,
    slider: HWND,
    percent: HWND,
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
    /// One for each application; null when it has none.
    icons: Vec<ui::HICON>,
    title: HWND,
    settings: HWND,
    connection: HWND,
    online: bool,
    network: HWND,
    volume_title: HWND,
    device: HWND,
    mixer: HWND,
    /// Says why there are no sliders.
    volume_note: HWND,
    theme_title: HWND,
    themes: Vec<HWND>,
    theme: String,
    layouts_title: HWND,
    layouts_note: HWND,
    more: HWND,
    undo: HWND,
    tiles: Vec<HWND>,
    page: usize,
    name_label: HWND,
    name: HWND,
    save: HWND,
    status: HWND,
    /// Where `layout` put the parts that the window itself paints.
    dot: Cell<RECT>,
    cards: Cell<[RECT; 3]>,
    icon_places: Cell<[RECT; MIXER_ROWS]>,
    field: Cell<RECT>,
    layouts: Vec<Workspace>,
    desktop: WindowsDesktop,
    deny: DenyList,
    history: History,
    brushes: Brushes,
    font: gdi::HFONT,
    heading_font: gdi::HFONT,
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
    let hwnd = class.create("Control Centre", WIDTH, 660, null())?;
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
        let label = |text: &str| {
            let hwnd = win32::static_control(hwnd, IDC_STATIC, text, 0, 0, 1, 1);
            add_style(hwnd, SS_NOPREFIX | SS_ENDELLIPSIS);
            hwnd
        };
        let button = |id: i32, text: &str| win32::button(hwnd, id, text, 0, 0, 1, 1);
        let title = label("Control Centre");
        let settings = button(
            IDC_SETTINGS,
            if settings_app.is_some() {
                "All settings"
            } else {
                "Windows settings"
            },
        );
        let connection = label("");
        let network = button(IDC_NETWORK, "Network settings");
        let volume_title = label("Sound");
        let device = label("");
        let mixer = button(IDC_SOUND, "Sound settings");
        let volume_note = label("");
        // Each slider follows its name, which is how Narrator names it.
        let rows = (0..MIXER_ROWS as i32)
            .map(|index| {
                let row = MixerRow {
                    name: label(""),
                    slider: slider(hwnd, IDC_SLIDER + index),
                    percent: label(""),
                    mute: button(IDC_MUTE + index, "Mute"),
                };
                add_style(row.percent, SS_RIGHT);
                row
            })
            .collect();
        let theme_title = label("Theme");
        let themes = (0..)
            .zip(THEMES)
            .map(|(index, (_, text))| button(IDC_THEME + index, text))
            .collect();
        let layouts_title = label("Window layouts");
        let layouts_note = label("");
        let more = button(IDC_MORE, "Show more");
        let undo = button(IDC_UNDO, "Undo");
        let tiles = (0..TILES as i32)
            .map(|index| button(IDC_LAYOUT + index, ""))
            .collect();
        // Just before the box, so Narrator reads it as the box's name.
        let name_label = label("Save open windows as");
        // No border of its own: the window draws the box around it.
        let style = ui::WS_VISIBLE | ui::ES_AUTOHSCROLL as u32;
        let name = child(hwnd, IDC_NAME, "Edit", style);
        let save = button(IDC_SAVE, "Save");
        let status = label(IDLE);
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
            icons: Vec::new(),
            title,
            settings,
            connection,
            online: false,
            network,
            volume_title,
            device,
            mixer,
            volume_note,
            theme_title,
            themes,
            theme: String::new(),
            layouts_title,
            layouts_note,
            more,
            undo,
            tiles,
            page: 0,
            name_label,
            name,
            save,
            status,
            dot: Cell::default(),
            cards: Cell::default(),
            icon_places: Cell::default(),
            field: Cell::default(),
            layouts: Vec::new(),
            desktop: WindowsDesktop::new(),
            deny,
            history: History::default(),
            brushes: Brushes::new(),
            font: null_mut(),
            heading_font: null_mut(),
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
        let old = [self.font, self.heading_font, self.title_font];
        self.font = win32::create_font(dpi, metrics.font_body, false);
        self.heading_font = win32::create_font(dpi, metrics.font_body, true);
        self.title_font = win32::create_font(dpi, metrics.font_title, true);
        unsafe {
            ui::EnumChildWindows(self.hwnd, Some(set_child_font), self.font as isize);
        }
        for heading in [self.volume_title, self.theme_title, self.layouts_title] {
            win32::set_font(heading, self.heading_font);
        }
        win32::set_font(self.title, self.title_font);
        for font in old {
            unsafe {
                gdi::DeleteObject(font);
            }
        }
    }

    fn painter(&self) -> Painter {
        Painter {
            theme: self.brushes.theme(),
            dpi: unsafe { GetDpiForWindow(self.hwnd) }.max(96),
        }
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
        let read = self.audio.as_ref().ok().and_then(|audio| {
            let outputs = audio.output_devices().ok()?;
            let Some(id) = outputs.default_output_id else {
                return Some((None, Vec::new()));
            };
            let applications = audio.applications(&id).ok()?;
            let device = outputs.devices.into_iter().find(|device| device.id == id);
            let device = device.map(|device| device.name).unwrap_or_default();
            Some((Some(device), applications))
        });
        let (note, device, mut applications) = match read {
            Some((Some(device), applications)) => (
                "Nothing is playing. Apps show up here while they make sound.",
                device,
                applications,
            ),
            Some((None, _)) => (
                "No speakers or headphones are connected.",
                String::new(),
                Vec::new(),
            ),
            None => (
                "Windows did not share its sound levels.",
                String::new(),
                Vec::new(),
            ),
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
        change_text(self.volume_note, note);
        change_text(self.device, &device);
        if applications == self.applications {
            return;
        }
        let rows_changed = applications.len() != self.applications.len();
        let ids = |list: &[ApplicationVolume]| -> Vec<u32> {
            list.iter().map(|app| app.id.process_id()).collect()
        };
        let apps_changed = ids(&applications) != ids(&self.applications);
        self.applications = applications;
        if apps_changed {
            self.load_icons();
        }
        for (index, row) in self.rows.iter().enumerate() {
            let application = self.applications.get(index);
            if let Some(application) = application {
                win32::set_text(row.name, &application.display_name);
                let percent = (application.volume.get() * 100.0).round() as isize;
                unsafe {
                    ui::SendMessageW(row.slider, controls::TBM_SETPOS, 1, percent);
                }
                win32::set_text(row.percent, &format!("{percent}%"));
                let mute = if application.muted { "Unmute" } else { "Mute" };
                win32::set_text(row.mute, mute);
            }
            for control in [row.name, row.slider, row.percent, row.mute] {
                show(control, application.is_some());
            }
        }
        if rows_changed {
            show(self.volume_note, self.applications.is_empty());
            self.fit_window();
        }
        win32::invalidate_tree(self.hwnd);
    }

    fn load_icons(&mut self) {
        destroy_icons(&mut self.icons);
        let size = Metrics::scale(ICON, self.painter().dpi);
        self.icons = self
            .applications
            .iter()
            .map(|app| app_icon(app.id.process_id(), size))
            .collect();
    }

    fn set_volume(&mut self, slider: HWND) {
        let Some(index) = self.rows.iter().position(|row| row.slider == slider) else {
            return;
        };
        let (Some(application), Ok(audio)) = (self.applications.get_mut(index), &self.audio) else {
            return;
        };
        let position = unsafe {
            // All of it: Windows repaints only the knob by itself.
            gdi::InvalidateRect(slider, null(), 0);
            ui::SendMessageW(slider, TBM_GETPOS, 0, 0)
        };
        let Ok(volume) = Volume::new(position as f32 / 100.0) else {
            return;
        };
        match audio.set_application_volume(&application.id, volume) {
            Ok(()) => {
                application.volume = volume;
                win32::set_text(self.rows[index].percent, &format!("{position}%"));
            }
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
        let corners = dwm::DWMWCP_ROUND;
        let dark = i32::from(self.brushes.theme().name != "light");
        unsafe {
            dwm::DwmSetWindowAttribute(
                self.hwnd,
                dwm::DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&raw const dark).cast(),
                size_of::<i32>() as u32,
            );
            // Windows 11 rounds the window itself; Windows 10 ignores this.
            dwm::DwmSetWindowAttribute(
                self.hwnd,
                dwm::DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const corners).cast(),
                size_of::<i32>() as u32,
            );
        }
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

    fn refresh_connection(&mut self) {
        let (text, online) = match network_diagnostics::connection() {
            Ok((adapters, connectivity)) => (
                connection_text(&adapters, connectivity),
                connectivity.has_internet(),
            ),
            Err(_) => ("Windows did not report the connection".into(), false),
        };
        change_text(self.connection, &text);
        if online != self.online {
            self.online = online;
            unsafe {
                gdi::InvalidateRect(self.hwnd, &self.dot.get(), 1);
            }
        }
    }

    fn refresh_layouts(&mut self) {
        let (layouts, problems) = layouts(&self.layouts_folder);
        self.layouts = layouts;
        let pages = self.layouts.len().div_ceil(TILES).max(1);
        self.page %= pages;
        let note = if self.layouts.is_empty() {
            "None saved yet"
        } else {
            "Click to restore"
        };
        change_text(self.layouts_note, note);
        for (index, tile) in self.tiles.iter().enumerate() {
            let layout = self.layouts.get(self.page * TILES + index);
            if let Some(layout) = layout {
                win32::set_text(*tile, &layout.name);
            }
            show(*tile, layout.is_some());
        }
        show(self.more, pages > 1);
        unsafe {
            EnableWindow(self.undo, i32::from(!self.history.is_empty()));
        }
        self.fit_window();
        win32::invalidate_tree(self.hwnd);
        if let Some(problem) = problems.first() {
            self.say(problem);
        }
    }

    fn apply_layout(&mut self, tile: usize) {
        let Some(layout) = self.layouts.get(self.page * TILES + tile) else {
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
        if let Some(index) = self.layouts.iter().position(|layout| layout.name == name) {
            self.page = index / TILES;
            self.refresh_layouts();
        }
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
            // Enter
            1 if unsafe { GetFocus() } == self.name => self.save_layout(),
            // Esc
            2 => unsafe {
                ui::DestroyWindow(self.hwnd);
            },
            IDC_MUTE..IDC_SLIDER => self.toggle_mute((id - IDC_MUTE) as usize),
            IDC_THEME..IDC_LAYOUT => self.choose_theme((id - IDC_THEME) as usize),
            IDC_LAYOUT..IDC_MORE => self.apply_layout((id - IDC_LAYOUT) as usize),
            IDC_MORE => {
                self.page += 1;
                self.refresh_layouts();
            }
            IDC_UNDO => self.undo_layout(),
            IDC_NAME if [ui::EN_SETFOCUS, ui::EN_KILLFOCUS].contains(&notification) => unsafe {
                gdi::InvalidateRect(self.hwnd, &self.field.get(), 1);
            },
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
        let place = |hwnd: HWND, x: i32, y: i32, width: i32, height: i32| unsafe {
            ui::MoveWindow(hwnd, x, y, width, height, 1);
        };
        let (left, right) = (padding, client.right - padding);
        // Words that act, ending at `right`. Returns where they start.
        let link = |hwnd: HWND, right: i32, y: i32, height: i32| {
            let width = text_width(hwnd, self.font) + 2 * gap;
            place(hwnd, right + gap - width, y, width, height);
            right - width
        };
        let row = |controls: &[HWND], left: i32, right: i32, y: i32, height: i32| {
            let count = controls.len() as i32;
            // From the edges, so the last one always ends exactly at `right`.
            let edge = |index: i32| left + index * (right - left + gap) / count;
            for (index, control) in (0..).zip(controls) {
                let width = edge(index + 1) - gap - edge(index);
                place(*control, edge(index), y, width, height);
            }
        };
        let small = scale(24);

        let mut y = scale(12);
        let end = link(self.settings, right, y + scale(4), small);
        place(self.title, left, y, end - left, line);
        y += line;
        let dot = scale(10);
        self.dot.set(RECT {
            left,
            top: y + (small - dot) / 2,
            right: left + dot,
            bottom: y + (small - dot) / 2 + dot,
        });
        let end = link(self.network, right, y, small);
        let start = left + dot + gap;
        place(self.connection, start, y, end - start, small);
        y += small + scale(12);

        // Everything below sits in cards, one step further in.
        let (outer_left, outer_right) = (left, right);
        let (left, right) = (left + padding, right - padding);
        let heading = |title: HWND, note: HWND, width: i32, y: i32, end: i32| {
            place(title, left, y, width, small);
            let start = left + width + gap;
            place(note, start, y, end - start, small);
        };
        let width = |title: HWND| text_width(title, self.heading_font) + scale(2);
        let inside = scale(12);
        let mut top = y;
        let mut card = |y: &mut i32| {
            let bottom = *y + padding;
            let rect = RECT {
                left: outer_left,
                top,
                right: outer_right,
                bottom,
            };
            top = bottom + inside;
            *y = top + inside;
            rect
        };

        y += inside;
        let end = link(self.mixer, right, y, small);
        heading(
            self.volume_title,
            self.device,
            width(self.volume_title),
            y,
            end,
        );
        y += small + gap / 2;
        let (name, percent, mute) = (scale(104), scale(44), scale(76));
        let icon = scale(ICON);
        let mut icon_places = self.icon_places.get();
        for (index, row) in self.rows[..self.applications.len()].iter().enumerate() {
            y += if index == 0 { gap / 2 } else { gap };
            let end = right - mute;
            place(row.name, left, y, name, line);
            place(row.mute, end, y, mute, line);
            place(row.percent, end - padding - percent, y, percent, line);
            let start = left + name + gap / 2;
            icon_places[index] = RECT {
                left: start,
                top: y + (line - icon) / 2,
                right: start + icon,
                bottom: y + (line - icon) / 2 + icon,
            };
            let start = start + icon + inside;
            place(row.slider, start, y, end - padding - percent - start, line);
            y += line;
        }
        self.icon_places.set(icon_places);
        if self.applications.is_empty() {
            place(self.volume_note, left, y, right - left, small);
            y += small;
        }
        let sound = card(&mut y);

        place(self.theme_title, left, y, right - left, small);
        y += small + gap;
        let tile = scale(84);
        row(&self.themes, left, right, y, tile);
        y += tile;
        let theme = card(&mut y);

        let mut end = link(self.undo, right, y, small);
        if self.layouts.len() > TILES {
            end = link(self.more, end, y, small);
        }
        let title = width(self.layouts_title);
        heading(self.layouts_title, self.layouts_note, title, y, end);
        y += small + gap;
        if !self.layouts.is_empty() {
            let tile = scale(104);
            row(&self.tiles, left, right, y, tile);
            y += tile + inside;
        }
        let label = text_width(self.name_label, self.font) + inside;
        place(self.name_label, left, y, label, line);
        let save = scale(76);
        place(self.save, right - save, y, save, line);
        let field = RECT {
            left: left + label,
            top: y,
            right: right - save - gap,
            bottom: y + line,
        };
        self.field.set(field);
        let edit = inset(field, scale(6));
        let (width, height) = (edit.right - edit.left, edit.bottom - edit.top);
        place(
            self.name,
            edit.left + scale(4),
            edit.top,
            width - scale(8),
            height,
        );
        y += line;
        self.cards.set([sound, theme, card(&mut y)]);

        y -= inside + gap / 2;
        place(self.status, outer_left, y, outer_right - outer_left, small);
        unsafe {
            gdi::InvalidateRect(self.hwnd, null(), 1);
        }
        y + small + gap
    }

    /// Paint a button in its own style.
    fn draw_item(&self, item: &controls::DRAWITEMSTRUCT) {
        let paint = self.painter();
        let hwnd = item.hwndItem;
        if let Some(index) = self.themes.iter().position(|tile| *tile == hwnd) {
            paint.theme_tile(item, index, THEMES[index].0 == self.theme);
        } else if let Some(index) = self.tiles.iter().position(|tile| *tile == hwnd) {
            if let Some(layout) = self.layouts.get(self.page * TILES + index) {
                paint.layout_tile(item, layout);
            }
        } else if [self.settings, self.network].contains(&hwnd) {
            paint.link(item, paint.theme.background);
        } else if [self.mixer, self.more, self.undo].contains(&hwnd) {
            paint.link(item, paint.theme.surface);
        } else {
            paint.button(item, hwnd == self.save);
        }
    }

    fn draw_background(&self, hdc: gdi::HDC) {
        let paint = self.painter();
        paint.dot(hdc, self.dot.get(), self.online);
        for card in self.cards.get() {
            paint.card(hdc, card);
        }
        let apps = self.applications.iter().zip(&self.icons);
        for ((app, icon), place) in apps.zip(self.icon_places.get()) {
            paint.app_icon(hdc, place, *icon, &app.display_name, self.font);
        }
        paint.field(hdc, self.field.get(), unsafe { GetFocus() } == self.name);
    }

    fn fit_window(&self) {
        let height = self.layout();
        let mut frame = RECT::default();
        let mut client = RECT::default();
        unsafe {
            ui::GetWindowRect(self.hwnd, &mut frame);
            ui::GetClientRect(self.hwnd, &mut client);
            let border = (frame.bottom - frame.top) - (client.bottom - client.top);
            let height = height + border;
            // Move up rather than run off the bottom of the screen.
            // shortcut: no scrolling, add it if six apps at 150% scaling matter.
            let mut screen = gdi::MONITORINFO {
                cbSize: size_of::<gdi::MONITORINFO>() as u32,
                ..Default::default()
            };
            let monitor = gdi::MonitorFromWindow(self.hwnd, gdi::MONITOR_DEFAULTTONEAREST);
            let mut top = frame.top;
            if ui::IsIconic(self.hwnd) == 0 && gdi::GetMonitorInfoW(monitor, &mut screen) != 0 {
                top = top
                    .min(screen.rcWork.bottom - height)
                    .max(screen.rcWork.top);
            }
            ui::SetWindowPos(
                self.hwnd,
                null_mut(),
                frame.left,
                top,
                frame.right - frame.left,
                height,
                ui::SWP_NOZORDER | ui::SWP_NOACTIVATE,
            );
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        destroy_icons(&mut self.icons);
        unsafe {
            gdi::DeleteObject(self.font);
            gdi::DeleteObject(self.heading_font);
            gdi::DeleteObject(self.title_font);
        }
    }
}

fn add_style(hwnd: HWND, style: u32) {
    unsafe {
        let old = ui::GetWindowLongPtrW(hwnd, ui::GWL_STYLE);
        ui::SetWindowLongPtrW(hwnd, ui::GWL_STYLE, old | style as isize);
    }
}

fn show(hwnd: HWND, visible: bool) {
    unsafe {
        ui::ShowWindow(hwnd, if visible { ui::SW_SHOWNA } else { ui::SW_HIDE });
    }
}

/// Only when it is new, so nothing flickers and Narrator stays quiet.
fn change_text(hwnd: HWND, text: &str) {
    if win32::window_text(hwnd) != text {
        win32::set_text(hwnd, text);
    }
}

fn slider(parent: HWND, id: i32) -> HWND {
    let hwnd = child(parent, id, "msctls_trackbar32", controls::TBS_NOTICKS);
    unsafe {
        ui::SendMessageW(hwnd, controls::TBM_SETRANGEMAX, 1, 100);
        ui::SendMessageW(hwnd, controls::TBM_SETPAGESIZE, 0, 10);
    }
    hwnd
}

fn child(parent: HWND, id: i32, class: &str, style: u32) -> HWND {
    let class = win32::wide(class);
    unsafe {
        ui::CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            ui::WS_CHILD | ui::WS_TABSTOP | style,
            0,
            0,
            1,
            1,
            parent,
            id as isize as ui::HMENU,
            null_mut(),
            null(),
        )
    }
}

/// "firefox" for a process that gave its sound no name.
fn process_name(process: u32) -> Option<String> {
    let path = process_path(process)?;
    Some(path.file_stem()?.to_string_lossy().into_owned())
}

/// The app's own icon, or null. Some Store apps keep it outside the program.
fn app_icon(process: u32, size: i32) -> ui::HICON {
    let mut icon = null_mut();
    let Some(path) = process_path(process) else {
        return icon;
    };
    let path = win32::wide(&path.to_string_lossy());
    // The call takes a fixed-size name; a longer path has no icon.
    let mut name = [0u16; 260];
    if let Some(start) = name.get_mut(..path.len()) {
        start.copy_from_slice(&path);
        unsafe {
            ui::PrivateExtractIconsW(name.as_ptr(), 0, size, size, &mut icon, null_mut(), 1, 0);
        }
    }
    icon
}

fn destroy_icons(icons: &mut Vec<ui::HICON>) {
    for icon in icons.drain(..).filter(|icon| !icon.is_null()) {
        unsafe {
            ui::DestroyIcon(icon);
        }
    }
}

fn process_path(process: u32) -> Option<PathBuf> {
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
    Some(PathBuf::from(String::from_utf16_lossy(
        &path[..length as usize],
    )))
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
            state.load_icons();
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
            state.draw_item(item);
            1
        }
        ui::WM_NOTIFY => {
            let header = &*(lparam as *const controls::NMHDR);
            let row = state
                .rows
                .iter()
                .position(|row| row.slider == header.hwndFrom);
            let Some(index) = row.filter(|_| header.code == controls::NM_CUSTOMDRAW) else {
                return 0;
            };
            let draw = &*(lparam as *const controls::NMCUSTOMDRAW);
            if draw.dwDrawStage != controls::CDDS_PREPAINT {
                return controls::CDRF_DODEFAULT as isize;
            }
            let muted = state.applications.get(index).is_some_and(|app| app.muted);
            let slider = header.hwndFrom;
            state
                .painter()
                .slider(draw.hdc, slider, muted, GetFocus() == slider);
            controls::CDRF_SKIPDEFAULT as isize
        }
        // The box is a little larger than the field inside it.
        ui::WM_LBUTTONDOWN => {
            let (x, y) = (lparam as i16 as i32, (lparam >> 16) as i16 as i32);
            let field = state.field.get();
            if (field.left..field.right).contains(&x) && (field.top..field.bottom).contains(&y) {
                win32::focus(state.name);
            }
            0
        }
        ui::WM_CTLCOLOREDIT => {
            win32::static_colors(&state.brushes, wparam as gdi::HDC, true, false) as isize
        }
        ui::WM_CTLCOLORSTATIC => {
            let hwnd = lparam as HWND;
            let hdc = wparam as gdi::HDC;
            let muted = [
                state.device,
                state.volume_note,
                state.layouts_note,
                state.status,
            ];
            win32::static_colors(&state.brushes, hdc, false, muted.contains(&hwnd));
            let on_window = [state.title, state.connection, state.status].contains(&hwnd);
            let theme = state.brushes.theme();
            let behind = colorref(if on_window {
                theme.background
            } else {
                theme.surface
            });
            gdi::SetBkColor(hdc, behind);
            gdi::SetDCBrushColor(hdc, behind);
            gdi::GetStockObject(gdi::DC_BRUSH) as isize
        }
        ui::WM_ERASEBKGND => {
            let erased = win32::erase_background(hwnd, wparam as gdi::HDC, &state.brushes);
            state.draw_background(wparam as gdi::HDC);
            erased as isize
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
