#![allow(unsafe_code)]
//! The widgets on the desktop, and what keeps them right: one hidden window
//! with the timers and the news from Windows and from Session.

use crate::draw::{picture, scaled, CREDIT};
use crate::{desktop, picker, strip};
use chrono::{NaiveDate, NaiveDateTime};
use daily_core::app::Config;
use daily_core::calendar::Calendar;
use design_tokens::ui::motion::reduced_motion;
use design_tokens::ui::win32::{self, wide, AppClass, IconKind};
use design_tokens::ui::{art, UiTheme};
use session_core::{performance, Event, Performance};
use std::cell::RefCell;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant, SystemTime};
use weather_core::{forecast_path, http, Forecast, Place, FORECAST_HOST};
use widgets_core::bar::Island;
use widgets_core::own::{Line, Now, Open, Own, EXAMPLE};
use widgets_core::{
    appointments, busy, free_place, read_spots, snap, write_spots, Appointment, Area, CalendarFace,
    Face, Kind, Look, Spot, WeatherFace, EXAMPLE_PC, SIZES,
};
use windows_sys::Win32::Foundation::{
    FILETIME, HWND, INVALID_HANDLE_VALUE, POINT, RECT, SIZE, SYSTEMTIME, WAIT_OBJECT_0,
};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::Storage::FileSystem::{
    FindFirstChangeNotificationW, FindNextChangeNotification, GetDiskFreeSpaceExW,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GetWindowsDirectoryW, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::System::Threading::{GetSystemTimes, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

/// The hidden window. A second start finds it, and Setup closes it.
const CLASS: &str = "LyfeOS.Widgets.Host";
const WIDGET_CLASS: &str = "LyfeOS.Widgets.Widget";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const WM_OPEN_PICKER: u32 = ui::WM_APP;
/// News from Session; `wparam` is one of the constants below.
const WM_NEWS: u32 = ui::WM_APP + 1;
/// A forecast; `lparam` is a boxed `Answer`.
const WM_ANSWER: u32 = ui::WM_APP + 2;
/// Something changed in the folder of own widgets.
const WM_FILES: u32 = ui::WM_APP + 3;
const WM_NEW_WIDGET: u32 = ui::WM_APP + 4;
/// From the switch in Settings; `wparam` is 1 to show the bar.
const WM_SHOW_BAR: u32 = ui::WM_APP + 5;
const NEWS: usize = 0;
const AWAY: usize = 1;
const BACK: usize = 2;

const MINUTE: usize = 1;
const PC: usize = 2;
const SETTLE: usize = 3;
const WAVE: usize = 4;
const FILES: usize = 5;
/// An editor writes a file in a few steps.
const FILES_AFTER: u32 = 200;
/// shortcut: more would not fit in the picker, which does not scroll.
const MOST_OWN: usize = 12;
/// Larger is no widget.
const MOST_BYTES: u64 = 64 * 1024;
const PC_EVERY: u32 = 3_000;
/// Win+D tells about the new front window before the windows have moved.
const SETTLE_AFTER: u32 = 300;

const FRESH: Duration = Duration::from_secs(30 * 60);
const TRY_AGAIN: Duration = Duration::from_secs(10 * 60);
/// A forecast older than this says so.
const OLD: Duration = Duration::from_secs(2 * 60 * 60);

/// 96-DPI pixels between widgets and from the screen's edge.
const GAP: i32 = 16;
const REACH: i32 = 10;
/// A press that moves less than this is a click.
const STILL: i32 = 4;

pub const OPEN_METEO: &str = "https://open-meteo.com/";
pub const LICENCE: &str = "https://creativecommons.org/licenses/by/4.0/";

type Answer = (Place, Result<Forecast, String>);

struct Widget {
    hwnd: HWND,
    kind: Kind,
    /// What is on screen now: the face, look, theme and scale.
    shown: Option<(Face, Look, UiTheme, f32)>,
}

struct Drag {
    hwnd: HWND,
    from: POINT,
    /// Where the widget was.
    start: RECT,
    moved: bool,
}

pub struct App {
    host: HWND,
    file: PathBuf,
    /// Where the files of own widgets are.
    folder: PathBuf,
    own: Vec<(Kind, Result<Own, String>)>,
    pub spots: Vec<Spot>,
    widgets: Vec<Widget>,
    pub theme: UiTheme,
    drag: Option<Drag>,
    /// The PC sleeps or is locked.
    away: bool,
    place: Option<Place>,
    forecast: Option<(Forecast, Instant)>,
    /// When the newest question was asked, and what came of it.
    asked: Option<(Instant, Result<(), String>)>,
    asking: bool,
    /// The day and the state of the folder that `events` is from.
    read: Option<(NaiveDate, Option<SystemTime>)>,
    /// `None` when they could not be read.
    events: Option<Vec<Appointment>>,
    counters: Option<[u64; 3]>,
    parts: [u32; 3],
    wave: Option<usize>,
    /// What the bar shows, besides what is on the desktop.
    pub bar: Needs,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Needs {
    pub on: bool,
    pub weather: bool,
    pub calendar: bool,
    pub pc: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// `None` while the app is already busy with another message; that one ends
/// with everything up to date.
pub fn with<T>(work: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(work))
}

/// `bar-on` and `bar-off` are the switch in Settings.
pub fn run(words: &[String]) -> Result<(), String> {
    let bar = match words.first().map(String::as_str) {
        Some("bar-on") => Some(true),
        Some("bar-off") => Some(false),
        _ => None,
    };
    let class_name = wide(CLASS);
    let existing = unsafe { ui::FindWindowW(class_name.as_ptr(), null()) };
    if !existing.is_null() {
        unsafe {
            ui::AllowSetForegroundWindow(ui::ASFW_ANY);
            match bar {
                Some(on) => ui::PostMessageW(existing, WM_SHOW_BAR, on.into(), 0),
                None => ui::PostMessageW(existing, WM_OPEN_PICKER, 0, 0),
            };
        }
        return Ok(());
    }
    if bar == Some(false) {
        return strip::stay_off();
    }
    let folder = std::env::var_os("APPDATA").ok_or("APPDATA is not set")?;
    let file = PathBuf::from(folder).join(r"LyfeOS\Widgets\widgets.json");
    let spots = read_spots(&std::fs::read_to_string(&file).unwrap_or_default());
    let own_folder = file.with_file_name("Mine");

    let _host = AppClass::register(CLASS, IconKind::Widgets, Some(host_proc))?;
    let _widget = AppClass::register(WIDGET_CLASS, IconKind::Widgets, Some(widget_proc))?;
    let _picker = picker::register()?;
    // Hidden, but a real top-level window: only those hear about the theme.
    let host = popup(CLASS, "Widgets", ui::WS_EX_TOOLWINDOW)?;
    let app = App {
        host,
        file,
        folder: own_folder.clone(),
        own: read_own(&own_folder),
        spots,
        widgets: Vec::new(),
        theme: win32::system_theme(),
        drag: None,
        away: false,
        place: None,
        forecast: None,
        asked: None,
        asking: false,
        read: None,
        events: None,
        counters: None,
        parts: [0; 3],
        wave: None,
        bar: Needs::default(),
    };
    APP.with(|slot| *slot.borrow_mut() = Some(app));
    let window = host as isize;
    session_core::join("widgets", move |event| {
        let news = match event {
            Event::Locked | Event::Suspending => AWAY,
            Event::Unlocked | Event::Resumed | Event::Joined | Event::Left => BACK,
            _ => NEWS,
        };
        unsafe { ui::PostMessageW(window as HWND, WM_NEWS, news, 0) };
    });
    watch(own_folder, window);
    let front = ui::EVENT_SYSTEM_FOREGROUND;
    let how = ui::WINEVENT_OUTOFCONTEXT | ui::WINEVENT_SKIPOWNPROCESS;
    let hook = unsafe { SetWinEventHook(front, front, null_mut(), Some(in_front), 0, 0, how) };
    strip::start()?;
    if bar == Some(true) {
        strip::change(|bar| bar.on = true);
    }
    with(|app| app.show_all());
    strip::refresh();
    if with(|app| app.is_idle()) == Some(true) {
        picker::open()?;
    }
    let result = win32::message_loop();
    unsafe {
        UnhookWinEvent(hook);
    }
    strip::stop();
    APP.with(|slot| slot.borrow_mut().take());
    result
}

/// The widgets of the text files in `folder`, by name.
fn read_own(folder: &Path) -> Vec<(Kind, Result<Own, String>)> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files: Vec<PathBuf> = files.map(|file| file.path()).collect();
    files.retain(|file| {
        let ending = file.extension().unwrap_or_default();
        ending.eq_ignore_ascii_case("txt") && file.is_file()
    });
    files.sort();
    files.truncate(MOST_OWN);
    let read = |file: PathBuf| {
        let name = file.file_stem()?.to_str()?;
        let size = std::fs::metadata(&file).map_or(0, |about| about.len());
        let own = if size > MOST_BYTES {
            Err("The file is too large".into())
        } else {
            let text = std::fs::read_to_string(&file);
            text.map_err(|_| "The file could not be read. Save it as UTF-8 text.".into())
                .and_then(|text| Own::read(&text))
        };
        Some((Kind::own(name), own))
    };
    files.into_iter().filter_map(read).collect()
}

/// Tells the hidden window about every change in `folder`, without looking at
/// it again and again. The thread sleeps until the program ends.
fn watch(folder: PathBuf, window: isize) {
    std::thread::spawn(move || unsafe {
        // Without the folder, "New widget" says what is wrong.
        let _ = std::fs::create_dir_all(&folder);
        let folder = wide(&folder.to_string_lossy());
        let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let news = FindFirstChangeNotificationW(folder.as_ptr(), 0, what);
        while news != INVALID_HANDLE_VALUE
            && WaitForSingleObject(news, INFINITE) == WAIT_OBJECT_0
            && FindNextChangeNotification(news) != 0
        {
            ui::PostMessageW(window as HWND, WM_FILES, 0, 0);
        }
    });
}

pub fn popup(class: &str, title: &str, style: u32) -> Result<HWND, String> {
    let (class, title) = (wide(class), wide(title));
    let none = null_mut();
    let hwnd = unsafe {
        let (class, title) = (class.as_ptr(), title.as_ptr());
        ui::CreateWindowExW(
            style,
            class,
            title,
            ui::WS_POPUP,
            0,
            0,
            0,
            0,
            none,
            none,
            none,
            null(),
        )
    };
    if hwnd.is_null() {
        return Err("could not create the window".into());
    }
    Ok(hwnd)
}

unsafe extern "system" fn in_front(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    with(|app| {
        app.put_down();
        app.watch_pc();
        ui::SetTimer(app.host, SETTLE, SETTLE_AFTER, None);
        // The city may have been picked just now.
        if app.wants_weather() && app.place.is_none() {
            app.look_at_weather();
        }
    });
    strip::look_soon();
}

pub fn local_time() -> NaiveDateTime {
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };
    let date = NaiveDate::from_ymd_opt(now.wYear.into(), now.wMonth.into(), now.wDay.into());
    let time = |date: NaiveDate| {
        let (hour, minute, second) = (now.wHour.into(), now.wMinute.into(), now.wSecond.into());
        date.and_hms_opt(hour, minute, second)
    };
    date.and_then(time).unwrap_or_default()
}

pub fn screen_scale(at: (i32, i32)) -> f32 {
    let (monitor, _) = desktop::screen_at(at);
    let (mut across, mut down) = (96, 96);
    unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut across, &mut down) };
    across.max(96) as f32 / 96.0
}

