//! Recording and playing. Recording uses Windows' low-level input hooks, which
//! run in this program: nothing is loaded into other programs. The hooks exist
//! only while something is recorded or played.

#![allow(unsafe_code)]

use automation_macros::{
    absolute, window_kind, Button, Event, Holding, KeyGate, Macro, Screen, Step, Window,
    MAX_EVENTS, MAX_LENGTH_MS,
};
use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{CUIAutomation8, IUIAutomation2};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse as keys;
use windows_sys::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;
use workspaces_core::DenyList;

/// Marks what this program sends, so its own Esc does not stop it.
const OURS: usize = 0x4C79_6665;
const LOOK_EVERY: Duration = Duration::from_millis(30);
/// The mouse is written down at most this often.
const MOVE_EVERY_MS: u32 = 10;
/// Stopping reacts within this time.
const SLICE: Duration = Duration::from_millis(15);
/// Time for the windows to settle before a macro starts.
const SETTLE: Duration = Duration::from_millis(600);
const BETWEEN_ROUNDS: Duration = Duration::from_millis(100);
const FULL_SCREEN_EVERY: Duration = Duration::from_millis(200);
/// How long a click waits for its window, which can open slower than before.
const WINDOW_WAIT: Duration = Duration::from_secs(5);
/// How Windows marks a character that has no key of its own.
const VK_PACKET: u16 = 0xE7;

pub enum News {
    Recorded(Recording),
    /// `Err` says why it stopped early; `Ok(false)` is the user's own stop.
    Played(Result<bool, String>),
}

#[derive(Default)]
pub struct Recording {
    pub events: Vec<Event>,
    /// Keys left out because a password field may have had the keyboard.
    pub dropped: usize,
    pub trouble: Option<String>,
}

/// A recording or a playing macro. Dropping it stops it.
pub struct Job {
    stop: Arc<AtomicBool>,
    /// The clicks recorded so far, or the round that is playing, from 1.
    pub count: Arc<AtomicU32>,
    pub began: Instant,
}

impl Job {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    fn new() -> Self {
        Self {
            stop: Arc::default(),
            count: Arc::default(),
            began: Instant::now(),
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn screen() -> Screen {
    let get = |what| unsafe { ui::GetSystemMetrics(what) };
    Screen {
        left: get(ui::SM_XVIRTUALSCREEN),
        top: get(ui::SM_YVIRTUALSCREEN),
        width: get(ui::SM_CXVIRTUALSCREEN),
        height: get(ui::SM_CYVIRTUALSCREEN),
    }
}

// Which windows are left alone

/// Remembers the last answer, because this is asked for every step.
#[derive(Default)]
struct Guard {
    deny: DenyList,
    last: Option<(isize, Option<&'static str>)>,
    full_screen: Option<(Instant, bool)>,
}

impl Guard {
    /// Why nothing may be recorded or played while this window is used.
    fn window(&mut self, hwnd: HWND) -> Option<&'static str> {
        if hwnd.is_null() {
            return None; // Between two windows.
        }
        match self.last {
            Some((known, answer)) if known == hwnd as isize => answer,
            _ => {
                let answer = self.ask(hwnd);
                self.last = Some((hwnd as isize, answer));
                answer
            }
        }
    }

    fn front(&mut self) -> Option<&'static str> {
        let recent = self
            .full_screen
            .filter(|(when, _)| when.elapsed() < FULL_SCREEN_EVERY);
        let (_, full_screen) = *self.full_screen.insert(recent.unwrap_or_else(|| {
            let mut state = 0;
            let asked = unsafe { SHQueryUserNotificationState(&mut state) };
            let game = asked == 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN;
            (Instant::now(), game)
        }));
        if full_screen {
            return Some("a full-screen game is running");
        }
        self.window(unsafe { ui::GetForegroundWindow() })
    }

    fn ask(&self, hwnd: HWND) -> Option<&'static str> {
        unsafe {
            let mut process = 0;
            ui::GetWindowThreadProcessId(hwnd, &mut process);
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
            if handle.is_null() {
                return Some("Windows does not say which app is in front");
            }
            let mut path = [0u16; 1024];
            let mut length = path.len() as u32;
            let named = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length) != 0;
            let elevated = elevated(handle);
            CloseHandle(handle);
            if !named {
                return Some("Windows does not say which app is in front");
            }
            if self
                .deny
                .denies(&String::from_utf16_lossy(&path[..length as usize]))
            {
                return Some("a game, game launcher or anti-cheat is in front");
            }
            // Windows blocks this anyway; saying so beats a macro that does nothing.
            (elevated && !self::elevated(GetCurrentProcess()))
                .then_some("an administrator window is in front")
        }
    }
}

