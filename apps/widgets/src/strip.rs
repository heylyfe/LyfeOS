//! The window of the bar: one see-through strip at the bottom of the main
//! screen with the islands on it, and what the mouse does there.

use crate::apps::{self, Found, Icons};
use crate::draw::bar::{bubble, island, Part, Span, HIGH, ICON, ICON_NEAR};
use crate::draw::Picture;
use crate::windows::{
    local_time, open, open_app, open_outside, open_picker, popup, screen_scale, show, try_app,
    with, App as Widgets, Needs, LICENCE, OPEN_METEO,
};
use crate::{away, picker};
use design_tokens::pets;
use design_tokens::ui::motion::reduced_motion;
use design_tokens::ui::win32::{self, wide, AppClass, IconKind};
use design_tokens::ui::UiTheme;
use std::cell::RefCell;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::time::Instant;
use widgets_core::bar::{buttons, over, row, App, Bar, Button, Click, Content, Island, Spring};
use widgets_core::{Face, Kind, WeatherFace, EXAMPLE_PC};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::Shell as shell;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const CLASS: &str = "LyfeOS.Widgets.Bar";
const SMOOTH: &str = "https://github.com/fursonek/smooth";

/// News from Windows about its own bars.
const WM_BAR: u32 = ui::WM_APP;
/// An icon; `lparam` is a boxed [`Found`].
const WM_ICON: u32 = ui::WM_APP + 1;

const TICK: usize = 1;
const LOOK: usize = 2;
const BUBBLE: usize = 3;
const PET: usize = 4;
const TICK_EVERY: u32 = 10;
/// Windows tells about one change in several messages.
const LOOK_AFTER: u32 = 60;
const BUBBLE_AFTER: u32 = 350;
const PET_EVERY: u32 = 220;
const PET_STEPS: u32 = 8;

/// In 96-DPI pixels: above and below the islands, and between two of them.
const EDGE: i32 = 8;
const GAP: i32 = 8;
const SLOT: i32 = 40;
/// A press that moves less than this is a click.
const STILL: i32 = 5;
const HOP: f32 = 0.42;

struct Moving {
    part: Part,
    near: Spring,
    hop: Option<Instant>,
}

impl Moving {
    fn hop(&self) -> f32 {
        let gone = self.hop.map_or(HOP, |start| start.elapsed().as_secs_f32());
        // Up and down again, twice, the second time lower.
        let (jump, along) = ((gone / HOP * 2.0).floor(), (gone / HOP * 2.0).fract());
        if gone >= HOP {
            return 0.0;
        }
        4.0 * along * (1.0 - along) * if jump == 0.0 { 1.0 } else { 0.35 }
    }

    fn rests(&self) -> bool {
        self.near.rests(0.01) && self.hop.is_none()
    }
}

struct Shown {
    island: Island,
    content: Content,
    picture: Picture,
    spans: Vec<Span>,
    left: Spring,
    moving: Vec<Moving>,
}

struct Press {
    at: POINT,
    island: Island,
    /// From the island's left to the mouse.
    grip: f32,
    moved: bool,
}

struct Strip {
    hwnd: HWND,
    bubble: HWND,
    file: PathBuf,
    bar: Bar,
    icons: Icons,
    buttons: Vec<Button>,
    calling: Vec<isize>,
    shown: Vec<Shown>,
    /// How everything in `shown` was drawn.
    drawn: Option<(UiTheme, f32)>,
    scale: f32,
    /// The part of the screen that Windows keeps free for the bar.
    place: RECT,
    docked: bool,
    /// Tells when the taskbar of Windows moves.
    watch: HWINEVENTHOOK,
    /// Something fills the whole screen.
    covered: bool,
    /// 0 is below the edge of the screen, 1 is up.
    up: Spring,
    hover: Option<(Island, Option<Part>)>,
    press: Option<Press>,
    last: Option<Instant>,
    pet_step: u32,
}

thread_local! {
    static STRIP: RefCell<Option<Strip>> = const { RefCell::new(None) };
}

fn on_strip<T>(work: impl FnOnce(&mut Strip) -> T) -> Option<T> {
    STRIP.with(|strip| strip.try_borrow_mut().ok()?.as_mut().map(work))
}

fn file() -> Result<PathBuf, String> {
    let folder = std::env::var_os("APPDATA").ok_or("APPDATA is not set")?;
    Ok(PathBuf::from(folder).join(r"LyfeOS\Widgets\bar.json"))
}

/// Keeps the bar off the next time, while Widgets does not run.
pub fn stay_off() -> Result<(), String> {
    let file = file()?;
    let Ok(saved) = std::fs::read_to_string(&file) else {
        return Ok(());
    };
    let mut bar = Bar::read(&saved);
    bar.on = false;
    daily_core::storage::atomic_write(&file, bar.write().as_bytes())
        .map_err(|error| error.to_string())
}

/// Shows the bar when it was on the last time.
pub fn start() -> Result<(), String> {
    let file = file()?;
    let saved = std::fs::read_to_string(&file);
    let mut bar = Bar::read(saved.as_deref().unwrap_or_default());
    if saved.is_err() {
        bar.kept.push(folders());
    }
    // `run` ends the program, so the class can stay for good.
    std::mem::forget(AppClass::register(
        CLASS,
        IconKind::Widgets,
        Some(window_proc),
    )?);
    let style = ui::WS_EX_LAYERED | ui::WS_EX_TOOLWINDOW | ui::WS_EX_NOACTIVATE | ui::WS_EX_TOPMOST;
    let hwnd = popup(CLASS, "Bar", style)?;
    let bubble = popup(CLASS, "", style | ui::WS_EX_TRANSPARENT)?;
    let strip = Strip {
        hwnd,
        bubble,
        file,
        bar,
        icons: Icons::new(hwnd, WM_ICON),
        buttons: Vec::new(),
        calling: Vec::new(),
        shown: Vec::new(),
        drawn: None,
        scale: 1.0,
        place: RECT::default(),
        docked: false,
        watch: null_mut(),
        covered: false,
        up: Spring::new(0.0),
        hover: None,
        press: None,
        last: None,
        pet_step: 0,
    };
    STRIP.with(|slot| *slot.borrow_mut() = Some(strip));
    unsafe { ui::RegisterShellHookWindow(hwnd) };
    apply()
}