fn window_area(hwnd: HWND) -> Area {
    let mut rect = RECT::default();
    unsafe { ui::GetWindowRect(hwnd, &mut rect) };
    let size = (rect.right - rect.left, rect.bottom - rect.top);
    Area::new((rect.left, rect.top), size)
}

/// A web page, a file or a folder, in the program Windows has for it.
pub fn open_outside(address: &str) {
    let (verb, address) = (wide("open"), wide(address));
    let (none, show) = (null_mut(), ui::SW_SHOWNORMAL);
    unsafe { ShellExecuteW(none, verb.as_ptr(), address.as_ptr(), null(), null(), show) };
}

/// Opens an app of LyfeOS by the name Setup knows, where that is installed.
pub fn open_app(app: &str, name: &str) {
    if !try_app(app, &[]) {
        let words = format!("{name} is not installed. You can add it in Setup.");
        win32::show_error(null_mut(), &words);
    }
}

/// Whether the app is installed and started.
pub fn try_app(app: &str, words: &[&str]) -> bool {
    let root = crate::apps::root();
    let own = std::env::current_exe().unwrap_or_default();
    let own = own.parent().unwrap_or(&own).to_path_buf();
    session_core::find_app(&root, &own, app).is_some_and(|exe| {
        unsafe { ui::AllowSetForegroundWindow(ui::ASFW_ANY) };
        let mut program = std::process::Command::new(exe);
        let program = program.args(words).creation_flags(CREATE_NO_WINDOW);
        program.spawn().is_ok()
    })
}