unsafe fn elevated(process: windows_sys::Win32::Foundation::HANDLE) -> bool {
    let mut token = null_mut();
    if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
        return true;
    }
    let mut answer = TOKEN_ELEVATION::default();
    let mut size = size_of::<TOKEN_ELEVATION>() as u32;
    let asked = GetTokenInformation(
        token,
        TokenElevation,
        (&raw mut answer).cast(),
        size,
        &mut size,
    );
    CloseHandle(token);
    asked == 0 || answer.TokenIsElevated != 0
}

// Password fields

struct Look(IUIAutomation2);

impl Look {
    fn new() -> Result<Self, String> {
        let make = || unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            // An app that hangs costs less waiting; without this it still works.
            let _ = automation.SetConnectionTimeout(500);
            let _ = automation.SetTransactionTimeout(500);
            windows::core::Result::Ok(Self(automation))
        };
        make().map_err(|error| {
            format!("Windows' accessibility service did not start, so password fields cannot be recognised: {error}")
        })
    }

    /// No password field has the keyboard, and Windows is sure of it.
    fn safe(&self) -> bool {
        if classic_password_field() {
            return false;
        }
        let password = unsafe {
            self.0
                .GetFocusedElement()
                .and_then(|it| it.CurrentIsPassword())
        };
        password.is_ok_and(|password| !password.as_bool())
    }
}