/// Windows' Explorer, or ours where it is installed.
fn folders() -> App {
    let own = std::env::current_exe().unwrap_or_default();
    let own = own.parent().unwrap_or(&own).to_path_buf();
    if session_core::find_app(&apps::root(), &own, "explorer").is_some() {
        return App::Ours("explorer".into());
    }
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    App::File(format!(r"{windows}\explorer.exe"))
}

/// Before the program ends.
pub fn stop() {
    on_strip(|strip| {
        strip.undock();
        strip.bar.on = false;
        strip.watch_taskbar();
    });
    away::restore();
    STRIP.with(|strip| strip.borrow_mut().take());
}

/// Makes the screen match what is chosen.
fn apply() -> Result<(), String> {
    let (on, alone) = on_strip(|strip| (strip.bar.on, strip.bar.alone)).unwrap_or_default();
    let put_away = if on && alone {
        away::put()
    } else {
        away::restore();
        Ok(())
    };
    dock();
    on_strip(Strip::watch_taskbar);
    look();
    // Asks for the forecast and the events when they are new here.
    with(Widgets::everything);
    refresh();
    put_away
}

/// Changes the bar, remembers it and shows it.
pub fn change(what: impl FnOnce(&mut Bar)) {
    on_strip(|strip| {
        what(&mut strip.bar);
        strip.save();
    });
    if let Err(error) = apply() {
        on_strip(|strip| {
            strip.bar.alone = false;
            strip.save();
        });
        win32::show_error(null_mut(), &error);
    }
    picker::refresh();
}

/// The bar as it is chosen now.
pub fn bar() -> Bar {
    on_strip(|strip| strip.bar.clone()).unwrap_or_else(|| Bar::read(""))
}

/// Takes its place at the bottom of the screen, also after the screen changed.
pub fn dock() {
    on_strip(|strip| {
        if strip.bar.on {
            strip.dock();
        } else {
            strip.undock();
        }
    });
}

/// Looks at the open windows in a moment.
pub fn look_soon() {
    on_strip(|strip| {
        if strip.bar.on {
            unsafe { ui::SetTimer(strip.hwnd, LOOK, LOOK_AFTER, None) };
        }
    });
}

fn look() {
    let kept = on_strip(|strip| strip.bar.on);
    if kept != Some(true) {
        return;
    }
    let mut front = unsafe { ui::GetForegroundWindow() } as isize;
    // Where no other window is open, a minimised one stays the front one.
    if unsafe { ui::IsIconic(front as HWND) } != 0 {
        front = 0;
    }
    // Not inside `on_strip`: Windows may send us messages meanwhile.
    let (open, covered) = apps::open_windows(front);
    on_strip(|strip| {
        strip.calling.retain(|window| *window != front);
        let (before, kept) = (&strip.buttons, &strip.bar.kept);
        strip.buttons = buttons(before, kept, &open, front, &strip.calling);
        strip.cover(covered);
        strip.stand();
    });
    refresh();
}

fn taskbar() -> HWND {
    unsafe { ui::FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null()) }
}

unsafe extern "system" fn moved(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if !hwnd.is_null() && hwnd == taskbar() {
        on_strip(|strip| strip.stand());
    }
}

/// Draws what is new. Cheap when nothing is.
pub fn refresh() {
    let needs = on_strip(|strip| {
        strip.gather();
        strip.needs()
    });
    if let Some(needs) = needs {
        let is_new = with(|app| std::mem::replace(&mut app.bar, needs) != needs);
        if is_new == Some(true) {
            with(Widgets::everything);
            on_strip(Strip::gather);
        }
    }
}

/// What an island says now. `None` leaves it out.
fn content(app: &Widgets, island: Island, pet: bool) -> Option<Content> {
    Some(match island {
        Island::Apps => Content::Apps {
            buttons: Vec::new(),
            more: 0,
        },
        Island::Weather => match app.face(Kind::Weather) {
            Face::Weather(face) => Content::weather(&face),
            _ => return None,
        },
        Island::Event => Content::event(local_time(), app.events()),
        Island::Processor => Content::part(island, app.measured()?[0]),
        Island::Memory => Content::part(island, app.measured()?[1]),
        Island::Disk => Content::part(island, app.measured()?[2]),
        Island::Clock => Content::clock(local_time()),
        Island::Controls => Content::Controls,
        Island::Pet => Content::Pet(chosen_pet(), pet),
        Island::Own(name) => {
            // Its file may be gone for a moment while it is saved.
            let kind = app
                .kinds()
                .into_iter()
                .find(|kind| *kind == Kind::own(name));
            match app.face(kind?) {
                Face::Own(lines) => Content::own(&lines),
                _ => return None,
            }
        }
    })
}

