#![allow(unsafe_code)]

mod windows_key;

use design_tokens::ui::win32::{self, AppClass, IconKind};
use helper_core::{drops_down, find_terminal, set_record_clipboard, Action, Preferences};
use hotkeys::Saved;
use session_core::{find_app, gaming, Event};
use settings::PerUserConfigBackend;
use std::mem::{size_of, zeroed};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP,
    NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICONDATAW, NOTIFYICON_VERSION_4, QUNS_BUSY, QUNS_PRESENTATION_MODE,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;
use workspaces_core::{setup_hotkeys, Hotkey};

const CLASS: &str = "LyfeOS.Helper.Window";
const WM_TRAY: u32 = ui::WM_APP + 1;
const WM_SHOW_MENU: u32 = ui::WM_APP + 2;
/// `NIN_SELECT` with the keyboard.
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;
const RECORDER_TIMER: usize = 1;
const SETTINGS_TIMER: usize = 2;
/// Windows needs a moment to let go of a key such as Print Screen, and a
/// change often comes as several messages.
const SETTINGS_WAIT_MS: u32 = 1000;
const ID_RECORD: usize = 100;
const ID_PAUSE: usize = 101;
const ID_EXIT: usize = 102;
/// The setups of Workspaces, in the menu and as hotkeys.
const ID_SETUP: usize = 1000;
const MOST_SETUPS: usize = 100;
/// What the Windows key alone does, once `windows_key` heard it.
const ID_WINDOWS_KEY: usize = 50;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// `clipboard capture --background` on an encrypted history.
const NEEDS_PASSPHRASE: i32 = 3;

struct State {
    hwnd: HWND,
    icon: ui::HICON,
    taskbar_created: u32,
    settings_file: PathBuf,
    install_root: PathBuf,
    own_folder: PathBuf,
    local_app_data: PathBuf,
    setups_folder: PathBuf,
    /// Workspaces saved a setup.
    reload_news: u32,
    /// Setups with a hotkey, that hotkey, and whether Windows gave it to us.
    setups: Vec<(String, String, bool)>,
    preferences: Preferences,
    /// Whether Windows gave us each action's hotkey.
    registered: [bool; Action::ALL.len()],
    /// Listens to the Windows key while this is here.
    windows_key: Option<windows_key::Hook>,
    paused: bool,
    listening: bool,
    recorder: Option<Child>,
    /// Something was copied while the previous item was being saved.
    copied_again: bool,
    /// Opened windows, so a second press does not open a second one.
    open: Vec<(Action, Child)>,
}