fn read_counters() -> Option<[u64; 3]> {
    let mut times = [FILETIME::default(); 3];
    let [idle, kernel, user] = &mut times;
    let worked = unsafe { GetSystemTimes(idle, kernel, user) } != 0;
    let whole =
        |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    worked.then(|| times.map(whole))
}

fn memory_and_disk() -> [u32; 2] {
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let (mut free, mut all) = (0u64, 0u64);
    let mut folder = [0u16; 260];
    unsafe {
        GlobalMemoryStatusEx(&mut memory);
        GetWindowsDirectoryW(folder.as_mut_ptr(), folder.len() as u32);
        GetDiskFreeSpaceExW(folder.as_ptr(), null_mut(), &mut all, &mut free);
    }
    let used = all.saturating_sub(free) as f64 * 100.0 / all.max(1) as f64;
    [memory.dwMemoryLoad, used.round() as u32]
}

impl App {
    pub fn spot(&mut self, kind: Kind) -> &mut Spot {
        let known = self.spots.iter().position(|spot| spot.kind == kind);
        let index = known.unwrap_or_else(|| {
            self.spots.push(Spot::new(kind));
            self.spots.len() - 1
        });
        &mut self.spots[index]
    }

    /// The built-in widgets, then those from files.
    pub fn kinds(&self) -> Vec<Kind> {
        let own = self.own.iter().map(|(kind, _)| *kind);
        Kind::BUILT_IN.into_iter().chain(own).collect()
    }

    /// Reads the files again and shows what is in them now.
    fn read_files(&mut self) {
        self.own = read_own(&self.folder);
        let kinds = self.kinds();
        self.widgets.retain(|widget| {
            let stays = kinds.contains(&widget.kind);
            if !stays {
                unsafe { ui::DestroyWindow(widget.hwnd) };
            }
            stays
        });
        self.show_all();
    }

    /// A file with an example in it. Gives its path too.
    fn new_own(&mut self, on_desktop: bool) -> Result<(Kind, PathBuf), String> {
        if self.own.len() >= MOST_OWN {
            return Err(format!("{MOST_OWN} widgets of your own is the most."));
        }
        let failed = |error| format!("The file could not be made: {error}");
        std::fs::create_dir_all(&self.folder).map_err(failed)?;
        for number in 1.. {
            let name = match number {
                1 => "My widget".to_owned(),
                _ => format!("My widget {number}"),
            };
            let path = self.folder.join(format!("{name}.txt"));
            let made = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path);
            match made {
                Ok(mut file) => {
                    file.write_all(EXAMPLE.as_bytes()).map_err(failed)?;
                    self.read_files();
                    // It may be the name of one that was there before.
                    *self.spot(Kind::own(&name)) = Spot::new(Kind::own(&name));
                    self.turn(Kind::own(&name), on_desktop);
                    return Ok((Kind::own(&name), path));
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(failed(error)),
            }
        }
        unreachable!("there is always a next number")
    }