/// The one that sits in the pill of JARVIS.
fn chosen_pet() -> String {
    let folder = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let file = folder
        .unwrap_or_default()
        .join(r"LyfeOS\Settings\config.json");
    let values = session_core::read_values(&file).unwrap_or_default();
    let chosen = values.get("jarvis.pill.companion");
    let chosen = chosen.and_then(|setting| setting["value"].as_str());
    let chosen = chosen.filter(|id| *id != pets::NONE);
    chosen.unwrap_or(pets::DEFAULT).into()
}

/// An island for the picker, with an example where it knows nothing yet.
pub fn preview(kind: Island, theme: UiTheme, scale: f32) -> Option<Picture> {
    let now = with(|app| match kind {
        Island::Processor => Some(Content::part(kind, EXAMPLE_PC[0])),
        Island::Memory => Some(Content::part(kind, EXAMPLE_PC[1])),
        Island::Disk => Some(Content::part(kind, EXAMPLE_PC[2])),
        Island::Event => Some(Content::Event("14:30".into(), "Tea with Aki".into())),
        Island::Weather => Some(match content(app, kind, false) {
            Some(known @ Content::Weather { .. }) => known,
            _ => match Face::example(Kind::Weather, local_time()) {
                Face::Weather(face) => Content::weather(&face),
                _ => return None,
            },
        }),
        _ => content(app, kind, false),
    });
    let drawn = island(&now.flatten()?, &|_| (0.0, 0.0), &|_| None, theme, scale);
    drawn.map(|(picture, _)| picture)
}

impl Strip {
    fn px(&self, value: i32) -> i32 {
        (value as f32 * self.scale).round() as i32
    }

    fn save(&self) {
        // Without it the bar only forgets its order: not worth a pop-up.
        let _ = daily_core::storage::atomic_write(&self.file, self.bar.write().as_bytes());
    }

    fn needs(&self) -> Needs {
        let has = |island| self.bar.on && self.bar.has(island);
        let own = self.bar.places.iter().any(|place| {
            let Island::Own(name) = place.island else {
                return false;
            };
            self.bar.on && place.on && with(|app| app.measures(Kind::own(name))) == Some(true)
        });
        let parts = [Island::Processor, Island::Memory, Island::Disk];
        Needs {
            on: self.bar.on,
            weather: has(Island::Weather),
            calendar: has(Island::Event),
            pc: !self.covered && (own || parts.into_iter().any(has)),
        }
    }

    fn data(&self) -> shell::APPBARDATA {
        shell::APPBARDATA {
            cbSize: size_of::<shell::APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: WM_BAR,
            uEdge: shell::ABE_BOTTOM,
            ..Default::default()
        }
    }

    /// The documented way for a bar to keep a strip of the screen free, so
    /// that large windows end above it.
    fn dock(&mut self) {
        let mut data = self.data();
        let mut screen = gdi::MONITORINFO {
            cbSize: size_of::<gdi::MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            if !self.docked {
                self.docked = shell::SHAppBarMessage(shell::ABM_NEW, &mut data) != 0;
            }
            // The main screen is where 0, 0 is.
            let main = gdi::MonitorFromPoint(POINT::default(), gdi::MONITOR_DEFAULTTOPRIMARY);
            gdi::GetMonitorInfoW(main, &mut screen);
        }
        self.scale = screen_scale((0, 0));
        let high = self.px(HIGH + 2 * EDGE);
        data.rc = screen.rcMonitor;
        data.rc.top = data.rc.bottom - high;
        if self.docked {
            unsafe {
                shell::SHAppBarMessage(shell::ABM_QUERYPOS, &mut data);
                data.rc.top = data.rc.bottom - high;
                shell::SHAppBarMessage(shell::ABM_SETPOS, &mut data);
            }
        }
        let same = |a: RECT, b: RECT| {
            (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom)
        };
        if !same(self.place, data.rc) {
            self.place = data.rc;
            self.line_up(true);
        }
        self.cover(self.covered);
    }

    fn undock(&mut self) {
        if self.docked {
            unsafe { shell::SHAppBarMessage(shell::ABM_REMOVE, &mut self.data()) };
            self.docked = false;
        }
        self.shown.clear();
        self.buttons.clear();
        self.up.put(0.0);
        self.hover = None;
        self.hide_bubble();
        unsafe { ui::ShowWindow(self.hwnd, ui::SW_HIDE) };
    }

    /// In front of every window, but behind the taskbar of Windows while that
    /// is out in the same place: then somebody wants to use it.
    fn stand(&self) {
        let (taskbar, mut its) = (taskbar(), RECT::default());
        let known = !taskbar.is_null() && unsafe { ui::GetWindowRect(taskbar, &mut its) } != 0;
        let is_out =
            known && its.top < self.place.bottom - self.px(8) && its.bottom > self.place.top;
        let after = if is_out { taskbar } else { ui::HWND_TOPMOST };
        let how = ui::SWP_NOMOVE | ui::SWP_NOSIZE | ui::SWP_NOACTIVATE;
        unsafe { ui::SetWindowPos(self.hwnd, after, 0, 0, 0, 0, how) };
    }

    /// Looks at the thread of the taskbar only, which rests most of the time.
    fn watch_taskbar(&mut self) {
        let what = ui::EVENT_OBJECT_LOCATIONCHANGE;
        unsafe {
            if !self.watch.is_null() {
                UnhookWinEvent(self.watch);
                self.watch = null_mut();
            }
            let taskbar = taskbar();
            if self.bar.on && !taskbar.is_null() {
                let mut process = 0;
                let thread = ui::GetWindowThreadProcessId(taskbar, &mut process);
                let how = ui::WINEVENT_OUTOFCONTEXT;
                let none = null_mut();
                self.watch = SetWinEventHook(what, what, none, Some(moved), process, thread, how);
            }
        }
    }