pub fn run() -> Result<(), String> {
    let class_name = win32::wide(CLASS);
    let existing = unsafe { ui::FindWindowW(class_name.as_ptr(), null()) };
    if !existing.is_null() {
        unsafe {
            ui::AllowSetForegroundWindow(ui::ASFW_ANY);
            ui::PostMessageW(existing, WM_SHOW_MENU, 0, 0);
        }
        return Ok(());
    }
    let folder = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .ok_or_else(|| format!("{name} is not set"))
    };
    let own_folder = std::env::current_exe()
        .map_err(|error| error.to_string())?
        .parent()
        .ok_or("no program folder")?
        .to_path_buf();
    let settings_file = PerUserConfigBackend::default_path().map_err(|error| error.to_string())?;
    let local_app_data = folder("LOCALAPPDATA")?;
    let install_root = local_app_data.join("Programs\\LyfeOS");

    let _class = AppClass::register(CLASS, IconKind::Helper, Some(window_proc))?;
    // Hidden, but a real top-level window: only those hear that Explorer
    // restarted and lost the tray icons.
    let hwnd = unsafe {
        ui::CreateWindowExW(
            ui::WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            win32::wide("Helper").as_ptr(),
            ui::WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        )
    };
    if hwnd.is_null() {
        return Err("could not create the helper window".into());
    }
    let mut state = Box::new(State {
        hwnd,
        icon: unsafe { ui::GetClassLongPtrW(hwnd, ui::GCLP_HICONSM) } as ui::HICON,
        taskbar_created: unsafe {
            ui::RegisterWindowMessageW(win32::wide("TaskbarCreated").as_ptr())
        },
        preferences: Preferences::load(&settings_file, &Saved::load()),
        settings_file,
        install_root,
        own_folder,
        local_app_data,
        setups_folder: workspaces_core::default_folder()?,
        reload_news: unsafe {
            ui::RegisterWindowMessageW(win32::wide("LyfeOS.Helper.Reload").as_ptr())
        },
        setups: Vec::new(),
        registered: [false; Action::ALL.len()],
        windows_key: None,
        paused: false,
        listening: false,
        recorder: None,
        copied_again: false,
        open: Vec::new(),
    });
    state.reload();
    state.add_icon();
    unsafe {
        ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, &mut *state as *mut State as isize);
    }
    // A changed hotkey works at once, and Helper comes back after a crash.
    let (window, reload) = (hwnd as isize, state.reload_news);
    session_core::join("helper", move |event| {
        let news = matches!(
            event,
            Event::Joined | Event::Left | Event::SettingsChanged { .. } | Event::Gaming { .. }
        );
        if news {
            unsafe { ui::PostMessageW(window as HWND, reload, 0, 0) };
        }
    });
    let result = win32::message_loop();
    state.windows_key = None;
    state.release_hotkeys();
    state.listen(false);
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &state.icon_data());
        ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, 0);
    }
    result
}

impl State {
    /// Read the settings again and take the hotkeys and listener to match.
    fn reload(&mut self) {
        self.release_hotkeys();
        self.preferences = Preferences::load(&self.settings_file, &Saved::load());
        if !self.paused {
            for (index, action) in Action::ALL.into_iter().enumerate() {
                if self.find(action).is_none() {
                    continue;
                }
                // Fails when another app owns it. The menu says so.
                let took = hotkeys::windows::take(self.hwnd, index as i32, action.shortcut());
                self.registered[index] = took.is_ok();
            }
        }
        self.take_windows_key();
        self.take_setup_hotkeys();
        self.listen(self.preferences.record_clipboard && !self.paused);
        self.update_tip();
    }

    /// Not while a game runs: an anti-cheat need not see it listen.
    fn take_windows_key(&mut self) {
        let wanted = self.preferences.windows_key;
        let opens = wanted.is_some_and(|action| self.find(action).is_some());
        if !opens || self.paused || gaming() == Some(true) {
            self.windows_key = None;
        } else if self.windows_key.is_none() {
            self.windows_key = windows_key::Hook::start(self.hwnd, ID_WINDOWS_KEY as i32);
        }
    }

    fn take_setup_hotkeys(&mut self) {
        if self.find(Action::Parked).is_none() {
            return;
        }
        let setups = setup_hotkeys(&self.setups_folder).into_iter();
        for (index, (name, hotkey)) in setups.take(MOST_SETUPS).enumerate() {
            let ours = !self.paused
                && Hotkey::parse(&hotkey).is_ok_and(|key| unsafe {
                    RegisterHotKey(self.hwnd, (ID_SETUP + index) as i32, key.modifiers, key.vk) != 0
                });
            self.setups.push((name, hotkey, ours));
        }
    }

    fn release_hotkeys(&mut self) {
        for (index, (_, _, ours)) in self.setups.drain(..).enumerate() {
            if ours {
                unsafe { UnregisterHotKey(self.hwnd, (ID_SETUP + index) as i32) };
            }
        }
        for (index, registered) in self.registered.iter_mut().enumerate() {
            if std::mem::take(registered) {
                hotkeys::windows::let_go(self.hwnd, index as i32);
            }
        }
    }

    fn listen(&mut self, on: bool) {
        if on == self.listening {
            return;
        }
        self.listening = unsafe {
            if on {
                AddClipboardFormatListener(self.hwnd) != 0
            } else {
                RemoveClipboardFormatListener(self.hwnd);
                false
            }
        };
    }