    pub fn is_on(&self, kind: Kind) -> bool {
        self.widgets.iter().any(|widget| widget.kind == kind)
    }

    fn save(&self) {
        // Without it the widgets only forget their places: not worth a pop-up.
        let _ = daily_core::storage::atomic_write(&self.file, write_spots(&self.spots).as_bytes());
    }

    fn show_all(&mut self) {
        for kind in self.kinds() {
            if self.spot(kind).on && !self.is_on(kind) {
                self.add(kind);
            }
        }
        self.everything();
    }

    pub fn turn(&mut self, kind: Kind, on: bool) {
        if on == self.is_on(kind) {
            return;
        }
        self.spot(kind).on = on;
        if on {
            self.add(kind);
            self.everything();
        } else if let Some(at) = self.widgets.iter().position(|widget| widget.kind == kind) {
            unsafe { ui::DestroyWindow(self.widgets.remove(at).hwnd) };
            self.watch_pc();
        }
        self.save();
    }

    fn add(&mut self, kind: Kind) {
        let style = ui::WS_EX_LAYERED | ui::WS_EX_TOOLWINDOW | ui::WS_EX_NOACTIVATE;
        if let Ok(hwnd) = popup(WIDGET_CLASS, kind.name(), style) {
            self.widgets.push(Widget {
                hwnd,
                kind,
                shown: None,
            });
        }
    }

    /// Puts every widget in a tidy column again.
    pub fn tidy(&mut self) {
        for spot in &mut self.spots {
            spot.at = None;
        }
        self.draw_all();
        self.save();
    }

    /// After a start, a pause or news: read and draw all of it.
    pub fn everything(&mut self) {
        self.minute();
        self.watch_pc();
        self.put_down();
    }

    fn put_down(&self) {
        let widgets: Vec<HWND> = self.widgets.iter().map(|widget| widget.hwnd).collect();
        desktop::put_down(&widgets);
    }

    fn is_quiet(&self) -> bool {
        self.away || session_core::gaming() == Some(true) || is_put_away()
    }

    /// Once a minute, just after the clock changes.
    fn minute(&mut self) {
        let wait = 60_050 - u32::from(local_time_ms()).min(60_000);
        unsafe { ui::SetTimer(self.host, MINUTE, wait, None) };
        if is_put_away() {
            // Hides them; a clock that stands still would be wrong.
            self.draw_all();
        }
        if self.is_quiet() {
            return;
        }
        if self.wants_weather() {
            self.look_at_weather();
        }
        if self.is_on(Kind::Calendar) || self.bar.calendar {
            self.look_at_calendar();
        }
        self.draw_all();
        self.watch_pc();
    }

    fn look_at_weather(&mut self) {
        let folder = std::env::var_os("APPDATA").map(PathBuf::from);
        let file = folder
            .unwrap_or_default()
            .join(r"LyfeOS\Weather\place.json");
        let saved = std::fs::read_to_string(file).ok();
        let place = saved.and_then(|text| Place::from_file(&text));
        if place != self.place {
            (self.forecast, self.asked, self.asking) = (None, None, false);
            self.place = place;
        }
        let wait = match &self.asked {
            Some((_, Err(_))) => TRY_AGAIN,
            _ => FRESH,
        };
        let due = self
            .asked
            .as_ref()
            .is_none_or(|(asked, _)| asked.elapsed() >= wait);
        if let Some(place) = self.place.clone().filter(|_| due && !self.asking) {
            self.asking = true;
            let host = self.host as isize;
            std::thread::spawn(move || {
                let answer = http::get(FORECAST_HOST, &forecast_path(&place));
                let forecast = answer.and_then(|json| {
                    let unreadable = |_| "Unreadable answer".to_owned();
                    Forecast::read(&json).map_err(unreadable)
                });
                let answer: *mut Answer = Box::into_raw(Box::new((place, forecast)));
                unsafe {
                    if ui::PostMessageW(host as HWND, WM_ANSWER, 0, answer as isize) == 0 {
                        drop(Box::from_raw(answer));
                    }
                }
            });
        }
        self.draw(Kind::Weather);
    }

    fn answered(&mut self, (place, forecast): Answer) {
        // For a city that is no longer the one.
        if self.place.as_ref() != Some(&place) {
            return;
        }
        self.asking = false;
        let now = Instant::now();
        let outcome = forecast.map(|forecast| self.forecast = Some((forecast, now)));
        self.asked = Some((now, outcome));
        self.draw(Kind::Weather);
    }

    fn look_at_calendar(&mut self) {
        let config = Config::for_user();
        let changed = std::fs::metadata(config.calendar_root()).and_then(|about| about.modified());
        let state = (local_time().date(), changed.ok());
        if self.read == Some(state) {
            return;
        }
        let calendar = Calendar::open(config.calendar_root(), config.reminder_path());
        let zone = daily_core::time::system_zone();
        self.events = calendar
            .ok()
            .zip(zone.ok())
            .and_then(|(calendar, zone)| appointments(&calendar, zone, state.0));
        // After a failure the next minute looks again.
        self.read = self.events.is_some().then_some(state);
    }

    fn wants_weather(&self) -> bool {
        self.is_on(Kind::Weather) || self.bar.weather
    }

    /// Percent of the processor, the memory and the Windows drive, while they
    /// are measured.
    pub fn measured(&self) -> Option<[u32; 3]> {
        self.counters.map(|_| self.parts)
    }