    /// Gives the screen to a film or a game, and comes back after it.
    fn cover(&mut self, covered: bool) {
        self.covered = covered;
        self.up.goal = if covered { 0.0 } else { 1.0 };
        if covered {
            // At once: a game must not wait for us.
            self.up.put(0.0);
            self.hide_bubble();
            unsafe { ui::ShowWindow(self.hwnd, ui::SW_HIDE) };
        } else {
            self.move_on();
        }
    }

    /// Reads what every island says and draws those where that is new.
    fn gather(&mut self) {
        if !self.bar.on {
            return;
        }
        let Some(theme) = with(|app| app.theme) else {
            return;
        };
        let how = Some((theme, self.scale));
        if self.drawn != how {
            if self.drawn.is_some_and(|(_, scale)| scale != self.scale) {
                self.icons.forget();
            }
            self.drawn = how;
            self.shown.clear();
        }
        let sides = [self.px(ICON), self.px(ICON_NEAR)];
        for button in &self.buttons {
            self.icons.want(&button.app, sides);
        }
        let moving = self.pet_step % 2 == 1;
        let islands = self.bar.places.iter().filter(|place| place.on);
        let islands: Vec<Island> = islands.map(|place| place.island).collect();
        let wanted: Option<Vec<(Island, Content)>> = with(|app| {
            let content = |island| Some((island, content(app, island, moving)?));
            islands.into_iter().filter_map(content).collect()
        });
        let Some(wanted) = wanted else { return };
        let mut changed = wanted.len() != self.shown.len();
        let mut old = std::mem::take(&mut self.shown);
        for (index, (island, content)) in wanted.into_iter().enumerate() {
            let at = old.iter().position(|shown| shown.island == island);
            changed |= at != Some(0);
            let content = match content {
                Content::Apps { .. } => Content::Apps {
                    buttons: self.buttons.clone(),
                    more: 0,
                },
                other => other,
            };
            let before = at.map(|at| old.remove(at));
            if let Some(before) = before {
                let same = match (&before.content, &content) {
                    // Some may be left out for want of room.
                    (Content::Apps { buttons, more }, Content::Apps { buttons: all, .. }) => {
                        buttons[..] == all[..all.len() - more.min(&all.len())]
                            && buttons.len() + more == all.len()
                    }
                    (one, two) => one == two,
                };
                self.shown.push(before);
                if same {
                    continue;
                }
                self.shown[index].content = content;
            } else {
                self.shown.push(Shown {
                    island,
                    content,
                    picture: Picture {
                        width: 0,
                        height: 0,
                        pixels: Vec::new(),
                    },
                    spans: Vec::new(),
                    left: Spring::new(f32::NAN),
                    moving: Vec::new(),
                });
            }
            changed = true;
            self.draw(index);
        }
        if changed {
            self.fit();
            self.line_up(false);
            let words = self.shown.iter();
            let words = words.map(|shown| shown.content.spoken(shown.island));
            let words: Vec<String> = words.collect();
            win32::set_text(self.hwnd, &format!("Bar. {}", words.join(". ")));
        }
    }

    fn draw(&mut self, index: usize) {
        let Some((theme, scale)) = self.drawn else {
            return;
        };
        let shown = &self.shown[index];
        let moves = |part: Part| {
            let moving = shown.moving.iter().find(|moving| moving.part == part);
            moving.map_or((0.0, 0.0), |moving| (moving.near.at, moving.hop()))
        };
        let icons = |app: &App| self.icons.get(app);
        if let Some((picture, spans)) = island(&shown.content, &moves, &icons, theme, scale) {
            self.shown[index].picture = picture;
            self.shown[index].spans = spans;
        }
    }

    /// Leaves out the last apps when the row is wider than the screen.
    fn fit(&mut self) {
        let room = self.place.right - self.place.left - 2 * self.px(EDGE);
        let gaps = self.px(GAP) * (self.shown.len() as i32 - 1).max(0);
        let whole: i32 = self.shown.iter().map(|shown| shown.picture.width).sum();
        let too_much = whole + gaps - room;
        if too_much <= 0 || room <= 0 {
            return;
        }
        let find = |shown: &Shown| shown.island == Island::Apps;
        let Some(index) = self.shown.iter().position(find) else {
            return;
        };
        if let Content::Apps { buttons, more } = &mut self.shown[index].content {
            // One more, for the number that says how many are missing.
            let slot = (SLOT as f32 * self.scale) as i32;
            let out = (too_much + slot - 1) / slot + 1;
            let out = (out as usize).min(buttons.len());
            buttons.truncate(buttons.len() - out);
            *more = out;
        }
        self.draw(index);
    }

    /// Gives every island its place in the row. `at_once` without gliding.
    fn line_up(&mut self, at_once: bool) {
        let widths: Vec<i32> = self.shown.iter().map(|one| one.picture.width).collect();
        let room = self.place.right - self.place.left;
        let lefts = row(&widths, self.px(GAP), room);
        let held = self.press.as_ref().filter(|press| press.moved);
        let held = held.map(|press| press.island);
        for (shown, left) in self.shown.iter_mut().zip(lefts) {
            if held == Some(shown.island) {
                continue;
            }
            if at_once || shown.left.at.is_nan() {
                shown.left.put(left as f32);
            } else {
                shown.left.goal = left as f32;
            }
        }
        self.move_on();
    }