    fn find(&self, action: Action) -> Option<PathBuf> {
        if action == Action::Terminal {
            return find_terminal(&self.local_app_data);
        }
        find_app(&self.install_root, &self.own_folder, action.app())
    }

    fn open_setup(&mut self, index: usize) {
        let setup = self.setups.get(index);
        if let Some(name) = setup.map(|(name, ..)| name.clone()) {
            self.start(Action::Parked, &["--open", &name]);
        }
    }

    fn open(&mut self, action: Action) {
        self.open
            .retain_mut(|(_, child)| matches!(child.try_wait(), Ok(None)));
        // These show their own window again; the others are already open.
        let again = matches!(
            action,
            Action::Launcher | Action::Search | Action::Park | Action::Parked | Action::Terminal
        );
        if !again && self.open.iter().any(|(open, _)| *open == action) {
            return;
        }
        if action == Action::Terminal && (put_terminal_away() || screen_is_taken()) {
            return;
        }
        self.start(action, action.arguments());
    }

    fn start(&mut self, action: Action, arguments: &[&str]) {
        let Some(exe) = self.find(action) else {
            self.balloon(&format!("{} is not installed.", action.label()));
            return;
        };
        unsafe {
            // The hotkey gives us the right to come to the front; pass it on.
            ui::AllowSetForegroundWindow(ui::ASFW_ANY);
        }
        match Command::new(exe)
            .args(arguments)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        {
            Ok(child) => self.open.push((action, child)),
            Err(error) => {
                self.balloon(&format!("{} could not start: {error}", action.label()));
            }
        }
    }