    pub fn events(&self) -> Option<&[Appointment]> {
        self.events.as_deref()
    }

    /// Measures the PC only while someone can see it.
    fn watch_pc(&mut self) {
        let mut measuring = self
            .widgets
            .iter()
            .filter(|widget| self.measures(widget.kind));
        let seen = self.bar.pc || measuring.any(|widget| !desktop::is_covered(widget.hwnd));
        if !seen || self.is_quiet() {
            self.counters = None;
            unsafe { ui::KillTimer(self.host, PC) };
        } else if self.counters.is_none() {
            self.counters = read_counters();
            [self.parts[1], self.parts[2]] = memory_and_disk();
            let slower = match performance() {
                Performance::Saver => 5,
                _ => 1,
            };
            unsafe { ui::SetTimer(self.host, PC, PC_EVERY * slower, None) };
            self.draw_pc();
        }
    }

    fn measure(&mut self) {
        self.watch_pc();
        if let (Some(before), Some(after)) = (self.counters, read_counters()) {
            // The first time there is nothing to compare with yet.
            if before != after {
                self.parts[0] = busy(before, after);
            }
            self.counters = Some(after);
            [self.parts[1], self.parts[2]] = memory_and_disk();
            self.draw_pc();
        }
    }

    /// Whether a widget shows how busy the PC is.
    pub fn measures(&self, kind: Kind) -> bool {
        let own = self.own.iter().find(|(own, _)| *own == kind);
        let own = own.and_then(|(_, own)| own.as_ref().ok());
        kind == Kind::Pc || own.is_some_and(Own::measures_the_pc)
    }

    fn draw_pc(&mut self) {
        for kind in self.kinds() {
            if self.measures(kind) {
                self.draw(kind);
            }
        }
    }

    pub fn face(&self, kind: Kind) -> Face {
        let now = local_time();
        match kind {
            Kind::Clock => Face::clock(now),
            Kind::Weather => Face::Weather(match (&self.place, &self.forecast, &self.asked) {
                (None, ..) => WeatherFace::NoCity,
                (Some(place), Some((forecast, at)), _) => {
                    WeatherFace::known(place, forecast, at.elapsed() > OLD)
                }
                (_, None, Some((_, Err(error)))) => WeatherFace::Failed(error.clone()),
                _ => WeatherFace::Asking,
            }),
            Kind::Calendar => Face::Calendar(CalendarFace::new(now, self.events.as_deref())),
            Kind::Pc => Face::Pc(self.parts),
            Kind::Cat => Face::Cat(self.wave),
            Kind::Own(_) => self.own_face(kind, self.parts),
        }
    }

    fn own_face(&self, kind: Kind, pc: [u32; 3]) -> Face {
        let own = self.own.iter().find(|(own, _)| *own == kind);
        let time = local_time();
        Face::Own(match own {
            Some((_, Ok(own))) => Ok(own.lines(Now { time, pc })),
            Some((_, Err(what))) => Err(what.clone()),
            None => Err("Its file is gone".into()),
        })
    }

    /// For the picker, while the widget itself has nothing to show yet.
    pub fn example(&self, kind: Kind) -> Face {
        match kind {
            Kind::Own(_) => self.own_face(kind, EXAMPLE_PC),
            _ => Face::example(kind, local_time()),
        }
    }

    fn draw_all(&mut self) {
        for kind in self.kinds() {
            self.draw(kind);
        }
    }

    /// Draws one widget, where anything about it changed, and puts it in its place.
    fn draw(&mut self, kind: Kind) {
        let Some(index) = self.widgets.iter().position(|widget| widget.kind == kind) else {
            return;
        };
        let hwnd = self.widgets[index].hwnd;
        if is_put_away() {
            self.widgets[index].shown = None;
            unsafe { ui::ShowWindow(hwnd, ui::SW_HIDE) };
            return;
        }
        let face = self.face(kind);
        let others: Vec<Area> = self
            .widgets
            .iter()
            // One that has not been shown yet takes no room.
            .filter(|widget| widget.hwnd != hwnd && widget.shown.is_some())
            .filter(|widget| {
                let mut spots = self.spots.iter();
                spots.any(|spot| spot.kind == widget.kind && spot.at.is_some())
            })
            .map(|widget| window_area(widget.hwnd))
            .collect();
        let theme = self.theme;
        let spot = self.spot(kind);
        let (look, size) = (spot.look, spot.size as f32 / 100.0);
        let scale = screen_scale(spot.at.unwrap_or_default()) * size;
        let wanted = scaled(face.size(), scale);
        let (_, room) = desktop::screen_at(spot.at.unwrap_or_default());
        let gap = (GAP as f32 * scale / size).round() as i32;
        let at = *spot
            .at
            .get_or_insert_with(|| free_place(wanted, &others, room, gap));
        // On the nearest screen, but the old place stays saved: that screen
        // may come back.
        let at = Area::new(at, wanted).inside(room);
        let new = (face, look, theme, scale);
        let widget = &mut self.widgets[index];
        let is_there = window_area(hwnd) == Area::new(at, wanted);
        if is_there && widget.shown.as_ref() == Some(&new) {
            return;
        }
        let Some(picture) = picture(&new.0, look, theme, scale) else {
            return;
        };
        let title = spoken(kind, &new.0);
        if show(hwnd, at, &picture) {
            widget.shown = Some(new);
            win32::set_text(hwnd, &title);
        }
    }