    /// Shows the next moment, and comes back until everything rests.
    fn move_on(&mut self) {
        if self.covered || !self.bar.on || self.place.right == 0 {
            return;
        }
        let now = Instant::now();
        let passed = self.last.map_or(0.0, |last| (now - last).as_secs_f32());
        // After a pause the first step is a small one.
        let passed = passed.min(0.05);
        let still = reduced_motion();
        let step = |spring: &mut Spring| {
            if still {
                spring.put(spring.goal);
            } else {
                spring.step(passed);
            }
        };
        step(&mut self.up);
        let mut rests = self.up.rests(0.002);
        for index in 0..self.shown.len() {
            let shown = &mut self.shown[index];
            step(&mut shown.left);
            rests &= shown.left.rests(0.4);
            if shown.moving.is_empty() {
                continue;
            }
            for moving in &mut shown.moving {
                step(&mut moving.near);
                let over = |start: Instant| still || start.elapsed().as_secs_f32() >= HOP;
                moving.hop = moving.hop.filter(|start| !over(*start));
            }
            self.draw(index);
            let moving = &mut self.shown[index].moving;
            rests &= moving.iter().all(Moving::rests);
            // One that is back where it was needs no more care.
            moving.retain(|moving| !moving.rests() || moving.near.goal != 0.0);
        }
        self.last = (!rests).then_some(now);
        unsafe {
            if rests {
                ui::KillTimer(self.hwnd, TICK);
            } else {
                ui::SetTimer(self.hwnd, TICK, TICK_EVERY, None);
            }
        }
        self.present();
    }

    fn present(&self) {
        let (width, height) = (
            self.place.right - self.place.left,
            self.place.bottom - self.place.top,
        );
        if width <= 0 || height <= 0 {
            return;
        }
        let mut pixels = vec![0u32; (width * height) as usize];
        let down = ((1.0 - self.up.at) * height as f32).round() as i32;
        let held = self.press.as_ref().filter(|press| press.moved);
        let held = held.map(|press| press.island);
        // The one that is dragged goes over the others.
        let (top, rest): (Vec<&Shown>, Vec<&Shown>) = self
            .shown
            .iter()
            .partition(|shown| Some(shown.island) == held);
        for shown in rest.into_iter().chain(top) {
            let picture = &shown.picture;
            let left = shown.left.at.round() as i32;
            let top = self.px(EDGE) + down;
            // From an island to the edge of the screen is the island too: the
            // edge is where the mouse stops by itself.
            for y in top.max(0)..height {
                for x in left.max(0)..(left + picture.width).min(width) {
                    let pixel = &mut pixels[(y * width + x) as usize];
                    let row = y - top;
                    let new = if row < picture.height {
                        picture.pixels[(row * picture.width + x - left) as usize]
                    } else {
                        0
                    };
                    *pixel = on_top(new, *pixel).max(0x0100_0000);
                }
            }
        }
        let picture = Picture {
            width,
            height,
            pixels,
        };
        show(self.hwnd, (self.place.left, self.place.top), &picture);
    }

    /// The island and the part under a point of the strip.
    fn at(&self, x: i32) -> Option<(Island, Option<Part>)> {
        let shown = self.shown.iter().find(|shown| {
            let left = shown.left.at.round() as i32;
            (left..left + shown.picture.width).contains(&x)
        })?;
        let inside = x - shown.left.at.round() as i32;
        let part = shown
            .spans
            .iter()
            .find(|(_, left, right)| (*left..*right).contains(&inside));
        Some((shown.island, part.map(|(part, ..)| *part)))
    }

    fn moving(&mut self, (island, part): (Island, Part)) -> Option<&mut Moving> {
        let mut islands = self.shown.iter_mut();
        let shown = islands.find(|shown| shown.island == island)?;
        let known = shown.moving.iter().position(|moving| moving.part == part);
        let index = known.unwrap_or_else(|| {
            shown.moving.push(Moving {
                part,
                near: Spring::new(0.0),
                hop: None,
            });
            shown.moving.len() - 1
        });
        Some(&mut shown.moving[index])
    }

    fn point_at(&mut self, new: Option<(Island, Option<Part>)>) {
        if new == self.hover {
            return;
        }
        for (hover, goal) in [(self.hover, 0.0), (new, 1.0)] {
            if let Some((island, Some(part))) = hover {
                if let Some(moving) = self.moving((island, part)) {
                    moving.near.goal = goal;
                }
            }
        }
        let was_open = unsafe { ui::IsWindowVisible(self.bubble) } != 0;
        self.hide_bubble();
        self.hover = new;
        if new.is_some() {
            // From one icon to the next there is nothing to wait for.
            let after = if was_open { 10 } else { BUBBLE_AFTER };
            unsafe { ui::SetTimer(self.hwnd, BUBBLE, after, None) };
        }
        self.move_on();
    }

    fn hide_bubble(&self) {
        unsafe {
            ui::KillTimer(self.hwnd, BUBBLE);
            ui::ShowWindow(self.bubble, ui::SW_HIDE);
        }
    }

    /// The words above what the mouse is on.
    fn show_bubble(&mut self) {
        unsafe { ui::KillTimer(self.hwnd, BUBBLE) };
        let (Some((island, part)), Some((theme, scale)), None) =
            (self.hover, self.drawn, &self.press)
        else {
            return;
        };
        let Some(shown) = self.shown.iter().find(|shown| shown.island == island) else {
            return;
        };
        let words = match part {
            Some(part) => self.part_words(part),
            None => words(island, &shown.content),
        };
        let span = shown.spans.iter().find(|(known, ..)| Some(*known) == part);
        let (from, to) = span.map_or((0, shown.picture.width), |(_, from, to)| (*from, *to));
        let middle = self.place.left + shown.left.at as i32 + (from + to) / 2;
        let Some(picture) = bubble(&words, theme, scale) else {
            return;
        };
        let edge = self.px(EDGE);
        let left = (middle - picture.width / 2)
            .min(self.place.right - edge - picture.width)
            .max(self.place.left + edge);
        let top = self.place.top - picture.height;
        show(self.bubble, (left, top), &picture);
        win32::set_text(self.bubble, &words);
        let how = ui::SWP_NOMOVE | ui::SWP_NOSIZE | ui::SWP_NOACTIVATE;
        unsafe { ui::SetWindowPos(self.bubble, ui::HWND_TOPMOST, 0, 0, 0, 0, how) };
    }