    /// Save the copied item. Clipboard itself applies its password-manager,
    /// secret and size rules, so nothing here looks at the content.
    fn record(&mut self) {
        if self.recorder.is_some() {
            self.copied_again = true;
            return;
        }
        // Read every time, so turning it off in Settings works at once.
        if !Preferences::load(&self.settings_file, &Saved::load()).record_clipboard {
            self.reload();
            return;
        }
        let Some(exe) = self.find(Action::Clipboard) else {
            return;
        };
        if let Ok(child) = Command::new(exe)
            .args(["capture", "--background"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        {
            self.recorder = Some(child);
            unsafe {
                ui::SetTimer(self.hwnd, RECORDER_TIMER, 100, None);
            }
        }
    }

    fn check_recorder(&mut self) {
        let Some(child) = self.recorder.as_mut() else {
            return;
        };
        let status = match child.try_wait() {
            Ok(None) => return,
            Ok(Some(status)) => status.code(),
            Err(_) => None,
        };
        self.recorder = None;
        unsafe {
            ui::KillTimer(self.hwnd, RECORDER_TIMER);
        }
        if status == Some(NEEDS_PASSPHRASE) {
            self.set_recording(false);
            self.balloon("Recording is off: your clipboard history is encrypted and needs its passphrase each time.");
        } else if std::mem::take(&mut self.copied_again) && self.listening {
            self.record();
        }
    }

    fn set_recording(&mut self, on: bool) {
        if let Err(error) = set_record_clipboard(&self.settings_file, on) {
            win32::show_error(
                self.hwnd,
                &format!("The setting could not be saved.\n\n{error}"),
            );
        }
        self.reload();
    }

    fn ask_to_record(&mut self) {
        let text = win32::wide(
            "Save everything you copy to Clipboard history?\n\n\
             It stays on this PC. Password managers, private copies and text that looks like a \
             password or key are skipped, but a password from another app may still be saved. \
             The newest 100 items are kept for up to 30 days.\n\n\
             You can turn this off here at any time.",
        );
        let title = win32::wide("Helper");
        let answer = unsafe {
            ui::MessageBoxW(
                self.hwnd,
                text.as_ptr(),
                title.as_ptr(),
                ui::MB_YESNO | ui::MB_ICONQUESTION | ui::MB_DEFBUTTON2 | ui::MB_SETFOREGROUND,
            )
        };
        if answer == ui::IDYES {
            self.set_recording(true);
        }
    }

    fn show_menu(&mut self) {
        self.reload();
        let chosen = unsafe {
            let menu = ui::CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let add = |id: usize, flags: u32, text: &str| {
                ui::AppendMenuW(menu, ui::MF_STRING | flags, id, win32::wide(text).as_ptr());
            };
            let line = || ui::AppendMenuW(menu, ui::MF_SEPARATOR, 0, null());
            for (index, action) in Action::ALL.into_iter().enumerate() {
                let (flags, note) = if self.find(action).is_none() {
                    (ui::MF_GRAYED, "not installed".to_owned())
                } else if action == Action::Park {
                    // From this menu no other window is in front, so only its key works.
                    (ui::MF_GRAYED, self.preferences.hotkey(action).to_string())
                } else if self.paused {
                    (0, String::new())
                } else if self.registered[index] {
                    (0, self.preferences.hotkey(action).to_string())
                } else {
                    let hotkey = self.preferences.hotkey(action);
                    (0, format!("{hotkey} is used by another app"))
                };
                add(index + 1, flags, &format!("{}\t{note}", action.label()));
            }
            if !self.setups.is_empty() {
                line();
            }
            for (index, (name, hotkey, ours)) in self.setups.iter().enumerate() {
                let note = if *ours || self.paused {
                    hotkey.clone()
                } else {
                    format!("{hotkey} is used by another app")
                };
                let name = name.replace('&', "&&");
                add(ID_SETUP + index, 0, &format!("Open {name}\t{note}"));
            }
            line();
            let checked = |on| if on { ui::MF_CHECKED } else { 0 };
            let can_record = if self.find(Action::Clipboard).is_some() {
                0
            } else {
                ui::MF_GRAYED
            };
            add(
                ID_RECORD,
                checked(self.preferences.record_clipboard) | can_record,
                "Save everything I copy",
            );
            add(
                ID_PAUSE,
                checked(self.paused),
                "Pause hotkeys and recording",
            );
            line();
            add(ID_EXIT, 0, "Exit Helper");

            let mut cursor: POINT = zeroed();
            ui::GetCursorPos(&mut cursor);
            ui::SetForegroundWindow(self.hwnd);
            let chosen = ui::TrackPopupMenu(
                menu,
                ui::TPM_RETURNCMD | ui::TPM_NONOTIFY | ui::TPM_RIGHTBUTTON,
                cursor.x,
                cursor.y,
                0,
                self.hwnd,
                null(),
            );
            // Without this the menu can stay open after clicking elsewhere.
            ui::PostMessageW(self.hwnd, ui::WM_NULL, 0, 0);
            ui::DestroyMenu(menu);
            chosen as usize
        };
        match chosen {
            ID_RECORD if self.preferences.record_clipboard => self.set_recording(false),
            ID_RECORD => self.ask_to_record(),
            ID_PAUSE => {
                self.paused = !self.paused;
                self.reload();
            }
            ID_EXIT => unsafe {
                ui::DestroyWindow(self.hwnd);
            },
            index if (1..=Action::ALL.len()).contains(&index) => self.open(Action::ALL[index - 1]),
            index if index >= ID_SETUP => self.open_setup(index - ID_SETUP),
            _ => {}
        }
    }

    fn icon_data(&self) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.hwnd;
        data.uID = 1;
        data
    }

    fn add_icon(&self) {
        let mut data = self.icon_data();
        data.uFlags = NIF_ICON | NIF_MESSAGE;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = self.icon;
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &data);
            Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
        self.update_tip();
    }