/// The old kind of field, which can be recognised without asking its app.
fn classic_password_field() -> bool {
    unsafe {
        let mut info = ui::GUITHREADINFO {
            cbSize: size_of::<ui::GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if ui::GetGUIThreadInfo(0, &mut info) == 0 || info.hwndFocus.is_null() {
            return false;
        }
        let mut class = [0u16; 128];
        let length = ui::GetClassNameW(info.hwndFocus, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
        let style = ui::GetWindowLongW(info.hwndFocus, ui::GWL_STYLE);
        class.to_lowercase().contains("edit") && style & ui::ES_PASSWORD != 0
    }
}

// Hooks

struct Listener {
    began: Instant,
    tell: Sender<Event>,
    last_move: u32,
    /// Came too soon after another move. Kept if the mouse then rested there.
    skipped: Option<Event>,
    clicks: Arc<AtomicU32>,
}

thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
    static ESCAPE: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// A thread with its own hooks. Windows calls them on that thread.
struct Hooks {
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl Hooks {
    fn start(
        hooks: &'static [(i32, ui::HOOKPROC)],
        prepare: impl FnOnce() + Send + 'static,
    ) -> Result<Self, String> {
        let (ready, answer) = channel();
        let join = thread::spawn(move || unsafe {
            prepare();
            let module = GetModuleHandleW(std::ptr::null());
            let set: Vec<_> = hooks
                .iter()
                .map(|(kind, call)| ui::SetWindowsHookExW(*kind, *call, module, 0))
                .collect();
            let mut message = ui::MSG::default();
            // Makes the queue that the end is posted to.
            ui::PeekMessageW(&mut message, null_mut(), 0, 0, ui::PM_NOREMOVE);
            let all = set.iter().all(|hook| !hook.is_null());
            let _ = ready.send(all.then(|| GetCurrentThreadId()));
            if all {
                while ui::GetMessageW(&mut message, null_mut(), 0, 0) > 0 {}
            }
            for hook in set.into_iter().filter(|hook| !hook.is_null()) {
                ui::UnhookWindowsHookEx(hook);
            }
        });
        match answer.recv() {
            Ok(Some(thread)) => Ok(Self {
                thread,
                join: Some(join),
            }),
            _ => Err("Windows did not allow listening to the mouse and keyboard".into()),
        }
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        unsafe {
            ui::PostThreadMessageW(self.thread, ui::WM_QUIT, 0, 0);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn is_own(hwnd: HWND) -> bool {
    let mut process = 0;
    unsafe {
        ui::GetWindowThreadProcessId(hwnd, &mut process);
        process == GetCurrentProcessId()
    }
}

// Finding a window again

fn root_at(x: i32, y: i32) -> HWND {
    unsafe { ui::GetAncestor(ui::WindowFromPoint(POINT { x, y }), ui::GA_ROOT) }
}

/// `None` for a window that Windows keeps to itself.
fn look_at(hwnd: HWND) -> Option<Window> {
    unsafe {
        let mut process = 0;
        ui::GetWindowThreadProcessId(hwnd, &mut process);
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return None;
        }
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let named = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length) != 0;
        CloseHandle(handle);
        let mut rect = RECT::default();
        if !named || ui::GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&path[..length as usize]);
        let mut class = [0u16; 256];
        let length = ui::GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
        Some(Window {
            app: path.rsplit('\\').next().unwrap_or_default().to_owned(),
            kind: window_kind(&class).to_owned(),
            left: rect.left,
            top: rect.top,
            width: rect.right - rect.left,
            height: rect.bottom - rect.top,
        })
    }
}

/// The open window that is most like this one: the same size if there is one,
/// and else the one in front.
fn find_again(wanted: &Window) -> Option<(HWND, Window)> {
    unsafe extern "system" fn add(hwnd: HWND, all: isize) -> i32 {
        let mut hidden = 0u32;
        // Fails on systems without it, and then nothing is hidden this way.
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&raw mut hidden).cast(), 4);
        if ui::IsWindowVisible(hwnd) != 0 && ui::IsIconic(hwnd) == 0 && hidden == 0 {
            (*(all as *mut Vec<HWND>)).push(hwnd);
        }
        1
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        ui::EnumWindows(Some(add), &raw mut all as isize);
    }
    let same = all
        .into_iter()
        .filter_map(|hwnd| Some((hwnd, look_at(hwnd)?)));
    let mut same: Vec<_> = same.filter(|(_, it)| it.same_kind(wanted)).collect();
    let best = same.iter().position(|(_, it)| it.same_size(wanted));
    (!same.is_empty()).then(|| same.swap_remove(best.unwrap_or(0)))
}

/// How far a window has moved since the recording, once a click there reaches it.
/// `Ok(None)` when the user stopped it.
fn aim(
    wanted: &Window,
    (x, y): (i32, i32),
    stop: &AtomicBool,
) -> Result<Option<(i32, i32)>, String> {
    let give_up = Instant::now() + WINDOW_WAIT;
    let mut raised = false;
    loop {
        let there = look_at(root_at(x, y));
        if there.as_ref() == Some(wanted) {
            return Ok(Some((0, 0)));
        }
        let found = find_again(wanted);
        if let Some((hwnd, now)) = &found {
            let (right, down) = (now.left - wanted.left, now.top - wanted.top);
            let hit = root_at(x + right, y + down);
            // Its own menus and lists may lie over it.
            if hit == *hwnd || look_at(hit).is_some_and(|it| it.app == now.app) {
                return Ok(Some((right, down)));
            }
            if !raised {
                raised = true;
                unsafe {
                    ui::SetForegroundWindow(*hwnd);
                }
            }
        }
        if Instant::now() >= give_up {
            let app = &wanted.app;
            return Err(match found {
                Some(_) => format!("Stopped: another window covers {app}, or it is smaller now."),
                None => format!("Stopped: the window of {app} is not open."),
            });
        }
        if !wait_until(Instant::now() + LOOK_EVERY, stop) {
            return Ok(None);
        }
    }
}

/// Must return fast: the whole system's input waits for it.
fn heard(step: Step) {
    LISTENER.with_borrow_mut(|listener| {
        let Some(listener) = listener else { return };
        let at = listener
            .began
            .elapsed()
            .as_millis()
            .min(u128::from(u32::MAX)) as u32;
        if matches!(step, Step::Move { .. }) {
            if at - listener.last_move < MOVE_EVERY_MS {
                listener.skipped = Some(Event { at, step, on: None });
                return;
            }
            listener.last_move = at;
        }
        if let Some(rested) = listener.skipped.take() {
            if at - rested.at >= MOVE_EVERY_MS {
                let _ = listener.tell.send(rested);
            }
        }
        // What is done to this program's own windows, such as the Stop button.
        let own = match (step, step.place()) {
            (Step::Move { .. }, _) => false,
            (_, Some((x, y))) => is_own(unsafe { ui::WindowFromPoint(POINT { x, y }) }),
            (_, None) => is_own(unsafe { ui::GetForegroundWindow() }),
        };
        if !own {
            let click = matches!(step, Step::Button { down: true, .. });
            let on = step
                .place()
                .filter(|_| click || matches!(step, Step::Wheel { .. }))
                .and_then(|(x, y)| look_at(root_at(x, y)));
            let _ = listener.tell.send(Event { at, step, on });
            if click {
                listener.clicks.fetch_add(1, Ordering::Relaxed);
            }
        }
    });
}

unsafe extern "system" fn mouse_hook(code: i32, message: usize, data: isize) -> isize {
    if code == ui::HC_ACTION as i32 {
        let mouse = &*(data as *const ui::MSLLHOOKSTRUCT);
        let (x, y) = (mouse.pt.x, mouse.pt.y);
        let high = (mouse.mouseData >> 16) as u16;
        let button = |button, down| Step::Button { button, down, x, y };
        let side = if high == ui::XBUTTON1 {
            Button::Back
        } else {
            Button::Forward
        };
        let wheel = |sideways| Step::Wheel {
            amount: i32::from(high as i16),
            sideways,
            x,
            y,
        };
        let step = match message as u32 {
            ui::WM_MOUSEMOVE => Some(Step::Move { x, y }),
            ui::WM_LBUTTONDOWN => Some(button(Button::Left, true)),
            ui::WM_LBUTTONUP => Some(button(Button::Left, false)),
            ui::WM_RBUTTONDOWN => Some(button(Button::Right, true)),
            ui::WM_RBUTTONUP => Some(button(Button::Right, false)),
            ui::WM_MBUTTONDOWN => Some(button(Button::Middle, true)),
            ui::WM_MBUTTONUP => Some(button(Button::Middle, false)),
            ui::WM_XBUTTONDOWN => Some(button(side, true)),
            ui::WM_XBUTTONUP => Some(button(side, false)),
            ui::WM_MOUSEWHEEL => Some(wheel(false)),
            ui::WM_MOUSEHWHEEL => Some(wheel(true)),
            _ => None,
        };
        if let Some(step) = step {
            heard(step);
        }
    }
    ui::CallNextHookEx(null_mut(), code, message, data)
}

unsafe extern "system" fn keyboard_hook(code: i32, message: usize, data: isize) -> isize {
    if code == ui::HC_ACTION as i32 {
        let key = &*(data as *const ui::KBDLLHOOKSTRUCT);
        heard(Step::Key {
            vk: key.vkCode as u16,
            scan: key.scanCode as u16,
            extended: key.flags & ui::LLKHF_EXTENDED != 0,
            down: key.flags & ui::LLKHF_UP == 0,
        });
    }
    ui::CallNextHookEx(null_mut(), code, message, data)
}

/// Esc from anyone but this program stops a playing macro.
unsafe extern "system" fn escape_hook(code: i32, message: usize, data: isize) -> isize {
    if code == ui::HC_ACTION as i32 {
        let key = &*(data as *const ui::KBDLLHOOKSTRUCT);
        let down = key.flags & ui::LLKHF_UP == 0;
        if down && key.vkCode as u16 == keys::VK_ESCAPE && key.dwExtraInfo != OURS {
            ESCAPE.with_borrow(|stop| {
                if let Some(stop) = stop {
                    stop.store(true, Ordering::Relaxed);
                }
            });
        }
    }
    ui::CallNextHookEx(null_mut(), code, message, data)
}

// Recording

pub fn record(tell: impl FnOnce(News) + Send + 'static) -> Job {
    let job = Job::new();
    let (stop, clicks, began) = (job.stop.clone(), job.count.clone(), job.began);
    thread::spawn(move || {
        let recording = record_until(&stop, clicks, began).unwrap_or_else(|error| Recording {
            trouble: Some(error),
            ..Default::default()
        });
        tell(News::Recorded(recording));
    });
    job
}

fn record_until(
    stop: &AtomicBool,
    clicks: Arc<AtomicU32>,
    began: Instant,
) -> Result<Recording, String> {
    let mut guard = Guard::default();
    if let Some(reason) = guard.front() {
        return Err(format!("Not recorded: {reason}."));
    }
    let look = Look::new()?;
    let (tell, raw) = channel();
    let listener = Listener {
        began,
        tell,
        last_move: 0,
        skipped: None,
        clicks,
    };
    let hooks: &'static [(i32, ui::HOOKPROC)] = &[
        (ui::WH_MOUSE_LL, Some(mouse_hook)),
        (ui::WH_KEYBOARD_LL, Some(keyboard_hook)),
    ];
    let hooks = Hooks::start(hooks, move || LISTENER.set(Some(listener)))?;

    let mut recording = Recording::default();
    let mut gate = KeyGate::default();
    let now = || began.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
    let mut check = |recording: &mut Recording| {
        let start = now();
        let safe = look.safe();
        let end = now();
        sort_out(&raw, &mut gate, recording);
        recording.events.extend(gate.looked(start, end, safe));
        recording.dropped = gate.dropped;
    };
    while !stop.load(Ordering::Relaxed) {
        check(&mut recording);
        if let Some(reason) = guard.front() {
            recording.trouble = Some(format!("Recording stopped: {reason}."));
            break;
        }
        if recording.events.len() >= MAX_EVENTS || now() >= MAX_LENGTH_MS {
            recording.trouble = Some("Recording stopped: a macro can be 30 minutes long.".into());
            break;
        }
        thread::sleep(LOOK_EVERY);
    }
    drop(hooks);
    // One more look clears the last keys.
    check(&mut recording);
    check(&mut recording);
    recording.events.sort_by_key(|event| event.at);
    recording.events.truncate(MAX_EVENTS);
    recording.events.retain(|event| event.at <= MAX_LENGTH_MS);
    Ok(recording)
}