    fn part_words(&self, part: Part) -> String {
        match part {
            Part::Launcher => "Launcher".into(),
            Part::ControlCentre => "Control Centre".into(),
            Part::Corner => "Windows icons".into(),
            Part::More => "More apps".into(),
            Part::App(index) => {
                self.buttons
                    .get(index)
                    .map_or(String::new(), |button| match &button.windows[..] {
                        [] => button.app.name(),
                        [(_, title)] => title.clone(),
                        all => format!("{}, {} windows", button.app.name(), all.len()),
                    })
            }
        }
    }

    fn press(&mut self, at: POINT) {
        let x = at.x - self.place.left;
        self.hide_bubble();
        if let Some((island, _)) = self.at(x) {
            let shown = self.shown.iter().find(|shown| shown.island == island);
            self.press = Some(Press {
                at,
                island,
                grip: x as f32 - shown.map_or(0.0, |shown| shown.left.at),
                moved: false,
            });
        }
    }

    /// The dragged island follows the mouse; the others make room.
    fn pull(&mut self, at: POINT) {
        let x = at.x - self.place.left;
        let still = self.px(STILL);
        let Some(press) = &mut self.press else {
            return;
        };
        press.moved |= (at.x - press.at.x).abs() >= still;
        if !press.moved {
            return;
        }
        let (island, left) = (press.island, x as f32 - press.grip);
        let Some(index) = self.shown.iter().position(|shown| shown.island == island) else {
            return;
        };
        self.shown[index].left.put(left);
        let middle = left as i32 + self.shown[index].picture.width / 2;
        let goal = |shown: &Shown| shown.left.goal as i32;
        let lefts: Vec<i32> = self.shown.iter().map(goal).collect();
        let widths: Vec<i32> = self.shown.iter().map(|one| one.picture.width).collect();
        let others = |over: &usize| *over != index;
        // Its own place comes first in the list when it is over both.
        let to = (0..lefts.len())
            .filter(others)
            .find(|one| over(middle, &lefts[*one..=*one], &widths[*one..=*one]).is_some());
        if let Some(to) = to {
            // Only once it would not go back at once: past the other's middle.
            let other = lefts[to] + widths[to] / 2;
            if (to > index) == (middle > other) || (middle - other).abs() < still {
                self.bar.move_to(island, self.shown[to].island);
                let moved = self.shown.remove(index);
                self.shown.insert(to, moved);
                return self.line_up(false);
            }
        }
        self.move_on();
    }

    /// Ends a press. What was clicked, when it was a click.
    fn let_go(&mut self, at: POINT) -> Option<(Island, Option<Part>)> {
        let press = self.press.take()?;
        if press.moved {
            self.save();
            self.line_up(false);
            return None;
        }
        let clicked = self.at(at.x - self.place.left)?;
        (clicked.0 == press.island).then_some(clicked)
    }

    fn hop(&mut self, island: Island, part: Part) {
        if let Some(moving) = self.moving((island, part)).filter(|_| !reduced_motion()) {
            moving.hop = Some(Instant::now());
            self.move_on();
        }
    }
}

/// Premultiplied `new` over `old`.
fn on_top(new: u32, old: u32) -> u32 {
    let (new, old) = (new.to_le_bytes(), old.to_le_bytes());
    let rest = 255 - u32::from(new[3]);
    if rest == 0 {
        return u32::from_le_bytes(new);
    }
    let part = |at: usize| (u32::from(new[at]) + u32::from(old[at]) * rest / 255) as u8;
    u32::from_le_bytes([part(0), part(1), part(2), part(3)])
}

fn words(island: Island, content: &Content) -> String {
    match island {
        Island::Weather => match with(|app| app.face(Kind::Weather)) {
            Some(Face::Weather(WeatherFace::Known { words, advice, .. })) => {
                format!("{words}. {advice}. Data by Open-Meteo.com")
            }
            Some(Face::Weather(WeatherFace::Failed(error))) => error,
            _ => "Pick your city in Weather".into(),
        },
        Island::Clock => local_time().format("%A %-d %B").to_string(),
        Island::Event | Island::Own(_) => content.spoken(island),
        _ => island.name().into(),
    }
}