    fn press(&mut self, hwnd: HWND) {
        let (mut from, mut start) = (POINT::default(), RECT::default());
        unsafe {
            ui::GetCursorPos(&mut from);
            ui::GetWindowRect(hwnd, &mut start);
            SetCapture(hwnd);
        }
        self.drag = Some(Drag {
            hwnd,
            from,
            start,
            moved: false,
        });
    }

    fn pull(&mut self) {
        let Some(drag) = &mut self.drag else { return };
        let mut now = POINT::default();
        unsafe { ui::GetCursorPos(&mut now) };
        let (across, down) = (now.x - drag.from.x, now.y - drag.from.y);
        drag.moved |= across.abs().max(down.abs()) >= STILL;
        if !drag.moved {
            return;
        }
        let (hwnd, start) = (drag.hwnd, drag.start);
        let size = (start.right - start.left, start.bottom - start.top);
        let others = self.widgets.iter().filter(|widget| widget.hwnd != hwnd);
        let others: Vec<Area> = others.map(|widget| window_area(widget.hwnd)).collect();
        let (_, room) = desktop::screen_at((now.x, now.y));
        let scale = screen_scale((now.x, now.y));
        let px = |value: i32| (value as f32 * scale).round() as i32;
        let at = Area::new((start.left + across, start.top + down), size);
        let (left, top) = snap(at, &others, room, px(GAP), px(REACH));
        let how = ui::SWP_NOSIZE | ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
        unsafe { ui::SetWindowPos(hwnd, null_mut(), left, top, 0, 0, how) };
    }

    /// Ends a press. The widget and where in it, when it was a click.
    fn let_go(&mut self) -> Option<(Kind, i32)> {
        let drag = self.drag.take()?;
        let kind = self.kind_of(drag.hwnd)?;
        let at = window_area(drag.hwnd);
        if drag.moved {
            self.spot(kind).at = Some((at.left, at.top));
            self.save();
            // The other screen may have another scale.
            self.draw(kind);
            return None;
        }
        let (_, high) = self.face(kind).size();
        let down = (drag.from.y - at.top) * high / (at.bottom - at.top).max(1);
        Some((kind, down))
    }

    fn kind_of(&self, hwnd: HWND) -> Option<Kind> {
        let widget = self.widgets.iter().find(|widget| widget.hwnd == hwnd);
        widget.map(|widget| widget.kind)
    }

    /// What a click on a widget from a file opens.
    pub fn opens(&self, kind: Kind) -> Option<Open> {
        let own = self.own.iter().find(|(own, _)| *own == kind)?;
        own.1.as_ref().ok()?.open.clone()
    }

    fn start_wave(&mut self) {
        if self.wave.is_none() && !reduced_motion() {
            self.wave = Some(0);
            unsafe { ui::SetTimer(self.host, WAVE, art::STEP_MS, None) };
            self.draw(Kind::Cat);
        }
    }

    fn wave_on(&mut self) {
        let next = self.wave.map_or(0, |step| step + 1);
        self.wave = (next < art::CAT.steps() && self.is_on(Kind::Cat)).then_some(next);
        if self.wave.is_none() {
            unsafe { ui::KillTimer(self.host, WAVE) };
        }
        self.draw(Kind::Cat);
    }

    fn change(&mut self, kind: Kind, change: impl FnOnce(&mut Spot)) {
        change(self.spot(kind));
        self.draw(kind);
        self.save();
    }

    /// Whether there is nothing of ours on the screen but perhaps the picker.
    fn is_idle(&self) -> bool {
        self.widgets.is_empty() && !self.bar.on
    }
}

/// The mode "Minimal" has no widgets, except while someone picks one.
fn is_put_away() -> bool {
    performance() == Performance::Minimal && !picker::is_open()
}

fn local_time_ms() -> u16 {
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };
    now.wSecond * 1000 + now.wMilliseconds
}

/// What a screen reader says for the picture.
fn spoken(kind: Kind, face: &Face) -> String {
    match face {
        Face::Clock { hour, minute, date } => format!("Clock, {hour:02}:{minute:02}, {date}"),
        Face::Weather(WeatherFace::Known {
            temperature,
            words,
            advice,
            ..
        }) => format!("Weather, {temperature}, {words}. {advice}"),
        Face::Weather(_) => "Weather".into(),
        Face::Calendar(face) => {
            let next = face
                .next
                .iter()
                .flatten()
                .map(|(when, what)| format!(". {when} {what}"));
            let next: String = next.collect();
            format!("Calendar, {} {}{next}", face.today, face.month)
        }
        Face::Pc([processor, memory, disk]) => {
            format!("This PC, processor {processor}%, memory {memory}%, disk {disk}%")
        }
        Face::Cat(_) => "Lucky cat".into(),
        Face::Own(Err(what)) => format!("{}. {what}", kind.name()),
        Face::Own(Ok(lines)) => {
            let words = lines.iter().filter_map(|line| match line {
                Line::Title(words) | Line::Big(words) | Line::Text(words) | Line::Small(words) => {
                    Some(words.clone())
                }
                Line::Bar(name, level) => Some(format!("{name} {level}%")),
                Line::Art(_) => None,
            });
            let words: Vec<String> = words.collect();
            format!("{}. {}", kind.name(), words.join(" "))
        }
    }
}

