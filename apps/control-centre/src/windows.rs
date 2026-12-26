#![allow(unsafe_code)]

use crate::draw::{buffered, inset, text_width, Painter, RoundButton};
use crate::icons::Icon;
use crate::radios::{self, Kind, Request, Switch};
use crate::screens::{self, Screens};
use audio_core::{
    ApplicationVolume, AudioBackend, AudioResult, MainDevice, MainLevel, Volume,
    WindowsAudioBackend,
};
use control_centre_core::{
    connection_text, game_label, game_mode, layouts, performance_mode, save_layout, set_game_mode,
    set_performance_mode, set_theme, slider_position, theme, THEMES,
};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::{colorref, Metrics, UiTheme};
use settings::{PerUserConfigBackend, PERFORMANCE_MODES};
use std::cell::Cell;
use std::mem::size_of;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows_sys::Win32::Graphics::Dwm as dwm;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::Threading as threading;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetCapture, GetFocus, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent,
    TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;
use workspaces_core::{
    apply, capture_places, setup_path, DenyList, History, Outcome, WindowsDesktop, Workspace,
};

const CLASS: &str = "LyfeOS.ControlCentre.Window";
// shortcut: six apps making sound at once, add scrolling when that is too few.
const MIXER_ROWS: usize = 6;
const WIDTH: i32 = 500;
const WIDE: i32 = 968;
/// Saved layouts shown at a time; "Show more" turns the page.
const TILES: usize = 3;
const ICON: i32 = 20;
/// The circle of a round button.
const ROUND: i32 = 48;
const WIFI_PAGE: &str = "ms-settings:network-wifi";
const BLUETOOTH_PAGE: &str = "ms-settings:bluetooth";
const IDLE: &str = "Esc closes this window";
const TIMER: usize = 1;

// WM_USER; windows-sys leaves this one out.
const TBM_GETPOS: u32 = ui::WM_USER;
/// News from Session, after 1 to 3 in `radios` and `screens`.
const WM_SESSION: u32 = ui::WM_APP + 4;
// Label styles, from winuser.h.
const SS_RIGHT: u32 = 0x2;
const SS_NOPREFIX: u32 = 0x80;
const SS_ENDELLIPSIS: u32 = 0x4000;

const IDC_STATIC: i32 = 100;
const IDC_MUTE: i32 = 200;
const IDC_SLIDER: i32 = 300;
const IDC_MAIN_MUTE: i32 = 700;
const IDC_MAIN: i32 = 701;
const IDC_BRIGHTNESS: i32 = 702;
const IDC_QUICK: i32 = 710;
const IDC_THEME: i32 = 400;
const IDC_LAYOUT: i32 = 500;
const IDC_MORE: i32 = 510;
const IDC_UNDO: i32 = 511;
const IDC_NAME: i32 = 512;
const IDC_SAVE: i32 = 513;
const IDC_SOUND: i32 = 600;
const IDC_NETWORK: i32 = 601;
const IDC_SETTINGS: i32 = 602;
const IDC_MODE: i32 = 610;

/// The round buttons, in order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quick {
    Microphone,
    DoNotDisturb,
    WiFi,
    Bluetooth,
    Game,
    Screenshot,
}

const QUICK: [Quick; 6] = [
    Quick::Microphone,
    Quick::DoNotDisturb,
    Quick::WiFi,
    Quick::Bluetooth,
    Quick::Game,
    Quick::Screenshot,
];

/// One for each of `PERFORMANCE_MODES`.
const MODE_ICONS: [Icon; 5] = [
    Icon::Normal,
    Icon::Game,
    Icon::Saver,
    Icon::Feather,
    Icon::Ai,
];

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
    screenshot_app: Option<PathBuf>,
    main: Option<MainLevel>,
    main_mute: HWND,
    main_slider: HWND,
    /// Hidden while no screen lets apps set its brightness.
    brightness: HWND,
    screens: Screens,
    quick: Vec<HWND>,
    /// Whether the microphone is live; `None` without one.
    microphone: Option<bool>,
    wifi: Switch,
    bluetooth: Switch,
    /// The saved choice: `auto`, `on` or `off`.
    game: String,
    radios: Sender<Request>,
    settings: HWND,
    connection: HWND,
    online: bool,
    network: HWND,
    volume_title: HWND,
    device: HWND,
    mixer: HWND,
    /// Says why there are no sliders.
    volume_note: HWND,
    mode_title: HWND,
    modes: Vec<HWND>,
    /// What the chosen mode does.
    mode_note: HWND,
    /// The saved mode.
    mode: String,
    session_app: Option<PathBuf>,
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
    /// Two columns, for screens too short for one.
    wide: Cell<bool>,
    /// Where `layout` put the parts that the window itself paints.
    dot: Cell<RECT>,
    sun: Cell<RECT>,
    cards: Cell<[RECT; 4]>,
    icon_places: Cell<[RECT; MIXER_ROWS]>,
    field: Cell<RECT>,
    layouts: Vec<Workspace>,
    desktop: WindowsDesktop,
    deny: DenyList,
    history: History,
    brushes: Brushes,
    /// The cards' colour, behind the labels on them.
    card_brush: gdi::HBRUSH,
    font: gdi::HFONT,
    heading_font: gdi::HFONT,
    small_font: gdi::HFONT,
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
    // For Game mode: the choice may change elsewhere, and games come and go.
    let window = hwnd as isize;
    session_core::listen(move |_| unsafe {
        ui::PostMessageW(window as HWND, WM_SESSION, 0, 0);
    });
    win32::message_loop()
}