fn click(island: Island, part: Option<Part>) {
    match (island, part) {
        (_, Some(Part::Launcher)) => {
            on_strip(|strip| strip.hop(island, Part::Launcher));
            if !try_app("launcher", &[]) {
                apps::windows_key(None);
            }
        }
        (_, Some(Part::ControlCentre)) => {
            if !try_app("control-centre", &[]) {
                apps::windows_key(Some(b'A'));
            }
        }
        // Windows brings its own taskbar out for this, also when it hides.
        (_, Some(Part::Corner)) => apps::windows_key(Some(b'B')),
        (_, Some(Part::More)) => more(),
        (_, Some(Part::App(index))) => {
            let button = on_strip(|strip| strip.buttons.get(index).cloned()).flatten();
            let Some(button) = button else { return };
            match button.click() {
                Click::Start => {
                    on_strip(|strip| strip.hop(island, Part::App(index)));
                    apps::start(&button.app);
                }
                Click::Show(window) => apps::show(window),
                Click::Minimise(window) => apps::minimise(window),
                Click::Choose => choose(&button),
            }
        }
        (Island::Clock | Island::Event, _) => {
            if !try_app("calendar", &["flyout"]) {
                apps::windows_key(Some(b'N'));
            }
        }
        (Island::Weather, _) => open(Kind::Weather),
        (Island::Processor | Island::Memory | Island::Disk, _) => open(Kind::Pc),
        (Island::Own(name), _) => open(Kind::own(name)),
        (Island::Pet, _) => {
            on_strip(|strip| {
                if !reduced_motion() {
                    strip.pet_step = PET_STEPS;
                    unsafe { ui::SetTimer(strip.hwnd, PET, PET_EVERY, None) };
                }
            });
        }
        (Island::Apps | Island::Controls, None) => {}
    }
}

/// A menu above the bar, where the mouse is. Gives the number of the chosen
/// line, from 1; an empty line is a rule, and one that starts with a tick has
/// one.
fn menu(lines: &[String]) -> usize {
    let Some((hwnd, top)) = on_strip(|strip| {
        strip.hide_bubble();
        (strip.hwnd, strip.place.top)
    }) else {
        return 0;
    };
    unsafe {
        let menu = ui::CreatePopupMenu();
        for (index, line) in lines.iter().enumerate() {
            let words = line.trim_start_matches('✓');
            let flags = match line.as_str() {
                "" => ui::MF_SEPARATOR,
                _ if words != line => ui::MF_STRING | ui::MF_CHECKED,
                _ => ui::MF_STRING,
            };
            // Windows takes a single & for the key of a line.
            let words = wide(&words.replace('&', "&&"));
            ui::AppendMenuW(menu, flags, index + 1, words.as_ptr());
        }
        ui::SetForegroundWindow(hwnd);
        let how = ui::TPM_RETURNCMD | ui::TPM_NONOTIFY | ui::TPM_RIGHTBUTTON | ui::TPM_BOTTOMALIGN;
        let chosen = ui::TrackPopupMenu(menu, how, mouse().x, top, 0, hwnd, std::ptr::null());
        // Without this the menu can stay open after clicking elsewhere.
        ui::PostMessageW(hwnd, ui::WM_NULL, 0, 0);
        ui::DestroyMenu(menu);
        chosen as usize
    }
}

fn choose(button: &Button) {
    let titles: Vec<String> = button
        .windows
        .iter()
        .map(|(_, title)| title.clone())
        .collect();
    if let Some((window, _)) = menu(&titles)
        .checked_sub(1)
        .and_then(|at| button.windows.get(at))
    {
        apps::show(*window);
    }
}

/// The apps that did not fit.
fn more() {
    let hidden = on_strip(|strip| {
        let shown = strip.shown.iter().find_map(|shown| match &shown.content {
            Content::Apps { buttons, .. } => Some(buttons.len()),
            _ => None,
        });
        strip.buttons[shown.unwrap_or(0).min(strip.buttons.len())..].to_vec()
    });
    let hidden = hidden.unwrap_or_default();
    let name = |button: &Button| match &button.windows[..] {
        [(_, title)] => title.clone(),
        _ => button.app.name(),
    };
    let names: Vec<String> = hidden.iter().map(name).collect();
    let Some(button) = menu(&names).checked_sub(1).and_then(|at| hidden.get(at)) else {
        return;
    };
    match button.click() {
        Click::Start => apps::start(&button.app),
        Click::Show(window) | Click::Minimise(window) => apps::show(window),
        Click::Choose => choose(button),
    }
}