pub fn show(hwnd: HWND, at: (i32, i32), picture: &crate::draw::Picture) -> bool {
    let (width, height) = (picture.width, picture.height);
    let info = gdi::BITMAPINFO {
        bmiHeader: gdi::BITMAPINFOHEADER {
            biSize: size_of::<gdi::BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let hdc = gdi::CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let rgb = gdi::DIB_RGB_COLORS;
        let bitmap = gdi::CreateDIBSection(hdc, &info, rgb, &mut bits, null_mut(), 0);
        let mut worked = false;
        if !bitmap.is_null() && !bits.is_null() {
            let count = picture.pixels.len();
            std::ptr::copy_nonoverlapping(picture.pixels.as_ptr(), bits.cast(), count);
            let old = gdi::SelectObject(hdc, bitmap);
            let place = POINT { x: at.0, y: at.1 };
            let size = SIZE {
                cx: width,
                cy: height,
            };
            let blend = gdi::BLENDFUNCTION {
                BlendOp: gdi::AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: gdi::AC_SRC_ALPHA as u8,
            };
            let (from, alpha) = (POINT::default(), ui::ULW_ALPHA);
            let none = null_mut();
            worked =
                ui::UpdateLayeredWindow(hwnd, none, &place, &size, hdc, &from, 0, &blend, alpha)
                    != 0;
            ui::ShowWindow(hwnd, ui::SW_SHOWNOACTIVATE);
            gdi::SelectObject(hdc, old);
        }
        gdi::DeleteObject(bitmap);
        gdi::DeleteDC(hdc);
        worked
    }
}

const ID_OPEN: usize = 1;
const ID_OFF: usize = 2;
const ID_PICKER: usize = 3;
const ID_CLOSE: usize = 4;
const ID_CREDIT: usize = 5;
const ID_LICENCE: usize = 6;
const ID_EDIT: usize = 7;
const ID_FOLDER: usize = 8;
const ID_LOOK: usize = 10;
const ID_SIZE: usize = 20;
const LOOKS: [(Look, &str); 3] = [
    (Look::Card, "On a card"),
    (Look::White, "On the wallpaper, white"),
    (Look::Dark, "On the wallpaper, dark"),
];

/// The menu of one widget, also from its tile in the picker.
pub fn menu(kind: Kind, at: (i32, i32)) {
    let Some((host, spot, is_on)) = with(|app| (app.host, app.spot(kind).clone(), app.is_on(kind)))
    else {
        return;
    };
    let opens = with(|app| app.opens(kind)).flatten().is_some();
    let folder = with(|app| app.folder.clone()).unwrap_or_default();
    let chosen = unsafe {
        let menu = ui::CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let add = |id: usize, checked: bool, text: &str| {
            let flags = ui::MF_STRING | if checked { ui::MF_CHECKED } else { 0 };
            ui::AppendMenuW(menu, flags, id, wide(text).as_ptr());
        };
        let line = || ui::AppendMenuW(menu, ui::MF_SEPARATOR, 0, null());
        match kind {
            Kind::Pc => add(ID_OPEN, false, "Open Task Manager"),
            Kind::Cat => add(ID_OPEN, false, "Wave"),
            Kind::Own(_) => {
                if opens {
                    add(ID_OPEN, false, "Open");
                }
                add(ID_EDIT, false, "Edit");
                add(ID_FOLDER, false, "Show its file");
            }
            _ => add(ID_OPEN, false, &format!("Open {}", kind.name())),
        }
        line();
        for (index, (look, name)) in LOOKS.into_iter().enumerate() {
            add(ID_LOOK + index, spot.look == look, name);
        }
        line();
        for (index, (size, name)) in SIZES.into_iter().enumerate() {
            add(ID_SIZE + index, spot.size == size, name);
        }
        line();
        if kind == Kind::Weather {
            add(ID_CREDIT, false, "Weather data by Open-Meteo.com");
            add(ID_LICENCE, false, "Licence CC BY 4.0");
            line();
        }
        if is_on {
            add(ID_OFF, false, "Take off the desktop");
        }
        add(ID_PICKER, false, "Choose widgets");
        add(ID_CLOSE, false, "Close all until the next start");
        ui::SetForegroundWindow(host);
        let how = ui::TPM_RETURNCMD | ui::TPM_NONOTIFY | ui::TPM_RIGHTBUTTON;
        let chosen = ui::TrackPopupMenu(menu, how, at.0, at.1, 0, host, null());
        // Without this the menu can stay open after clicking elsewhere.
        ui::PostMessageW(host, ui::WM_NULL, 0, 0);
        ui::DestroyMenu(menu);
        chosen as usize
    };
    match chosen {
        ID_OPEN => open(kind),
        ID_EDIT => {
            let file = folder.join(format!("{}.txt", kind.name()));
            open_outside(&file.to_string_lossy());
        }
        ID_FOLDER => open_outside(&folder.to_string_lossy()),
        ID_OFF => {
            with(|app| app.turn(kind, false));
            picker::refresh();
            stop_if_done();
        }
        ID_PICKER => open_picker(),
        ID_CLOSE => unsafe {
            ui::PostMessageW(host, ui::WM_CLOSE, 0, 0);
        },
        ID_CREDIT => open_outside(OPEN_METEO),
        ID_LICENCE => open_outside(LICENCE),
        id if id >= ID_SIZE => {
            if let Some((size, _)) = SIZES.get(id - ID_SIZE) {
                with(|app| app.change(kind, |spot| spot.size = *size));
            }
        }
        id if id >= ID_LOOK => {
            if let Some((look, _)) = LOOKS.get(id - ID_LOOK) {
                with(|app| app.change(kind, |spot| spot.look = *look));
                picker::refresh();
            }
        }
        _ => {}
    }
}

pub fn open(kind: Kind) {
    match kind {
        Kind::Clock => open_app("clock", kind.name()),
        Kind::Weather => open_app("weather", kind.name()),
        Kind::Calendar => open_app("calendar", kind.name()),
        Kind::Pc => open_outside("taskmgr.exe"),
        Kind::Cat => {
            with(App::start_wave);
        }
        Kind::Own(_) => match with(|app| app.opens(kind)).flatten() {
            Some(Open::Web(address)) => open_outside(&address),
            Some(Open::App(app)) => open_app(&app, &app),
            None => {}
        },
    }
}

pub fn ask_for_new_widget() {
    if let Some(host) = with(|app| app.host) {
        unsafe { ui::PostMessageW(host, WM_NEW_WIDGET, 0, 0) };
    }
}

/// Makes a widget to start from and opens its file.
fn new_widget() {
    let for_bar = picker::is_bar();
    match with(|app| app.new_own(!for_bar)) {
        Some(Ok((kind, file))) => {
            if let Some(island) = Island::of(kind).filter(|_| for_bar) {
                strip::change(|bar| bar.turn(island, true));
            }
            picker::refresh();
            open_outside(&file.to_string_lossy());
        }
        Some(Err(what)) => win32::show_error(null_mut(), &what),
        None => {}
    }
}

pub fn open_picker() {
    if let Err(error) = picker::open() {
        win32::show_error(null_mut(), &error);
    }
    with(App::everything);
}

pub fn stop_if_done() {
    with(App::everything);
    if with(|app| app.is_idle()) == Some(true) && !picker::is_open() {
        unsafe { ui::PostQuitMessage(0) };
    }
}

unsafe extern "system" fn host_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        WM_OPEN_PICKER => open_picker(),
        WM_SHOW_BAR => {
            strip::change(|bar| bar.on = wparam != 0);
            stop_if_done();
        }
        WM_ANSWER => {
            let answer = Box::from_raw(lparam as *mut Answer);
            with(|app| app.answered(*answer));
            picker::refresh();
        }
        WM_NEWS => {
            with(|app| {
                match wparam {
                    AWAY => app.away = true,
                    BACK => app.away = false,
                    // Perhaps another mode, which measures at another pace.
                    _ => app.counters = None,
                }
                app.everything();
            });
        }
        WM_FILES => {
            ui::SetTimer(hwnd, FILES, FILES_AFTER, None);
        }
        ui::WM_TIMER if wparam == FILES => {
            ui::KillTimer(hwnd, FILES);
            with(App::read_files);
            picker::refresh();
        }
        // The picker makes its tiles again, so its own button can't do this.
        WM_NEW_WIDGET => new_widget(),
        ui::WM_TIMER => {
            with(|app| match wparam {
                MINUTE => app.minute(),
                PC => app.measure(),
                WAVE => app.wave_on(),
                _ => {
                    ui::KillTimer(hwnd, SETTLE);
                    app.put_down();
                }
            });
        }
        ui::WM_SETTINGCHANGE | ui::WM_SYSCOLORCHANGE | ui::WM_DISPLAYCHANGE | ui::WM_TIMECHANGE => {
            with(|app| {
                app.theme = win32::system_theme();
                app.minute();
            });
            strip::dock();
            picker::refresh();
        }
        // Setup's way to close an app before an update.
        ui::WM_CLOSE => ui::PostQuitMessage(0),
        // Signing out ends everything, the guard too.
        ui::WM_ENDSESSION if wparam != 0 => crate::away::restore(),
        _ => return ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
    strip::refresh();
    0
}