impl State {
    fn create(hwnd: HWND) -> Result<Box<Self>, String> {
        let folder = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .ok_or_else(|| format!("{name} is not set"))
        };
        let programs = folder("LOCALAPPDATA")?.join("Programs\\LyfeOS");
        let installed = |app: &str| {
            let exe = setup_launcher::resolve(&programs.join(app)).ok()?;
            exe.is_file().then_some(exe)
        };
        let (settings_app, screenshot_app) = (installed("settings"), installed("screenshot"));
        let label = |text: &str| {
            let hwnd = win32::static_control(hwnd, IDC_STATIC, text, 0, 0, 1, 1);
            add_style(hwnd, SS_NOPREFIX | SS_ENDELLIPSIS);
            hwnd
        };
        let button = |id: i32, text: &str| {
            let hwnd = win32::button(hwnd, id, text, 0, 0, 1, 1);
            unsafe {
                SetWindowSubclass(hwnd, Some(button_proc), 0, 0);
            }
            hwnd
        };
        let main_mute = button(IDC_MAIN_MUTE, "");
        let main_label = label("Volume");
        show(main_label, false);
        let main_slider = slider(hwnd, IDC_MAIN);
        show(main_slider, true);
        let brightness_label = label("Brightness");
        show(brightness_label, false);
        let brightness = slider(hwnd, IDC_BRIGHTNESS);
        let quick = (0..QUICK.len() as i32)
            .map(|index| button(IDC_QUICK + index, ""))
            .collect();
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
        let mode_title = label("Mode");
        let modes = (0..)
            .zip(PERFORMANCE_MODES)
            .map(|(index, (_, text, _))| button(IDC_MODE + index, text))
            .collect();
        let mode_note = label("");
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
        let status = label(IDLE);
        let mut deny = DenyList::default();
        let brushes = Brushes::new();
        let card_brush = solid_brush(brushes.theme().surface);
        // This window is not part of the arrangement.
        deny.names.push("control-centre.exe".into());
        let mut state = Box::new(Self {
            hwnd,
            settings_file: PerUserConfigBackend::default_path()
                .map_err(|error| error.to_string())?,
            layouts_folder: workspaces_core::default_folder()?,
            settings_app,
            audio: WindowsAudioBackend::new(),
            applications: Vec::new(),
            rows,
            icons: Vec::new(),
            screenshot_app,
            main: None,
            main_mute,
            main_slider,
            brightness,
            screens: Screens::start(hwnd),
            quick,
            microphone: None,
            wifi: Switch::Unknown,
            bluetooth: Switch::Unknown,
            game: "auto".into(),
            radios: radios::start(hwnd),
            settings,
            connection,
            online: false,
            network,
            volume_title,
            device,
            mixer,
            volume_note,
            mode_title,
            modes,
            mode_note,
            mode: String::new(),
            session_app: installed("session"),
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
            wide: Cell::default(),
            dot: Cell::default(),
            sun: Cell::default(),
            cards: Cell::default(),
            icon_places: Cell::default(),
            field: Cell::default(),
            layouts: Vec::new(),
            desktop: WindowsDesktop::new(),
            deny,
            history: History::default(),
            brushes,
            card_brush,
            font: null_mut(),
            heading_font: null_mut(),
            small_font: null_mut(),
        });
        state.set_fonts();
        state.read_modes();
        state.refresh_theme();
        state.refresh_volume();
        state.refresh_main();
        state.refresh_connection();
        state.refresh_layouts();
        Ok(state)
    }

    fn set_fonts(&mut self) {
        let dpi = unsafe { GetDpiForWindow(self.hwnd) };
        let metrics = Metrics::standard();
        let old = [self.font, self.heading_font, self.small_font];
        self.font = win32::create_font(dpi, metrics.font_body, false);
        self.heading_font = win32::create_font(dpi, metrics.font_body, true);
        self.small_font = win32::create_font(dpi, metrics.font_small, false);
        unsafe {
            ui::EnumChildWindows(self.hwnd, Some(set_child_font), self.font as isize);
        }
        for heading in [
            self.volume_title,
            self.mode_title,
            self.theme_title,
            self.layouts_title,
        ] {
            win32::set_font(heading, self.heading_font);
        }
        for button in &self.quick {
            win32::set_font(*button, self.small_font);
        }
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
        // The icons are painted by the window, the knobs by the sliders. The
        // rest repaints itself when its text changes.
        unsafe {
            gdi::InvalidateRect(self.hwnd, null(), 1);
            for row in &self.rows {
                gdi::InvalidateRect(row.slider, null(), 0);
            }
        }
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

    /// The main volume, the microphone, and a question about the radios.
    fn refresh_main(&mut self) {
        let level = |device| {
            let audio = self.audio.as_ref().ok()?;
            audio.main_level(device).ok()?
        };
        let (main, microphone) = (level(MainDevice::Output), level(MainDevice::Microphone));
        self.microphone = microphone.map(|level| !level.muted);
        let dragging = unsafe { GetCapture() } == self.main_slider;
        if main != self.main && !dragging {
            self.main = main;
            let percent = main.map_or(0.0, |level| level.volume.get() * 100.0);
            unsafe {
                EnableWindow(self.main_slider, i32::from(main.is_some()));
                EnableWindow(self.main_mute, i32::from(main.is_some()));
                let percent = percent.round() as isize;
                ui::SendMessageW(self.main_slider, controls::TBM_SETPOS, 1, percent);
                gdi::InvalidateRect(self.main_slider, null(), 0);
                gdi::InvalidateRect(self.main_mute, null(), 0);
            }
        }
        let muted = self.main.is_some_and(|level| level.muted);
        let name = if muted {
            "Unmute all sound"
        } else {
            "Mute all sound"
        };
        change_text(self.main_mute, name);
        self.refresh_quick();
        // Fails only if the thread is gone; then the buttons open Settings.
        let _ = self.radios.send(None);
    }

    fn refresh_quick(&self) {
        for (button, quick) in self.quick.iter().zip(QUICK) {
            let face = self.quick_face(quick);
            if change_text(*button, face.label) {
                unsafe {
                    gdi::InvalidateRect(*button, null(), 0);
                }
            }
        }
    }

    fn quick_face(&self, quick: Quick) -> RoundButton {
        let face = |icon, label, lit| RoundButton {
            icon,
            label,
            lit,
            crossed: false,
            opens_settings: false,
        };
        let settings = |icon, label| RoundButton {
            opens_settings: true,
            ..face(icon, label, false)
        };
        let radio = |icon, state, labels: [&'static str; 3]| match state {
            Switch::On => face(icon, labels[0], true),
            Switch::Off => face(icon, labels[1], false),
            Switch::Unknown => settings(icon, labels[2]),
        };
        match quick {
            Quick::Microphone => match self.microphone {
                Some(true) => face(Icon::Microphone, "Mic on", true),
                Some(false) => RoundButton {
                    crossed: true,
                    ..face(Icon::Microphone, "Mic muted", false)
                },
                None => settings(Icon::Microphone, "No mic"),
            },
            // Windows gives apps no supported switch for this one.
            Quick::DoNotDisturb => settings(Icon::DoNotDisturb, "Do not disturb"),
            Quick::WiFi => {
                let labels = ["Wi-Fi on", "Wi-Fi off", "Wi-Fi"];
                radio(Icon::WiFi, self.wifi, labels)
            }
            Quick::Bluetooth => {
                let labels = ["Bluetooth on", "Bluetooth off", "Bluetooth"];
                radio(Icon::Bluetooth, self.bluetooth, labels)
            }
            Quick::Game => {
                let held = if self.holds_game() { "on" } else { &self.game };
                let (label, lit) = game_label(held, session_core::gaming());
                face(Icon::Game, label, lit)
            }
            Quick::Screenshot => face(Icon::Screenshot, "Screenshot", false),
        }
    }

    fn press_quick(&mut self, quick: Quick) {
        let radio = |kind, state, page| {
            let change = Some((kind, state == Switch::Off));
            if state == Switch::Unknown || self.radios.send(change).is_err() {
                self.open(page);
            }
        };
        match quick {
            Quick::Microphone => match (self.microphone, &self.audio) {
                (Some(live), Ok(audio)) => {
                    if audio.set_main_mute(MainDevice::Microphone, live).is_err() {
                        self.say("Windows did not change the microphone");
                    }
                    self.refresh_main();
                }
                _ => {
                    self.open("ms-settings:sound");
                }
            },
            Quick::DoNotDisturb => {
                self.open("ms-settings:notifications");
            }
            Quick::WiFi => radio(Kind::WiFi, self.wifi, WIFI_PAGE),
            Quick::Bluetooth => radio(Kind::Bluetooth, self.bluetooth, BLUETOOTH_PAGE),
            Quick::Game => self.press_game(),
            Quick::Screenshot => self.take_screenshot(),
        }
    }

    fn press_game(&mut self) {
        if self.game == "on" {
            // Settings can hold it on too. Off here means off.
            if let Err(error) = set_game_mode(&self.settings_file, "auto") {
                self.say(&format!("Game mode was not saved: {error}"));
            }
        }
        let on = self.holds_game();
        self.choose_mode(if on { "normal" } else { "gaming" });
    }

    fn holds_game(&self) -> bool {
        self.game == "on" || self.mode == "gaming"
    }

    /// Session does what the mode says, so it is started when it is not there.
    fn choose_mode(&mut self, mode: &str) {
        if let Err(error) = set_performance_mode(&self.settings_file, mode) {
            self.say(&format!("The mode was not saved: {error}"));
        } else if session_core::gaming().is_none() && mode != "normal" {
            let app = self.session_app.as_ref();
            if app.is_some_and(|exe| Command::new(exe).spawn().is_ok()) {
                self.say("Starting Session, which runs the modes");
            } else {
                self.say("Modes need Session. Add it with Setup");
            }
        }
        self.read_modes();
    }

    /// A mode is chosen, and Session is not there to do it.
    fn waits_for_session(&self) -> bool {
        self.mode != "normal" && session_core::gaming().is_none()
    }

    fn read_modes(&mut self) {
        let file = &self.settings_file;
        self.game = game_mode(file).unwrap_or_else(|_| "auto".into());
        self.mode = performance_mode(file).unwrap_or_else(|_| "normal".into());
        self.refresh_quick();
        let chosen = PERFORMANCE_MODES.iter().find(|mode| mode.0 == self.mode);
        let note = if self.waits_for_session() {
            "Not on yet: Session is not running. Click it to start."
        } else {
            chosen.map_or("", |mode| mode.2)
        };
        change_text(self.mode_note, note);
        for tile in &self.modes {
            unsafe { gdi::InvalidateRect(*tile, null(), 0) };
        }
    }

    /// With LyfeOS Screenshot, or else Windows' own.
    fn take_screenshot(&self) {
        unsafe {
            // Out of the picture first.
            ui::ShowWindow(self.hwnd, ui::SW_HIDE);
            dwm::DwmFlush();
        }
        let app = self.screenshot_app.as_ref();
        let started = app.is_some_and(|exe| Command::new(exe).arg("capture").spawn().is_ok());
        if started || self.open("ms-screenclip:") {
            unsafe {
                ui::DestroyWindow(self.hwnd);
            }
        } else {
            show(self.hwnd, true);
        }
    }

    fn set_main_volume(&mut self) {
        let position = unsafe {
            gdi::InvalidateRect(self.main_slider, null(), 0);
            ui::SendMessageW(self.main_slider, TBM_GETPOS, 0, 0)
        };
        let (Some(level), Ok(audio)) = (&mut self.main, &self.audio) else {
            return;
        };
        let Ok(volume) = Volume::new(position as f32 / 100.0) else {
            return;
        };
        match audio.set_main_volume(MainDevice::Output, volume) {
            Ok(()) => level.volume = volume,
            Err(_) => self.say("Windows did not change the volume"),
        }
    }

    /// What the screens said about their brightness.
    fn show_brightness(&self, percent: usize) {
        let found = percent != screens::NONE;
        if found && unsafe { GetCapture() } != self.brightness {
            unsafe {
                ui::SendMessageW(self.brightness, controls::TBM_SETPOS, 1, percent as isize);
                gdi::InvalidateRect(self.brightness, null(), 0);
            }
        }
        if found != visible(self.brightness) {
            if !found && unsafe { GetFocus() } == self.brightness {
                win32::focus(self.main_slider);
            }
            show(self.brightness, found);
            self.fit_window();
        }
    }

    fn set_brightness(&self) {
        let position = unsafe {
            gdi::InvalidateRect(self.brightness, null(), 0);
            ui::SendMessageW(self.brightness, TBM_GETPOS, 0, 0)
        };
        self.screens.set(position as u32);
    }

    fn mute_main(&mut self) {
        let (Some(level), Ok(audio)) = (self.main, &self.audio) else {
            return;
        };
        if audio
            .set_main_mute(MainDevice::Output, !level.muted)
            .is_err()
        {
            self.say("Windows did not change the volume");
        }
        self.refresh_main();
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
        let before = (self.brushes.theme(), self.theme.clone());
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
        // Windows sends this news often. Repaint only for a real change.
        if before == (self.brushes.theme(), self.theme.clone()) {
            return;
        }
        unsafe {
            gdi::DeleteObject(self.card_brush);
        }
        self.card_brush = solid_brush(self.brushes.theme().surface);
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
        win32::tell_apps_theme_changed();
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
            "Click to restore, right-click to delete"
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
        for tile in &self.tiles {
            unsafe { gdi::InvalidateRect(*tile, null(), 0) };
        }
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
        if setup_path(&self.layouts_folder, &name).exists()
            && !self.confirm(&format!("Replace the layout {name}?"))
        {
            return;
        }
        let saved = capture_places(&self.desktop, &name, &self.deny).and_then(|layout| {
            save_layout(&self.layouts_folder, &layout).map_err(|error| error.to_string())?;
            Ok(layout.rules.len())
        });
        match saved {
            Ok(windows) => {
                win32::set_text(self.name, "");
                let windows = if windows == 1 {
                    "1 window".to_owned()
                } else {
                    format!("{windows} windows")
                };
                self.say(&format!("Saved {name} with {windows}."));
            }
            Err(error) => self.say(&format!("{name} was not saved: {error}")),
        }
        self.refresh_layouts();
        if let Some(index) = self.layouts.iter().position(|layout| layout.name == name) {
            self.page = index / TILES;
            self.refresh_layouts();
        }
    }

    fn delete_layout(&mut self, tile: usize) {
        let Some(layout) = self.layouts.get(self.page * TILES + tile) else {
            return;
        };
        let name = layout.name.clone();
        if !self.confirm(&format!("Delete the layout {name}?")) {
            return;
        }
        let file = setup_path(&self.layouts_folder, &name);
        match std::fs::remove_file(&file) {
            Ok(()) => {
                // What Workspaces opens with it, or the next layout of this
                // name would get that too.
                let extras = file.file_name().unwrap_or_default();
                let _ = std::fs::remove_file(self.layouts_folder.join("Projects").join(extras));
                self.say(&format!("Deleted {name}."));
            }
            Err(error) => self.say(&format!("{name} was not deleted: {error}")),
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

    fn open(&self, target: &str) -> bool {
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
        let opened = result as isize > 32;
        if !opened {
            self.say("Windows could not open that.");
        }
        opened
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
            IDC_SOUND => {
                self.open("ms-settings:apps-volume");
            }
            IDC_NETWORK => {
                self.open("ms-settings:network-status");
            }
            IDC_SETTINGS => {
                let app = self.settings_app.as_ref();
                let app = app.map(|exe| exe.to_string_lossy());
                self.open(app.as_deref().unwrap_or("ms-settings:"));
            }
            IDC_MODE..IDC_MAIN_MUTE => {
                if let Some((mode, ..)) = PERFORMANCE_MODES.get((id - IDC_MODE) as usize) {
                    self.choose_mode(mode);
                }
            }
            IDC_MAIN_MUTE => self.mute_main(),
            IDC_QUICK.. => {
                if let Some(quick) = QUICK.get((id - IDC_QUICK) as usize) {
                    self.press_quick(*quick);
                }
            }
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
        let columns = 1 + i32::from(self.wide.get());
        let place = |hwnd: HWND, x: i32, y: i32, width: i32, height: i32| unsafe {
            ui::MoveWindow(hwnd, x, y, width, height, 1);
        };
        // Each column is as wide as the window would be with only one.
        let column = (client.right - padding * (columns + 1)) / columns;
        let (outer_left, outer_right) = (padding, padding + column);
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

        let inside = scale(12);
        let mut y = padding;
        let big = scale(44);
        place(self.main_mute, outer_left, y, big, big);
        let start = outer_left + big + gap;
        place(self.main_slider, start, y, outer_right - start, big);
        let mut sun = RECT::default();
        if visible(self.brightness) {
            y += big + gap;
            place(self.brightness, start, y, outer_right - start, big);
            sun = RECT {
                left: outer_left,
                top: y,
                right: outer_left + big,
                bottom: y + big,
            };
        }
        self.sun.set(sun);
        y += big + padding;
        let round = scale(ROUND + 4 + 16);
        // Without the gaps, so the longest names fit.
        let count = self.quick.len() as i32;
        for (index, button) in (0..).zip(&self.quick) {
            let x = |index: i32| outer_left + index * column / count;
            // "Do not disturb" is a little wider than its share.
            let more = text_width(*button, self.small_font) + scale(2) - (x(index + 1) - x(index));
            let more = (more.max(0) + 1) / 2;
            let width = x(index + 1) - x(index) + 2 * more;
            place(*button, x(index) - more, y, width, round);
        }
        y += round + inside;

        // The rest sits in cards, one step further in.
        let (mut left, mut right) = (outer_left + padding, outer_right - padding);
        let heading = |title: HWND, note: HWND, left: i32, y: i32, end: i32| {
            let width = text_width(title, self.heading_font) + scale(2);
            place(title, left, y, width, small);
            let start = left + width + gap;
            place(note, start, y, end - start, small);
        };
        let top = Cell::new(y);
        let card = |y: &mut i32, left: i32| {
            let bottom = *y + padding;
            let rect = RECT {
                left: left - padding,
                top: top.get(),
                right: left - padding + column,
                bottom,
            };
            top.set(bottom + inside);
            *y = bottom + 2 * inside;
            rect
        };

        y += inside;
        let end = link(self.mixer, right, y, small);
        heading(self.volume_title, self.device, left, y, end);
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
        let sound = card(&mut y, left);
        let mut end_of_first = 0;
        if self.wide.get() {
            end_of_first = y;
            left += column + padding;
            right += column + padding;
            top.set(padding);
            y = padding + inside;
        }

        place(self.mode_title, left, y, right - left, small);
        y += small + gap;
        let tile = scale(68);
        row(&self.modes, left, right, y, tile);
        y += tile + gap;
        place(self.mode_note, left, y, right - left, small);
        y += small;
        let mode = card(&mut y, left);

        place(self.theme_title, left, y, right - left, small);
        y += small + gap;
        let tile = scale(84);
        row(&self.themes, left, right, y, tile);
        y += tile;
        let theme = card(&mut y, left);

        let mut end = link(self.undo, right, y, small);
        if self.layouts.len() > TILES {
            end = link(self.more, end, y, small);
        }
        heading(self.layouts_title, self.layouts_note, left, y, end);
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
        self.cards.set([sound, mode, theme, card(&mut y, left)]);

        // The bottom line runs under both columns.
        y = y.max(end_of_first) - inside;
        let right = client.right - padding;
        let dot = scale(10);
        self.dot.set(RECT {
            left: outer_left,
            top: y + (small - dot) / 2,
            right: outer_left + dot,
            bottom: y + (small - dot) / 2 + dot,
        });
        let end = link(self.network, right, y, small);
        let start = outer_left + dot + gap;
        place(self.connection, start, y, end - start, small);
        y += small;
        let end = link(self.settings, right, y, small);
        place(self.status, outer_left, y, end - outer_left, small);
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
        } else if let Some(index) = self.modes.iter().position(|tile| *tile == hwnd) {
            let active = PERFORMANCE_MODES[index].0 == self.mode;
            paint.mode_tile(item, MODE_ICONS[index], active);
        } else if let Some(index) = self.tiles.iter().position(|tile| *tile == hwnd) {
            if let Some(layout) = self.layouts.get(self.page * TILES + index) {
                paint.layout_tile(item, layout);
            }
        } else if [self.settings, self.network].contains(&hwnd) {
            paint.link(item, paint.theme.background);
        } else if [self.mixer, self.more, self.undo].contains(&hwnd) {
            paint.link(item, paint.theme.surface);
        } else if let Some(index) = self.quick.iter().position(|button| *button == hwnd) {
            paint.round_button(item, &self.quick_face(QUICK[index]));
        } else if hwnd == self.main_mute {
            let face = RoundButton {
                icon: Icon::Speaker,
                label: "",
                lit: false,
                crossed: self.main.is_none_or(|level| level.muted),
                opens_settings: false,
            };
            paint.round_button(item, &face);
        } else {
            paint.button(item, hwnd == self.save);
        }
    }

    fn draw_slider(&self, slider: HWND, hdc: gdi::HDC) {
        let paint = self.painter();
        let focused = unsafe { GetFocus() } == slider;
        let position = unsafe { ui::SendMessageW(slider, TBM_GETPOS, 0, 0) } as i32;
        if slider == self.main_slider {
            let level = self.main.map(|level| (position, level.muted));
            paint.main_slider(hdc, slider, level, focused, self.font);
        } else if slider == self.brightness {
            let level = Some((position, false));
            paint.main_slider(hdc, slider, level, focused, self.font);
        } else {
            let row = self.rows.iter().position(|row| row.slider == slider);
            let app = row.and_then(|row| self.applications.get(row));
            paint.slider(hdc, slider, app.is_some_and(|app| app.muted), focused);
        }
    }

    fn draw_background(&self, hdc: gdi::HDC) {
        let paint = self.painter();
        paint.dot(hdc, self.dot.get(), self.online);
        paint.sun(hdc, self.sun.get());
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
        let (mut frame, mut client) = (RECT::default(), RECT::default());
        let mut screen = gdi::MONITORINFO {
            cbSize: size_of::<gdi::MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            ui::GetWindowRect(self.hwnd, &mut frame);
            ui::GetClientRect(self.hwnd, &mut client);
            let monitor = gdi::MonitorFromWindow(self.hwnd, gdi::MONITOR_DEFAULTTONEAREST);
            gdi::GetMonitorInfoW(monitor, &mut screen);
        }
        let border = (frame.bottom - frame.top) - (client.bottom - client.top);
        let was_wide = self.wide.replace(false);
        let mut height = self.layout() + border;
        let work = screen.rcWork;
        // A short or strongly scaled screen gets two columns.
        if height > work.bottom - work.top {
            self.wide.set(true);
            height = self.layout() + border;
        }
        let mut width = frame.right - frame.left;
        if self.wide.get() != was_wide {
            width = self.least_width();
        }
        let (mut left, mut top) = (frame.left, frame.top);
        if unsafe { ui::IsIconic(self.hwnd) } == 0 {
            // Move in rather than run off the screen.
            left = left.min(work.right - width).max(work.left);
            top = top.min(work.bottom - height).max(work.top);
        }
        unsafe {
            let flags = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
            ui::SetWindowPos(self.hwnd, null_mut(), left, top, width, height, flags);
        }
    }

    fn least_width(&self) -> i32 {
        let width = if self.wide.get() { WIDE } else { WIDTH };
        Metrics::scale(width, self.painter().dpi)
    }
}

impl Drop for State {
    fn drop(&mut self) {
        destroy_icons(&mut self.icons);
        unsafe {
            gdi::DeleteObject(self.font);
            gdi::DeleteObject(self.heading_font);
            gdi::DeleteObject(self.small_font);
            gdi::DeleteObject(self.card_brush);
        }
    }
}

/// A brush of its own colour. The stock `DC_BRUSH` takes its colour from the
/// drawing surface, which is white unless it was set on that very surface.
fn solid_brush(color: design_tokens::Rgb) -> gdi::HBRUSH {
    unsafe { gdi::CreateSolidBrush(colorref(color)) }
}

/// What is behind a label: the window itself, or a card on it.
fn behind_label(theme: &UiTheme, on_window: bool) -> design_tokens::Rgb {
    if on_window {
        theme.background
    } else {
        theme.surface
    }
}

/// Buttons know when the pointer is over them, for the hover look. Nonzero
/// `GWLP_USERDATA` means it is.
unsafe extern "system" fn button_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    let hot = ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA) != 0;
    let now = match message {
        ui::WM_MOUSEMOVE => true,
        controls::WM_MOUSELEAVE => false,
        ui::WM_ENABLE | ui::WM_SHOWWINDOW if wparam == 0 => false,
        // Painted whole, off screen: nothing to erase first.
        ui::WM_ERASEBKGND => return 1,
        _ => hot,
    };
    if now != hot {
        ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, isize::from(now));
        if now {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
        }
        gdi::InvalidateRect(hwnd, null(), 0);
    }
    DefSubclassProc(hwnd, message, wparam, lparam)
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