#[derive(Clone)]
enum Choice {
    Show(isize),
    Start(App),
    Keep(App, bool),
    Close(Vec<isize>),
    Open(Kind),
    TakeOff(Island),
    Page(&'static str),
    Picker,
    Alone(bool),
    Off,
    Rule,
}

/// The menu of an island or an app.
fn context(island: Island, part: Option<Part>) {
    use Choice::*;
    let bar = bar();
    let mut lines: Vec<(String, Choice)> = Vec::new();
    let mut add = |words: &str, choice: Choice| lines.push((words.into(), choice));
    let button = match part {
        Some(Part::App(index)) => on_strip(|strip| strip.buttons.get(index).cloned()).flatten(),
        _ => None,
    };
    if let Some(button) = button {
        for (window, title) in &button.windows {
            add(title, Show(*window));
        }
        if !button.windows.is_empty() {
            add("", Rule);
        }
        let start = if button.windows.is_empty() {
            "Open"
        } else {
            "Open another"
        };
        add(start, Start(button.app.clone()));
        let kept = bar.kept.iter().any(|app| app.is(&button.app));
        let tick = if kept { "✓" } else { "" };
        add(&format!("{tick}Pin to the bar"), Keep(button.app, !kept));
        let all: Vec<isize> = button.windows.iter().map(|(window, _)| *window).collect();
        match all.len() {
            0 => {}
            1 => add("Close window", Close(all)),
            count => add(&format!("Close {count} windows"), Close(all)),
        }
        add("", Rule);
    } else if island != Island::Apps {
        match island {
            Island::Weather => {
                add("Open Weather", Open(Kind::Weather));
                add("Weather data by Open-Meteo.com", Page(OPEN_METEO));
                add("Licence CC BY 4.0", Page(LICENCE));
            }
            Island::Clock | Island::Event => add("Open Calendar", Open(Kind::Calendar)),
            Island::Processor | Island::Memory | Island::Disk => {
                add("Open Task Manager", Open(Kind::Pc));
            }
            _ => {}
        }
        add(
            &format!("Take {} off the bar", island.name()),
            TakeOff(island),
        );
        add("", Rule);
    }
    add("Choose widgets", Picker);
    let tick = if bar.alone { "✓" } else { "" };
    add(
        &format!("{tick}Hide the Windows taskbar"),
        Alone(!bar.alone),
    );
    add("Turn the bar off", Off);
    add("", Rule);
    add("Style after Smooth by fursonek", Page(SMOOTH));
    let words: Vec<String> = lines.iter().map(|(words, _)| words.clone()).collect();
    let chosen = menu(&words).checked_sub(1).and_then(|at| lines.get(at));
    match chosen.map(|(_, choice)| choice.clone()) {
        Some(Show(window)) => apps::show(window),
        Some(Start(app)) => apps::start(&app),
        Some(Keep(app, on)) => change(|bar| {
            bar.kept.retain(|kept| !kept.is(&app));
            if on {
                bar.kept.push(app);
            }
        }),
        Some(Close(windows)) => windows.into_iter().for_each(apps::close),
        Some(Open(Kind::Calendar)) => open_app("calendar", "Calendar"),
        Some(Open(kind)) => open(kind),
        Some(TakeOff(island)) => change(|bar| bar.turn(island, false)),
        Some(Page(address)) => open_outside(address),
        Some(Picker) => {
            picker::turn_to_bar();
            open_picker();
        }
        Some(Alone(on)) => change(|bar| bar.alone = on),
        Some(Off) => {
            change(|bar| bar.on = false);
            crate::windows::stop_if_done();
        }
        Some(Rule) | None => {}
    }
}

fn mouse() -> POINT {
    let mut at = POINT::default();
    unsafe { ui::GetCursorPos(&mut at) };
    at
}

fn under_mouse() -> Option<(Island, Option<Part>)> {
    on_strip(|strip| strip.at(mouse().x - strip.place.left)).flatten()
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    thread_local! {
        static NEWS: [u32; 2] = [apps::message("SHELLHOOK"), apps::message("TaskbarCreated")];
    }
    match message {
        ui::WM_MOUSEACTIVATE => return ui::MA_NOACTIVATE as isize,
        ui::WM_MOUSEMOVE => {
            let mut leave = input::TRACKMOUSEEVENT {
                cbSize: size_of::<input::TRACKMOUSEEVENT>() as u32,
                dwFlags: input::TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            input::TrackMouseEvent(&mut leave);
            on_strip(|strip| {
                let at = mouse();
                if strip.press.is_some() {
                    strip.pull(at);
                } else {
                    strip.point_at(strip.at(at.x - strip.place.left));
                }
            });
        }
        WM_MOUSELEAVE => {
            on_strip(|strip| strip.point_at(None));
        }
        ui::WM_LBUTTONDOWN => {
            input::SetCapture(hwnd);
            on_strip(|strip| strip.press(mouse()));
        }
        ui::WM_LBUTTONUP => {
            let clicked = on_strip(|strip| strip.let_go(mouse())).flatten();
            input::ReleaseCapture();
            if let Some((island, part)) = clicked {
                click(island, part);
            }
        }
        // Taken away in the middle of a drag, for example by Alt+Tab.
        ui::WM_CAPTURECHANGED => {
            on_strip(|strip| {
                strip.let_go(POINT {
                    x: i32::MIN / 2,
                    y: 0,
                })
            });
        }
        ui::WM_MBUTTONUP => {
            if let Some((_, Some(Part::App(index)))) = under_mouse() {
                let app = on_strip(|strip| Some(strip.buttons.get(index)?.app.clone()));
                if let Some(app) = app.flatten() {
                    apps::start(&app);
                }
            }
        }
        ui::WM_RBUTTONUP => {
            if let Some((island, part)) = under_mouse() {
                context(island, part);
            }
        }
        ui::WM_TIMER => match wparam {
            TICK => {
                on_strip(Strip::move_on);
            }
            BUBBLE => {
                on_strip(Strip::show_bubble);
            }
            PET => {
                on_strip(|strip| {
                    strip.pet_step = strip.pet_step.saturating_sub(1);
                    if strip.pet_step == 0 {
                        ui::KillTimer(hwnd, PET);
                    }
                });
                refresh();
            }
            _ => {
                ui::KillTimer(hwnd, LOOK);
                look();
            }
        },
        WM_ICON => {
            let found = Box::from_raw(lparam as *mut Found);
            on_strip(|strip| {
                strip.icons.take(*found);
                let find = |shown: &Shown| shown.island == Island::Apps;
                if let Some(index) = strip.shown.iter().position(find) {
                    strip.draw(index);
                    strip.move_on();
                }
            });
        }
        WM_BAR if wparam == shell::ABN_POSCHANGED as usize => {
            // Another bar came or went, perhaps that of Windows.
            on_strip(Strip::dock);
        }
        WM_BAR => look_soon(),
        // Setup closes every window of an app; the hidden one does the work.
        ui::WM_CLOSE => {}
        message if message == NEWS.with(|news| news[0]) => {
            let what = wparam as u32;
            on_strip(|strip| {
                if what == ui::HSHELL_REDRAW | ui::HSHELL_HIGHBIT {
                    strip.calling.push(lparam);
                }
            });
            look_soon();
        }
        message if message == NEWS.with(|news| news[1]) => {
            // Explorer started again and knows nothing of us.
            on_strip(|strip| strip.docked = false);
            if let Err(error) = apply() {
                win32::show_error(null_mut(), &error);
            }
        }
        _ => return ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
    0
}