    fn update_tip(&self) {
        let mut data = self.icon_data();
        data.uFlags = NIF_TIP | NIF_SHOWTIP;
        let tip = if self.paused {
            "Helper: paused"
        } else if self.listening {
            "Helper: saving everything you copy"
        } else {
            "Helper"
        };
        copy_text(&mut data.szTip, tip);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    fn balloon(&self, text: &str) {
        let mut data = self.icon_data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        copy_text(&mut data.szInfoTitle, "Helper");
        copy_text(&mut data.szInfo, text);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }
}

/// Hides the drop-down terminal when it is in front. Whether it was.
fn put_terminal_away() -> bool {
    unsafe {
        let front = ui::GetForegroundWindow();
        let mut class = [0_u16; 64];
        let length = ui::GetClassNameW(front, class.as_mut_ptr(), 64).max(0) as usize;
        if String::from_utf16_lossy(&class[..length]) != "CASCADIA_HOSTING_WINDOW_CLASS" {
            return false;
        }
        let mut at = RECT::default();
        let mut screen = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..zeroed()
        };
        ui::GetWindowRect(front, &mut at);
        GetMonitorInfoW(
            MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST),
            &mut screen,
        );
        let sides = |rect: RECT| [rect.left, rect.top, rect.right, rect.bottom];
        let ours = drops_down(sides(at), sides(screen.rcWork), 24);
        // Windows Terminal hides this one, instead of leaving it on the taskbar.
        ours && ui::ShowWindowAsync(front, ui::SW_MINIMIZE) != 0
    }
}

/// Whether something fills the screen now, such as a game, a video or slides.
pub(crate) fn screen_is_taken() -> bool {
    let mut state = 0;
    let known = unsafe { SHQueryUserNotificationState(&mut state) } >= 0;
    known
        && [
            QUNS_BUSY,
            QUNS_RUNNING_D3D_FULL_SCREEN,
            QUNS_PRESENTATION_MODE,
        ]
        .contains(&state)
}

/// Copy into a fixed field, cut to fit, always ending in a zero.
fn copy_text(field: &mut [u16], text: &str) {
    let room = field.len() - 1;
    for (slot, unit) in field[..room].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let Some(state) = (ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA) as *mut State).as_mut()
    else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_HOTKEY => {
            if wparam == ID_WINDOWS_KEY {
                if let Some(action) = state.preferences.windows_key {
                    state.open(action);
                }
            } else if let Some(action) = Action::ALL.get(wparam) {
                state.open(*action);
            } else if wparam >= ID_SETUP {
                state.open_setup(wparam - ID_SETUP);
            }
            0
        }
        ui::WM_CLIPBOARDUPDATE => {
            state.record();
            0
        }
        ui::WM_TIMER if wparam == SETTINGS_TIMER => {
            ui::KillTimer(hwnd, SETTINGS_TIMER);
            state.reload();
            0
        }
        ui::WM_TIMER => {
            state.check_recorder();
            0
        }
        // Print Screen stays dead after "Print Screen opens the Snipping Tool"
        // is turned off, until its hotkey is taken again. Where that switch was
        // turned on by hand, Explorer keeps the key until the next sign-in.
        ui::WM_SETTINGCHANGE => {
            ui::SetTimer(hwnd, SETTINGS_TIMER, SETTINGS_WAIT_MS, None);
            0
        }
        WM_TRAY => {
            match (lparam & 0xFFFF) as u32 {
                ui::WM_CONTEXTMENU => state.show_menu(),
                NIN_SELECT | NIN_KEYSELECT if state.find(Action::ControlCentre).is_some() => {
                    state.open(Action::ControlCentre);
                }
                NIN_SELECT | NIN_KEYSELECT => state.show_menu(),
                _ => {}
            }
            0
        }
        WM_SHOW_MENU => {
            state.show_menu();
            0
        }
        ui::WM_CLOSE => {
            ui::DestroyWindow(hwnd);
            0
        }
        ui::WM_DESTROY => {
            ui::PostQuitMessage(0);
            0
        }
        message if message == state.taskbar_created => {
            state.add_icon();
            0
        }
        message if message == state.reload_news || message == hotkeys::windows::changed() => {
            state.reload();
            0
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