/// Its own style: the window itself may still be hidden.
fn visible(hwnd: HWND) -> bool {
    unsafe { ui::GetWindowLongPtrW(hwnd, ui::GWL_STYLE) & ui::WS_VISIBLE as isize != 0 }
}

/// Only when it is new, so nothing flickers and Narrator stays quiet.
fn change_text(hwnd: HWND, text: &str) -> bool {
    let new = win32::window_text(hwnd) != text;
    if new {
        win32::set_text(hwnd, text);
    }
    new
}

fn slider(parent: HWND, id: i32) -> HWND {
    let hwnd = child(parent, id, "msctls_trackbar32", controls::TBS_NOTICKS);
    unsafe {
        ui::SendMessageW(hwnd, controls::TBM_SETRANGEMAX, 1, 100);
        ui::SendMessageW(hwnd, controls::TBM_SETPAGESIZE, 0, 10);
        SetWindowSubclass(hwnd, Some(slider_proc), 0, 0);
    }
    hwnd
}

/// Windows moves a clicked slider by one page, and drags only from its own
/// thumb, which is not what is painted. Here the slider goes where you press,
/// anywhere on it, and follows until you let go. Keys stay Windows' own.
unsafe extern "system" fn slider_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    let press = [ui::WM_LBUTTONDOWN, ui::WM_LBUTTONDBLCLK].contains(&message);
    if press {
        SetFocus(hwnd);
        SetCapture(hwnd);
    }
    if message == ui::WM_LBUTTONUP && GetCapture() == hwnd {
        ReleaseCapture();
        return 0;
    }
    if message == ui::WM_ERASEBKGND {
        return 1;
    }
    if press || (message == ui::WM_MOUSEMOVE && GetCapture() == hwnd) {
        let (mut track, mut knob) = (RECT::default(), RECT::default());
        ui::SendMessageW(
            hwnd,
            controls::TBM_GETCHANNELRECT,
            0,
            &raw mut track as isize,
        );
        ui::SendMessageW(hwnd, controls::TBM_GETTHUMBRECT, 0, &raw mut knob as isize);
        let x = i32::from(lparam as i16);
        let knob = knob.right - knob.left;
        let position = slider_position(x, track.left, track.right, knob) as isize;
        if press || position != ui::SendMessageW(hwnd, TBM_GETPOS, 0, 0) {
            ui::SendMessageW(hwnd, controls::TBM_SETPOS, 1, position);
            let parent = ui::GetParent(hwnd);
            ui::SendMessageW(
                parent,
                ui::WM_HSCROLL,
                controls::TB_THUMBTRACK as usize,
                hwnd as isize,
            );
        }
        return 0;
    }
    DefSubclassProc(hwnd, message, wparam, lparam)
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
        // `wparam` is the button that was right-clicked.
        ui::WM_CONTEXTMENU => {
            let pressed = state.tiles.iter().position(|tile| *tile as usize == wparam);
            if let Some(tile) = pressed {
                state.delete_layout(tile);
            }
            0
        }
        ui::WM_SIZE => {
            state.layout();
            0
        }
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            info.ptMinTrackSize.x = state.least_width();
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
                state.refresh_main();
                state.refresh_connection();
                if state.waits_for_session() {
                    session_core::look_again();
                }
            }
            0
        }
        radios::WM_RADIOS => {
            state.wifi = Switch::from_number(wparam);
            state.bluetooth = Switch::from_number(lparam as usize);
            state.refresh_quick();
            0
        }
        WM_SESSION => {
            state.read_modes();
            0
        }
        screens::WM_BRIGHTNESS => {
            state.show_brightness(wparam);
            0
        }
        // A screen came or went.
        ui::WM_DISPLAYCHANGE => {
            state.screens.look();
            0
        }
        radios::WM_RADIO_REFUSED => {
            let wifi = wparam == Kind::WiFi as usize;
            state.open(if wifi { WIFI_PAGE } else { BLUETOOTH_PAGE });
            0
        }
        ui::WM_HSCROLL => {
            let slider = lparam as HWND;
            if slider == state.main_slider {
                state.set_main_volume();
            } else if slider == state.brightness {
                state.set_brightness();
            } else {
                state.set_volume(slider);
            }
            0
        }
        ui::WM_COMMAND => {
            state.command((wparam & 0xFFFF) as i32, (wparam >> 16) as u32);
            0
        }
        ui::WM_DRAWITEM => {
            let mut item = *(lparam as *const controls::DRAWITEMSTRUCT);
            buffered(item.hDC, item.rcItem, |hdc| {
                item.hDC = hdc;
                state.draw_item(&item);
            });
            1
        }
        ui::WM_NOTIFY => {
            let header = &*(lparam as *const controls::NMHDR);
            if header.code != controls::NM_CUSTOMDRAW {
                return 0;
            }
            let draw = &*(lparam as *const controls::NMCUSTOMDRAW);
            if draw.dwDrawStage != controls::CDDS_PREPAINT {
                return controls::CDRF_DODEFAULT as isize;
            }
            let mut all = RECT::default();
            ui::GetClientRect(header.hwndFrom, &mut all);
            buffered(draw.hdc, all, |hdc| state.draw_slider(header.hwndFrom, hdc));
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
                state.mode_note,
                state.layouts_note,
                state.status,
            ];
            win32::static_colors(&state.brushes, hdc, false, muted.contains(&hwnd));
            let on_window = [state.connection, state.status].contains(&hwnd);
            let theme = state.brushes.theme();
            gdi::SetBkColor(hdc, colorref(behind_label(&theme, on_window)));
            let brush = if on_window {
                state.brushes.background()
            } else {
                state.card_brush
            };
            brush as isize
        }
        ui::WM_ERASEBKGND => {
            let mut all = RECT::default();
            ui::GetClientRect(hwnd, &mut all);
            buffered(wparam as gdi::HDC, all, |hdc| {
                win32::erase_background(hwnd, hdc, &state.brushes);
                state.draw_background(hdc);
            });
            1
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

#[cfg(test)]
#[path = "render_test.rs"]
mod render_test;

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour a brush really paints.
    fn painted(brush: gdi::HBRUSH) -> u32 {
        let mut info = gdi::LOGBRUSH::default();
        let size = size_of::<gdi::LOGBRUSH>() as i32;
        let read = unsafe { gdi::GetObjectW(brush, size, (&raw mut info).cast()) };
        assert_ne!(read, 0);
        info.lbColor
    }

    #[test]
    fn labels_are_painted_in_their_theme() {
        for theme in [UiTheme::light(), UiTheme::dark(), UiTheme::high_contrast()] {
            let brushes = Brushes::for_theme(theme);
            let window = colorref(behind_label(&theme, true));
            assert_eq!(painted(brushes.background()), window, "{}", theme.name);
            let card = solid_brush(behind_label(&theme, false));
            assert_eq!(painted(card), colorref(theme.surface), "{}", theme.name);
            unsafe { gdi::DeleteObject(card) };
        }
        // No light box in the dark.
        let dark = behind_label(&UiTheme::dark(), false);
        assert!(dark.r < 0x80 && dark.g < 0x80 && dark.b < 0x80);
    }
}