fn sort_out(raw: &Receiver<Event>, gate: &mut KeyGate, recording: &mut Recording) {
    for event in raw.try_iter() {
        match event.step {
            Step::Key { .. } => gate.key(event),
            _ => recording.events.push(event),
        }
    }
}

// Playing

pub fn play(what: Macro, tell: impl FnOnce(News) + Send + 'static) -> Job {
    let job = Job::new();
    let (stop, round) = (job.stop.clone(), job.count.clone());
    thread::spawn(move || {
        let mut holding = Holding::default();
        let played = play_until(&what, &stop, &round, &mut holding);
        for step in holding.release() {
            send(step, what.screen);
        }
        tell(News::Played(played));
    });
    job
}

fn play_until(
    what: &Macro,
    stop: &Arc<AtomicBool>,
    round: &AtomicU32,
    holding: &mut Holding,
) -> Result<bool, String> {
    let escape = stop.clone();
    let hook: &'static [(i32, ui::HOOKPROC)] = &[(ui::WH_KEYBOARD_LL, Some(escape_hook))];
    // Without a way to stop it, nothing plays.
    let _hook = Hooks::start(hook, move || ESCAPE.set(Some(escape)))?;
    let mut guard = Guard::default();
    if !wait_until(Instant::now() + SETTLE, stop) || !hotkeys_released(stop) {
        return Ok(false);
    }
    let schedule = what.schedule();
    for number in 1..=what.repeat {
        round.store(number, Ordering::Relaxed);
        let mut start = Instant::now();
        // How far the clicked window has moved. A drag stays with its window.
        let mut moved = (0, 0);
        for (event, due) in what.events.iter().zip(&schedule) {
            if !wait_until(start + Duration::from_millis(*due), stop) {
                return Ok(false);
            }
            if let (Some(window), Some(place)) = (&event.on, event.step.place()) {
                let looking = Instant::now();
                match aim(window, place, stop)? {
                    Some(now) => moved = now,
                    None => return Ok(false),
                }
                start += looking.elapsed();
            }
            let step = event.step.moved(moved);
            let under = step.place().filter(|_| !matches!(step, Step::Move { .. }));
            let under = under.map(|(x, y)| unsafe { ui::WindowFromPoint(POINT { x, y }) });
            let blocked = guard
                .front()
                .or_else(|| under.and_then(|hwnd| guard.window(hwnd)));
            if let Some(reason) = blocked {
                return Err(format!("Stopped: {reason}."));
            }
            if !send(step, what.screen) {
                return Err("Stopped: Windows did not accept the mouse or keyboard.".into());
            }
            holding.sent(step);
        }
        if number < what.repeat && !wait_until(Instant::now() + BETWEEN_ROUNDS, stop) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `false` as soon as it has to stop.
fn wait_until(when: Instant, stop: &AtomicBool) -> bool {
    loop {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let left = when.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        thread::sleep(left.min(SLICE));
    }
}

/// The hotkey's own Ctrl and Alt would change what the macro types.
fn hotkeys_released(stop: &AtomicBool) -> bool {
    let held = || {
        [
            keys::VK_CONTROL,
            keys::VK_MENU,
            keys::VK_SHIFT,
            keys::VK_LWIN,
            keys::VK_RWIN,
        ]
        .iter()
        .any(|key| unsafe { keys::GetAsyncKeyState(i32::from(*key)) } < 0)
    };
    while held() {
        if !wait_until(Instant::now() + SLICE, stop) {
            return false;
        }
    }
    true
}

fn send(step: Step, screen: Screen) -> bool {
    let mouse = |x, y, flags, data: i32| keys::INPUT {
        r#type: keys::INPUT_MOUSE,
        Anonymous: keys::INPUT_0 {
            mi: keys::MOUSEINPUT {
                dx: absolute(x, screen.left, screen.width),
                dy: absolute(y, screen.top, screen.height),
                mouseData: data as u32,
                dwFlags: flags
                    | keys::MOUSEEVENTF_MOVE
                    | keys::MOUSEEVENTF_ABSOLUTE
                    | keys::MOUSEEVENTF_VIRTUALDESK,
                time: 0,
                dwExtraInfo: OURS,
            },
        },
    };
    let input = match step {
        Step::Move { x, y } => mouse(x, y, 0, 0),
        Step::Button { button, down, x, y } => {
            let (press, let_go, data) = match button {
                Button::Left => (keys::MOUSEEVENTF_LEFTDOWN, keys::MOUSEEVENTF_LEFTUP, 0),
                Button::Right => (keys::MOUSEEVENTF_RIGHTDOWN, keys::MOUSEEVENTF_RIGHTUP, 0),
                Button::Middle => (keys::MOUSEEVENTF_MIDDLEDOWN, keys::MOUSEEVENTF_MIDDLEUP, 0),
                Button::Back => (keys::MOUSEEVENTF_XDOWN, keys::MOUSEEVENTF_XUP, ui::XBUTTON1),
                Button::Forward => (keys::MOUSEEVENTF_XDOWN, keys::MOUSEEVENTF_XUP, ui::XBUTTON2),
            };
            mouse(x, y, if down { press } else { let_go }, i32::from(data))
        }
        Step::Wheel {
            amount,
            sideways,
            x,
            y,
        } => {
            let flag = if sideways {
                keys::MOUSEEVENTF_HWHEEL
            } else {
                keys::MOUSEEVENTF_WHEEL
            };
            mouse(x, y, flag, amount)
        }
        Step::Key {
            vk,
            scan,
            extended,
            down,
        } => {
            let mut flags = if down { 0 } else { keys::KEYEVENTF_KEYUP };
            if extended {
                flags |= keys::KEYEVENTF_EXTENDEDKEY;
            }
            let character = vk == VK_PACKET;
            if character {
                flags |= keys::KEYEVENTF_UNICODE;
            }
            keys::INPUT {
                r#type: keys::INPUT_KEYBOARD,
                Anonymous: keys::INPUT_0 {
                    ki: keys::KEYBDINPUT {
                        wVk: if character { 0 } else { vk },
                        wScan: scan,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: OURS,
                    },
                },
            }
        }
    };
    unsafe { keys::SendInput(1, &input, size_of::<keys::INPUT>() as i32) == 1 }
}