unsafe extern "system" fn widget_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        // A click never takes the keyboard from the window in front.
        ui::WM_MOUSEACTIVATE => return ui::MA_NOACTIVATE as isize,
        ui::WM_LBUTTONDOWN => {
            with(|app| app.press(hwnd));
        }
        ui::WM_MOUSEMOVE => {
            with(|app| app.pull());
        }
        ui::WM_LBUTTONUP => {
            let clicked = with(|app| app.let_go()).flatten();
            ReleaseCapture();
            let on_credit = |down: i32| {
                let known = with(|app| app.forecast.is_some()) == Some(true);
                known && (CREDIT..CREDIT + 20).contains(&down)
            };
            match clicked {
                Some((Kind::Weather, down)) if on_credit(down) => open_outside(OPEN_METEO),
                Some((kind, _)) => open(kind),
                None => {}
            }
        }
        ui::WM_CAPTURECHANGED => {
            // Taken away in the middle of a drag, for example by Alt+Tab.
            with(|app| app.let_go());
        }
        ui::WM_RBUTTONUP => {
            let mut at = POINT::default();
            ui::GetCursorPos(&mut at);
            if let Some(kind) = with(|app| app.kind_of(hwnd)).flatten() {
                menu(kind, (at.x, at.y));
            }
        }
        // Setup closes every window of an app; the hidden one does the work.
        ui::WM_CLOSE => {}
        _ => return ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
    0
}
