#![allow(unsafe_code)]

use crate::backdrop::Backdrop;
use crate::desktop_win32::WindowsDesktop;
use crate::look::{self, Fonts, Icons, Places, View};
use crate::system::SystemActions;
use crate::{Activation, Config, Item, ItemKind, Launcher, RecentStore, SearchServiceAdapter};
use design_tokens::ui::win32::canvas::Canvas;
use design_tokens::ui::win32::{draw_art, window_icons, ArtPlayer, Brushes};
use design_tokens::ui::{art, colorref, IconKind, Metrics, Rect};
use hotkeys::Shortcut;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::LibraryLoader as loader;
use windows_sys::Win32::System::SystemInformation as system;
use windows_sys::Win32::System::Threading as threading;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::Shell as shell;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const HOTKEY_ID: i32 = 1;
const WM_SHOW: u32 = ui::WM_APP + 1;
const WM_ICON: u32 = ui::WM_APP + 2;
const FILES_TIMER: usize = 0x46;
/// The pause in typing after which files are searched.
const FILES_DELAY_MS: u32 = 120;
const CLASS_NAME: &str = "LyfeOS.Launcher.Window";
const CUE: &str = "What do you need?";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

#[derive(Default)]
struct Options {
    config: Option<PathBuf>,
    show: bool,
    /// The keys were pressed: close it if it is open.
    toggle: bool,
    clear_recents: bool,
    help: bool,
}

impl Options {
    fn parse(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args;
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--config" => {
                    options.config = Some(PathBuf::from(
                        args.next()
                            .ok_or_else(|| "--config requires a path".to_string())?,
                    ));
                }
                "--show" => options.show = true,
                "--toggle" => (options.show, options.toggle) = (true, true),
                "--clear-recents" => options.clear_recents = true,
                "--help" | "-h" => options.help = true,
                _ => return Err(format!("unknown argument: {arg}")),
            }
        }
        Ok(options)
    }
}

struct Mutex(foundation::HANDLE);

impl Drop for Mutex {
    fn drop(&mut self) {
        unsafe {
            foundation::CloseHandle(self.0);
        }
    }
}

pub fn run(args: impl Iterator<Item = String>) -> std::process::ExitCode {
    match run_inner(args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("launcher: {error}");
            unsafe {
                let message = wide(&format!("launcher: {error}"));
                let title = wide("Launcher");
                ui::MessageBoxW(
                    null_mut(),
                    message.as_ptr(),
                    title.as_ptr(),
                    ui::MB_OK | ui::MB_ICONERROR,
                );
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn run_inner(args: impl Iterator<Item = String>) -> Result<std::process::ExitCode, String> {
    let options = Options::parse(args)?;
    if options.help {
        let help = "Launcher\n\nUsage: launcher.exe [--config PATH] [--show | --toggle] [--clear-recents]\n\nStarts hidden and registers the configured hotkey. --show opens the window once.\n--toggle does too, or closes it when it is open.\n--clear-recents clears local recent items and exits. Ctrl+Q or Alt+F4 exits.";
        println!("{help}");
        unsafe {
            let message = wide(help);
            let title = wide("Launcher");
            ui::MessageBoxW(null_mut(), message.as_ptr(), title.as_ptr(), ui::MB_OK);
        }
        return Ok(std::process::ExitCode::SUCCESS);
    }
    let config_path = options
        .config
        .or_else(crate::config::default_config_path)
        .ok_or_else(|| "APPDATA is not available".to_string())?;
    let config = Config::load(&config_path)?;
    let recents_path = crate::config::default_recents_path()
        .ok_or_else(|| "APPDATA is not available".to_string())?;
    let install_root = crate::catalog::default_install_root()
        .ok_or_else(|| "LOCALAPPDATA is not available".to_string())?;
    let recents = RecentStore::load(recents_path, config.recent_limit);
    let search = SearchServiceAdapter::new(&config);
    let actions = SystemActions::new(config.clone());
    let mut launcher = Launcher::new(search, install_root.clone(), recents, config)
        .with_actions(Box::new(actions))
        .with_desktop(Box::new(WindowsDesktop::default()));
    #[cfg(feature = "daily-adapter")]
    {
        launcher = launcher.with_today_provider(
            crate::daily::DailyTodayProvider::from_install_root(&install_root),
        );
    }
    if options.clear_recents {
        launcher
            .clear_recents()
            .map_err(|error| format!("could not clear recents: {error}"))?;
        return Ok(std::process::ExitCode::SUCCESS);
    }

    unsafe {
        let mutex_name = wide("Local\\LyfeOS.Launcher");
        let mutex = threading::CreateMutexW(null(), 0, mutex_name.as_ptr());
        if mutex.is_null() {
            return Err(format!(
                "could not create the single-instance mutex: {}",
                std::io::Error::last_os_error()
            ));
        }
        let _mutex = Mutex(mutex);
        if foundation::GetLastError() == foundation::ERROR_ALREADY_EXISTS {
            let class = wide(CLASS_NAME);
            let existing = ui::FindWindowW(class.as_ptr(), null());
            if !existing.is_null() {
                let message = if options.toggle {
                    ui::WM_HOTKEY
                } else {
                    WM_SHOW
                };
                ui::PostMessageW(existing, message, 0, 0);
            }
            return Ok(std::process::ExitCode::SUCCESS);
        }

        hidpi::SetProcessDpiAwarenessContext(hidpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let common = controls::INITCOMMONCONTROLSEX {
            dwSize: size_of::<controls::INITCOMMONCONTROLSEX>() as u32,
            dwICC: controls::ICC_LISTVIEW_CLASSES,
        };
        if controls::InitCommonControlsEx(&common) == 0 {
            return Err(format!(
                "could not initialize list-view controls: {}",
                std::io::Error::last_os_error()
            ));
        }
        let instance = loader::GetModuleHandleW(null());
        let class = wide(CLASS_NAME);
        let (icon, small_icon) = window_icons(IconKind::Launcher);
        let window_class = ui::WNDCLASSEXW {
            hIcon: icon,
            hIconSm: small_icon,
            cbSize: size_of::<ui::WNDCLASSEXW>() as u32,
            style: ui::CS_HREDRAW | ui::CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            hCursor: ui::LoadCursorW(null_mut(), ui::IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        if ui::RegisterClassExW(&window_class) == 0 {
            return Err(format!(
                "could not register the window class: {}",
                std::io::Error::last_os_error()
            ));
        }
        let title = wide("Launcher");
        // A window stays above its owner, so the shapes are always behind.
        let backdrop = Backdrop::new();
        let hwnd = ui::CreateWindowExW(
            ui::WS_EX_TOOLWINDOW | ui::WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            ui::WS_POPUP | ui::WS_CLIPCHILDREN,
            0,
            0,
            look::WIDTH,
            look::BAR,
            backdrop.hwnd,
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(format!(
                "could not create the launcher window: {}",
                std::io::Error::last_os_error()
            ));
        }

        let mut app = Box::new(App {
            hwnd,
            instance,
            launcher,
            edit: null_mut(),
            list: null_mut(),
            items: Vec::new(),
            view: View::Home,
            chosen: 0,
            next: None,
            mouse: foundation::POINT::default(),
            previous: null_mut(),
            visible: false,
            activating: false,
            hiding: false,
            suppress_change: false,
            files_wait: false,
            stale: false,
            hotkey_registered: false,
            backdrop,
            art: ArtPlayer::default(),
            brushes: Brushes::new(),
            fonts: Fonts::new(96),
            icons: Icons::new(hwnd, WM_ICON),
            dpi: 96,
        });
        ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, &mut *app as *mut App as isize);
        let result = (|| {
            app.initialize()?;
            // Session starts Launcher again after a crash. A new theme comes as WM_SETTINGCHANGE.
            session_core::join("launcher", |_| {});
            if options.show || !app.hotkey_registered {
                app.show();
            }
            let mut message: ui::MSG = zeroed();
            loop {
                let status = ui::GetMessageW(&mut message, null_mut(), 0, 0);
                if status == -1 {
                    return Err(format!(
                        "window message loop failed: {}",
                        std::io::Error::last_os_error()
                    ));
                }
                if status == 0 {
                    break;
                }
                if !pretranslate(&mut app, &message) {
                    ui::TranslateMessage(&message);
                    ui::DispatchMessageW(&message);
                }
            }
            Ok(std::process::ExitCode::SUCCESS)
        })();
        if !app.hwnd.is_null() {
            ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, 0);
        }
        drop(app);
        result
    }
}

struct App {
    hwnd: foundation::HWND,
    instance: foundation::HINSTANCE,
    launcher: Launcher<SearchServiceAdapter>,
    edit: foundation::HWND,
    list: foundation::HWND,
    items: Vec<Item>,
    view: View,
    /// The number of the chosen item.
    chosen: usize,
    /// The next event today, which sits in the search bar. It is the last item.
    next: Option<usize>,
    /// Where the mouse was. A window that opens under it chooses nothing.
    mouse: foundation::POINT,
    previous: foundation::HWND,
    visible: bool,
    activating: bool,
    hiding: bool,
    suppress_change: bool,
    /// The files are still to come.
    files_wait: bool,
    /// The items are those of an earlier query.
    stale: bool,
    hotkey_registered: bool,
    backdrop: Backdrop,
    art: ArtPlayer,
    brushes: Brushes,
    fonts: Fonts,
    icons: Icons,
    dpi: u32,
}

impl App {
    fn initialize(&mut self) -> Result<(), String> {
        unsafe {
            self.edit = self.create_child(
                "EDIT",
                "",
                ui::WS_CHILD
                    | ui::WS_VISIBLE
                    | ui::WS_TABSTOP
                    | ui::ES_AUTOHSCROLL as u32
                    | ui::ES_NOHIDESEL as u32,
                0,
            );
            if self.edit.is_null() {
                return Err(format!(
                    "could not create launcher controls: {}",
                    std::io::Error::last_os_error()
                ));
            }
            ui::SendMessageW(self.edit, ui::WM_SETFONT, self.fonts.search as usize, 1);
            shell::SetWindowSubclass(self.edit, Some(search_proc), 0, 0);
            self.create_list()?;
            self.update_colors();
            self.take_shortcut();
            Ok(())
        }
    }

    unsafe fn create_child(
        &self,
        class: &str,
        text: &str,
        style: u32,
        ex_style: u32,
    ) -> foundation::HWND {
        let class = wide(class);
        let text = wide(text);
        ui::CreateWindowExW(
            ex_style,
            class.as_ptr(),
            text.as_ptr(),
            style,
            0,
            0,
            1,
            1,
            self.hwnd,
            null_mut(),
            self.instance,
            null(),
        )
    }

    /// The list holds the items for the keyboard and for screen readers. What
    /// it looks like is drawn here, in `paint_list`.
    fn create_list(&mut self) -> Result<(), String> {
        unsafe {
            self.list = self.create_child(
                "SysListView32",
                "Results",
                ui::WS_CHILD
                    | ui::WS_TABSTOP
                    | controls::LVS_ICON
                    | controls::LVS_SINGLESEL
                    | controls::LVS_SHOWSELALWAYS
                    | controls::LVS_NOSCROLL,
                0,
            );
            if self.list.is_null() {
                return Err(format!(
                    "could not create the result list: {}",
                    std::io::Error::last_os_error()
                ));
            }
            shell::SetWindowSubclass(self.list, Some(list_proc), 0, 0);
            Ok(())
        }
    }

    /// Shows what is quick to find, and the files once the typing pauses.
    fn refresh_query(&mut self) {
        self.run_query(false);
    }

    fn add_files(&mut self) {
        if !self.files_wait {
            return;
        }
        let chosen = (self.chosen > 0)
            .then(|| self.items.get(self.chosen).map(|item| item.id.clone()))
            .flatten();
        self.run_query(true);
        let same = |id| self.items.iter().position(|item| item.id == id);
        if let Some(index) = chosen.and_then(same) {
            self.choose(index);
        }
    }

    fn wait_for_files(&mut self, wait: bool) {
        self.files_wait = wait;
        unsafe {
            if wait {
                ui::SetTimer(self.hwnd, FILES_TIMER, FILES_DELAY_MS, None);
            } else {
                ui::KillTimer(self.hwnd, FILES_TIMER);
            }
        }
    }

    fn run_query(&mut self, files: bool) {
        let query = unsafe { window_text(self.edit) };
        let mut items = self.launcher.query_with(&query, files);
        self.wait_for_files(!files && self.launcher.searches_files(&query));
        self.stale = self.files_wait && items.is_empty();
        if self.stale {
            // "Nothing found" would flash before the files are in.
            return;
        }
        self.next = None;
        let home = query.trim().is_empty();
        if home {
            let mut today;
            (today, items) = items.into_iter().partition(look::is_today);
            let now = unsafe {
                let mut now: foundation::SYSTEMTIME = zeroed();
                system::GetLocalTime(&mut now);
                format!("{:02}:{:02}", now.wHour, now.wMinute)
            };
            // An event without a time is on all day.
            today.retain(|item| look::time(item).is_none_or(|time| time >= now.as_str()));
            if let Some(next) = today.into_iter().min_by_key(|item| {
                let time = look::time(item).unwrap_or("99");
                time.to_string()
            }) {
                self.next = Some(items.len());
                items.push(next);
            }
        }
        let sum = |item: &Item| item.kind == ItemKind::Calculator && item.target.path().is_none();
        self.view = match items.as_slice() {
            _ if home => View::Home,
            [] => View::Empty,
            [item] if sum(item) => View::Answer,
            _ => View::Results,
        };
        self.set_items(items);
    }

    /// The items in the panel, which is all but the one in the search bar.
    fn panel_items(&self) -> &[Item] {
        &self.items[..self.next.unwrap_or(self.items.len())]
    }

    fn set_items(&mut self, items: Vec<Item>) {
        self.items = items;
        self.chosen = 0;
        if self.panel_items().is_empty() {
            self.view = View::Empty;
        }
        unsafe {
            ui::SendMessageW(self.list, controls::LVM_DELETEALLITEMS, 0, 0);
            for (index, item) in self.items.iter().enumerate() {
                let words = [item.title.as_str(), item.kind.label(), &item.subtitle];
                let title = wide(&words.join(", "));
                let mut entry = controls::LVITEMW {
                    mask: controls::LVIF_TEXT,
                    iItem: index as i32,
                    pszText: title.as_ptr() as *mut u16,
                    ..zeroed()
                };
                ui::SendMessageW(
                    self.list,
                    controls::LVM_INSERTITEMW,
                    0,
                    &mut entry as *mut _ as isize,
                );
            }
        }
        self.choose(0);
        self.fit();
        if self.view == View::Empty {
            self.art.play(self.hwnd);
        }
    }

    fn choose(&mut self, index: usize) {
        if index >= self.items.len() {
            return;
        }
        self.chosen = index;
        let both = controls::LVIS_SELECTED | controls::LVIS_FOCUSED;
        let mut state = controls::LVITEMW {
            state: both,
            stateMask: both,
            ..unsafe { zeroed() }
        };
        unsafe {
            ui::SendMessageW(
                self.list,
                controls::LVM_SETITEMSTATE,
                index,
                &mut state as *mut _ as isize,
            );
        }
        self.redraw();
    }

    fn redraw(&self) {
        unsafe {
            gdi::InvalidateRect(self.hwnd, null(), 0);
            gdi::InvalidateRect(self.list, null(), 0);
            // The search line shows how the best match goes on.
            gdi::InvalidateRect(self.edit, null(), 1);
        }
    }

    fn places(&self) -> Places {
        let width = self.px(look::WIDTH);
        // The event in the search bar leaves the first logos where they are.
        let chosen = if Some(self.chosen) == self.next {
            0
        } else {
            self.chosen
        };
        Places::new(self.view, self.panel_items(), chosen, width, self.dpi)
    }

    /// Moves the choice with an arrow key. `false` leaves the key to the
    /// search line.
    fn arrow(&mut self, key: u16) -> bool {
        let searching = unsafe { input::GetFocus() } == self.edit;
        let typed = unsafe { ui::GetWindowTextLengthW(self.edit) } > 0;
        let sideways = key == input::VK_LEFT || key == input::VK_RIGHT;
        if (searching && typed && sideways) || self.items.is_empty() {
            return false;
        }
        let last = self.panel_items().len().saturating_sub(1);
        let on_next = Some(self.chosen) == self.next;
        let places = self.places();
        let turn = |page: &Option<(usize, foundation::RECT)>| page.map(|(index, _)| index);
        let to = match key {
            input::VK_RIGHT if !on_next => Some((self.chosen + 1).min(last)),
            input::VK_LEFT if !on_next => Some(self.chosen.saturating_sub(1)),
            input::VK_DOWN if on_next => Some(0),
            input::VK_DOWN if self.view == View::Results && self.chosen == 0 => Some(last.min(1)),
            input::VK_DOWN => turn(&places.next),
            input::VK_UP if on_next => None,
            input::VK_UP => turn(&places.back).or(match self.view {
                View::Home => self.next,
                _ => Some(0),
            }),
            _ => None,
        };
        unsafe {
            if key == input::VK_UP && self.chosen == 0 && self.next.is_none() {
                input::SetFocus(self.edit);
            } else if searching && typed {
                input::SetFocus(self.list);
            }
        }
        if let Some(to) = to {
            self.choose(to);
        }
        true
    }

    fn activate_selected(&mut self) {
        if self.stale {
            self.add_files();
        }
        self.activate_index(self.chosen);
    }

    fn activate_index(&mut self, index: usize) {
        self.wait_for_files(false);
        let Some(item) = self.items.get(index).cloned() else {
            return;
        };
        self.activating = true;
        match self
            .launcher
            .activate(&item, daily_core::time::system_now())
        {
            Ok(Activation::OpenPath(path)) => match self.open_path(&path) {
                Ok(()) => {
                    self.activating = false;
                    let _ = self.launcher.record_activation(&item);
                    self.previous = null_mut();
                    self.hide(false);
                }
                Err(error) => self.show_error(format!("Could not open {}\n\n{error}", item.title)),
            },
            Ok(Activation::OpenDaily(path)) => match self.open_path(&path) {
                Ok(()) => {
                    self.activating = false;
                    self.previous = null_mut();
                    self.hide(false);
                }
                Err(error) => {
                    self.activating = false;
                    self.view = View::Results;
                    self.set_items(vec![Item::inline(
                        "action:timer:created",
                        "Timer created — open Clock manually",
                        "Do not enter the same timer again; it was already saved",
                        ItemKind::Timer,
                    )]);
                    self.show_message(
                        "Timer created, but Clock did not open",
                        &format!(
                            "{error}\n\nThe timer was already saved. Open Clock from the app grid; do not retry the same timer."
                        ),
                    );
                }
            },
            Ok(Activation::Results(items)) => {
                self.show_action_results(items);
                self.activating = false;
            }
            Ok(Activation::Done { restore }) => {
                self.activating = false;
                self.hide(restore);
            }
            Ok(Activation::Copy(text)) => {
                self.activating = false;
                unsafe {
                    self.suppress_change = true;
                    let text = wide(&text);
                    ui::SetWindowTextW(self.edit, text.as_ptr());
                    self.suppress_change = false;
                    ui::SendMessageW(self.edit, controls::EM_SETSEL, 0, -1);
                    ui::SendMessageW(self.edit, ui::WM_COPY, 0, 0);
                }
                self.hide(true);
            }
            Ok(Activation::None) => {
                self.activating = false;
                unsafe {
                    input::SetFocus(self.edit);
                }
            }
            Err(error) => self.show_error(error),
        }
    }

    fn open_path(&self, path: &std::path::Path) -> Result<(), String> {
        unsafe {
            let operation = wide("open");
            let directory = path.parent().map(|parent| wide(&parent.to_string_lossy()));
            let path = wide(&path.to_string_lossy());
            let result = shell::ShellExecuteW(
                self.hwnd,
                operation.as_ptr(),
                path.as_ptr(),
                null(),
                directory
                    .as_ref()
                    .map(|value| value.as_ptr())
                    .unwrap_or(null()),
                ui::SW_SHOWNORMAL,
            );
            if result as isize > 32 {
                Ok(())
            } else {
                Err(format!("ShellExecute returned {}.", result as isize))
            }
        }
    }

    fn show_action_results(&mut self, items: Vec<Item>) {
        unsafe {
            self.suppress_change = true;
            let empty = wide("");
            ui::SetWindowTextW(self.edit, empty.as_ptr());
            self.suppress_change = false;
        }
        self.next = None;
        self.view = View::Results;
        self.set_items(items);
        unsafe {
            input::SetFocus(self.edit);
        }
    }

    fn show_error(&mut self, error: String) {
        self.show_message("Launcher", &error);
        self.activating = false;
    }

    fn show_message(&mut self, title: &str, message: &str) {
        unsafe {
            self.activating = true;
            let message = wide(message);
            let title = wide(title);
            ui::MessageBoxW(
                self.hwnd,
                message.as_ptr(),
                title.as_ptr(),
                ui::MB_OK | ui::MB_ICONERROR,
            );
            self.activating = false;
            input::SetFocus(self.edit);
        }
    }

    fn take_shortcut(&mut self) {
        let took = hotkeys::windows::take(self.hwnd, HOTKEY_ID, Shortcut::Launcher);
        // Helper may own the hotkey. Launcher then opens its window instead.
        self.hotkey_registered = took.is_ok();
    }

    fn toggle(&mut self) {
        if self.visible {
            self.hide(true);
        } else {
            self.show();
        }
    }

    fn show(&mut self) {
        unsafe {
            if self.visible {
                ui::SetForegroundWindow(self.hwnd);
                input::SetFocus(self.edit);
                return;
            }
            let foreground = ui::GetForegroundWindow();
            self.previous = if foreground.is_null() || foreground == self.hwnd {
                null_mut()
            } else {
                foreground
            };
            let target = if self.previous.is_null() {
                self.hwnd
            } else {
                self.previous
            };
            let monitor = gdi::MonitorFromWindow(target, gdi::MONITOR_DEFAULTTONEAREST);
            let mut info: gdi::MONITORINFO = zeroed();
            info.cbSize = size_of::<gdi::MONITORINFO>() as u32;
            gdi::GetMonitorInfoW(monitor, &mut info);
            let work = info.rcWork;
            self.update_colors();
            self.set_dpi(hidpi::GetDpiForWindow(target).max(96));
            self.suppress_change = true;
            let empty = wide("");
            ui::SetWindowTextW(self.edit, empty.as_ptr());
            self.suppress_change = false;
            // The bar stays in one place, whatever is below it.
            let x = (work.left + work.right - self.px(look::WIDTH)) / 2;
            let y = work.top + (work.bottom - work.top) / 4;
            let moved = ui::SWP_NOSIZE | ui::SWP_NOACTIVATE;
            ui::SetWindowPos(self.hwnd, ui::HWND_TOPMOST, x, y, 0, 0, moved);
            ui::GetCursorPos(&mut self.mouse);
            self.refresh_query();
            self.visible = true;
            ui::ShowWindow(self.backdrop.hwnd, ui::SW_SHOWNOACTIVATE);
            ui::ShowWindow(self.hwnd, ui::SW_SHOW);
            ui::SetForegroundWindow(self.hwnd);
            input::SetFocus(self.edit);
            ui::SendMessageW(self.edit, controls::EM_SETSEL, 0, -1);
        }
    }

    fn hide(&mut self, restore: bool) {
        unsafe {
            if !self.visible {
                return;
            }
            self.visible = false;
            self.wait_for_files(false);
            self.hiding = true;
            // Plain hiding looks for another window to focus, and can pick the
            // backdrop. The previous window gets the focus below.
            let how = ui::SWP_HIDEWINDOW
                | ui::SWP_NOACTIVATE
                | ui::SWP_NOMOVE
                | ui::SWP_NOSIZE
                | ui::SWP_NOZORDER;
            for window in [self.backdrop.hwnd, self.hwnd] {
                ui::SetWindowPos(window, null_mut(), 0, 0, 0, 0, how);
            }
            self.hiding = false;
            if restore && !self.previous.is_null() && ui::IsWindow(self.previous) != 0 {
                ui::SetForegroundWindow(self.previous);
            }
            self.previous = null_mut();
        }
    }

    fn toggle_focus(&mut self) {
        unsafe {
            if input::GetFocus() == self.edit {
                self.focus_list();
            } else {
                input::SetFocus(self.edit);
            }
        }
    }

    /// Room for the cat above "Nothing found".
    fn art_area(&self) -> Option<Rect> {
        let top = self.px(look::BAR + look::GAP);
        (self.view == View::Empty).then(|| Rect {
            left: 0,
            top: top + self.px(20),
            right: self.px(look::WIDTH),
            bottom: top + self.places().height - self.px(look::NOTHING),
        })
    }

    fn focus_list(&mut self) {
        unsafe {
            if !self.list.is_null() && !self.items.is_empty() {
                input::SetFocus(self.list);
            }
        }
    }

    fn quit(&mut self) {
        unsafe {
            self.hide(true);
            ui::DestroyWindow(self.hwnd);
        }
    }

    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    /// Gives the window the size of what it shows.
    fn fit(&mut self) {
        let (width, bar) = (self.px(look::WIDTH), self.px(look::BAR));
        let top = bar + self.px(look::GAP);
        let tall = self.places().height;
        let shape = |top: i32, bottom: i32| foundation::RECT {
            left: 0,
            top,
            right: width,
            bottom,
        };
        let shapes = [
            (shape(0, bar), self.px(look::BAR_RADIUS)),
            (shape(top, top + tall), self.px(look::PANEL_RADIUS)),
        ];
        unsafe {
            let how = ui::SWP_NOMOVE | ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
            ui::SetWindowPos(self.hwnd, null_mut(), 0, 0, width, top + tall, how);
            let theme = self.brushes.theme();
            self.backdrop.fit(self.hwnd, &shapes, &theme, self.dpi);
            let (left, line) = (self.px(60), self.px(28));
            let end = match self.next.and_then(|next| self.items.get(next)) {
                Some(item) => self.chip(item).left - self.px(12),
                None => width - self.px(28),
            };
            ui::MoveWindow(self.edit, left, (bar - line) / 2, end - left, line, 1);
            ui::MoveWindow(self.list, 0, top, width, tall, 1);
            // Without items the window says so itself.
            let how = if self.view == View::Empty {
                ui::SW_HIDE
            } else {
                ui::SW_SHOWNA
            };
            ui::ShowWindow(self.list, how);
        }
        self.redraw();
    }

    /// Where the next event is in the search bar.
    fn chip(&self, item: &Item) -> foundation::RECT {
        let (width, theme) = (self.px(look::WIDTH), self.brushes.theme());
        Canvas::new(width, 1, theme, self.dpi)
            .map(|canvas| look::chip(&canvas, item, &self.fonts))
            .unwrap_or_default()
    }

    fn set_dpi(&mut self, dpi: u32) {
        if dpi == self.dpi {
            return;
        }
        self.dpi = dpi;
        self.recreate_fonts();
        self.fit();
    }

    fn recreate_fonts(&mut self) {
        let old = std::mem::replace(&mut self.fonts, Fonts::new(self.dpi));
        let font = self.fonts.search as usize;
        unsafe {
            ui::SendMessageW(self.edit, ui::WM_SETFONT, font, 1);
        }
        drop(old);
    }

    fn update_colors(&mut self) {
        self.brushes.refresh();
        self.fit();
    }

    fn paint(&self, dc: gdi::HDC) {
        let mut client = foundation::RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        let theme = self.brushes.theme();
        let Some(mut canvas) = Canvas::new(client.right, client.bottom, theme, self.dpi) else {
            return;
        };
        let next = self
            .next
            .map(|next| (&self.items[next], self.chosen == next));
        let typed = unsafe { ui::GetWindowTextLengthW(self.edit) } > 0;
        let empty = (self.view == View::Empty).then_some(typed);
        look::paint_window(&mut canvas, &self.fonts, next, empty);
        canvas.present(dc, 0, 0);
        if let Some(area) = self.art_area() {
            let (step, behind) = (self.art.step(), theme.background);
            draw_art(dc, area, &art::CAT, step, theme, behind, self.dpi);
        }
    }

    unsafe fn paint_list(&mut self, dc: gdi::HDC) {
        let places = self.places();
        let (width, theme) = (self.px(look::WIDTH), self.brushes.theme());
        let Some(mut canvas) = Canvas::new(width, places.height, theme, self.dpi) else {
            return;
        };
        let count = self.next.unwrap_or(self.items.len());
        let shown = (self.view, &self.items[..count]);
        let focused = input::GetFocus() == self.list;
        let chosen = (self.chosen, focused);
        let (icons, fonts) = (&mut self.icons, &self.fonts);
        look::paint_panel(&mut canvas, shown, &places, icons, fonts, chosen);
        canvas.present(dc, 0, 0);
    }

    /// The rest of the best match's name, after what was typed.
    fn ghost(&self, typed: &str) -> Option<String> {
        let item = self.items.first().filter(|_| self.view == View::Results)?;
        let mut rest = item.title.chars();
        for letter in typed.chars() {
            if !rest.next()?.to_lowercase().eq(letter.to_lowercase()) {
                return None;
            }
        }
        Some(rest.collect())
    }
}

impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            if self.hotkey_registered && !self.hwnd.is_null() {
                hotkeys::windows::let_go(self.hwnd, HOTKEY_ID);
            }
            if !self.hwnd.is_null() {
                ui::DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe fn window_text(hwnd: foundation::HWND) -> String {
    let length = ui::GetWindowTextLengthW(hwnd);
    let mut buffer = vec![0u16; length as usize + 1];
    let copied = ui::GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
    buffer.truncate(copied.max(0) as usize);
    String::from_utf16_lossy(&buffer)
}

fn point(lparam: isize) -> (i32, i32) {
    (lparam as i16 as i32, (lparam >> 16) as i16 as i32)
}

/// Writes the hint into the empty search line, and how the best match goes on
/// after what was typed.
unsafe extern "system" fn search_proc(
    hwnd: foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    let result = shell::DefSubclassProc(hwnd, message, wparam, lparam);
    let parent = ui::GetWindowLongPtrW(ui::GetParent(hwnd), ui::GWLP_USERDATA);
    let Some(app) = (parent as *const App).as_ref() else {
        return result;
    };
    if message != ui::WM_PAINT {
        return result;
    }
    let typed = window_text(hwnd);
    // The little space leaves the text cursor visible.
    let (words, space) = if typed.is_empty() {
        (CUE.to_string(), app.px(5))
    } else {
        (app.ghost(&typed).unwrap_or_default(), app.px(1))
    };
    let dc = gdi::GetDC(hwnd);
    let old = gdi::SelectObject(dc, app.fonts.search);
    let mut place = foundation::RECT::default();
    ui::GetClientRect(hwnd, &mut place);
    let (typed, mut size) = (wide(&typed), foundation::SIZE::default());
    gdi::GetTextExtentPoint32W(dc, typed.as_ptr(), typed.len() as i32 - 1, &mut size);
    place.left += size.cx + space;
    if place.left < place.right {
        gdi::SetBkMode(dc, gdi::TRANSPARENT as i32);
        gdi::SetTextColor(dc, colorref(app.brushes.theme().text_muted));
        let how = gdi::DT_SINGLELINE | gdi::DT_NOPREFIX | gdi::DT_END_ELLIPSIS;
        gdi::DrawTextW(dc, wide(&words).as_ptr(), -1, &mut place, how);
    }
    gdi::SelectObject(dc, old);
    gdi::ReleaseDC(hwnd, dc);
    result
}

/// The panel is drawn here, so the mouse is looked after here as well.
unsafe extern "system" fn list_proc(
    hwnd: foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    let parent = ui::GetWindowLongPtrW(ui::GetParent(hwnd), ui::GWLP_USERDATA);
    let Some(app) = (parent as *mut App).as_mut() else {
        return shell::DefSubclassProc(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_ERASEBKGND => 1,
        ui::WM_PAINT => {
            let mut paint: gdi::PAINTSTRUCT = zeroed();
            let dc = gdi::BeginPaint(hwnd, &mut paint);
            app.paint_list(dc);
            gdi::EndPaint(hwnd, &paint);
            0
        }
        ui::WM_MOUSEMOVE => {
            let mut now = foundation::POINT::default();
            ui::GetCursorPos(&mut now);
            if (now.x, now.y) != (app.mouse.x, app.mouse.y) {
                app.mouse = now;
                let (x, y) = point(lparam);
                let under = app.places().at(x, y);
                if let Some(index) = under.filter(|index| *index != app.chosen) {
                    app.choose(index);
                }
            }
            0
        }
        // The keyboard stays in the search line.
        ui::WM_LBUTTONDOWN | ui::WM_LBUTTONDBLCLK | ui::WM_RBUTTONDOWN => 0,
        ui::WM_LBUTTONUP => {
            let (places, (x, y)) = (app.places(), point(lparam));
            if let Some(index) = places.turn(x, y) {
                app.choose(index);
            } else if let Some(index) = places.at(x, y) {
                app.activate_index(index);
            }
            0
        }
        ui::WM_SETFOCUS | ui::WM_KILLFOCUS => {
            let result = shell::DefSubclassProc(hwnd, message, wparam, lparam);
            gdi::InvalidateRect(hwnd, null(), 0);
            result
        }
        _ => shell::DefSubclassProc(hwnd, message, wparam, lparam),
    }
}

fn pretranslate(app: &mut App, message: &ui::MSG) -> bool {
    unsafe {
        // Typing goes on in the search line, wherever the keyboard is.
        if message.message == ui::WM_CHAR && app.visible && message.hwnd == app.list {
            let key = message.wParam as u16;
            if key >= 32 || key == input::VK_BACK {
                input::SetFocus(app.edit);
                ui::SendMessageW(app.edit, controls::EM_SETSEL, usize::MAX, -1);
                ui::SendMessageW(app.edit, ui::WM_CHAR, message.wParam, message.lParam);
                return true;
            }
        }
        if message.message == ui::WM_MOUSEWHEEL && app.visible {
            let places = app.places();
            let back = (message.wParam >> 16) as i16 > 0;
            if let Some((index, _)) = if back { places.back } else { places.next } {
                app.choose(index);
            }
            return true;
        }
        if message.message != ui::WM_KEYDOWN || !app.visible {
            return false;
        }
        match message.wParam as u16 {
            input::VK_ESCAPE => {
                app.hide(true);
                true
            }
            input::VK_RETURN => {
                app.activate_selected();
                true
            }
            input::VK_TAB => {
                app.toggle_focus();
                true
            }
            key @ (input::VK_LEFT | input::VK_RIGHT | input::VK_UP | input::VK_DOWN) => {
                app.arrow(key)
            }
            value if value == b'A' as u16 && input::GetKeyState(input::VK_CONTROL as i32) < 0 => {
                input::SetFocus(app.edit);
                ui::SendMessageW(app.edit, controls::EM_SETSEL, 0, -1);
                true
            }
            value if value == b'Q' as u16 && input::GetKeyState(input::VK_CONTROL as i32) < 0 => {
                app.quit();
                true
            }
            _ => false,
        }
    }
}

unsafe extern "system" fn wndproc(
    hwnd: foundation::HWND,
    message: u32,
    wparam: foundation::WPARAM,
    lparam: foundation::LPARAM,
) -> foundation::LRESULT {
    let pointer = ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA);
    if pointer == 0 {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let app = &mut *(pointer as *mut App);
    match message {
        ui::WM_TIMER if wparam == ArtPlayer::TIMER => {
            let theme = app.brushes.theme();
            let area = app.art_area().filter(|_| app.visible);
            let behind = theme.background;
            app.art.tick(hwnd, area, &art::CAT, theme, behind, app.dpi);
            0
        }
        ui::WM_TIMER if wparam == FILES_TIMER => {
            app.add_files();
            0
        }
        changed if changed == hotkeys::windows::changed() => {
            app.take_shortcut();
            0
        }
        ui::WM_HOTKEY => {
            app.toggle();
            0
        }
        WM_SHOW => {
            app.show();
            0
        }
        ui::WM_COMMAND
            if lparam == app.edit as isize
                && (wparam >> 16) as u32 == ui::EN_CHANGE
                && !app.suppress_change =>
        {
            app.refresh_query();
            0
        }
        ui::WM_NOTIFY => {
            let header = &*(lparam as *const controls::NMHDR);
            if header.hwndFrom == app.list && header.code == controls::LVN_ITEMCHANGED {
                // A screen reader can choose an item too.
                let change = &*(lparam as *const controls::NMLISTVIEW);
                let index = change.iItem as usize;
                let on = change.uNewState & controls::LVIS_SELECTED != 0;
                if on && index != app.chosen && index < app.items.len() {
                    app.chosen = index;
                    app.redraw();
                }
            }
            0
        }
        WM_ICON => {
            app.icons.receive(lparam);
            gdi::InvalidateRect(app.list, null(), 0);
            0
        }
        ui::WM_ACTIVATEAPP if wparam == 0 && app.visible && !app.activating && !app.hiding => {
            app.hide(false);
            0
        }
        ui::WM_LBUTTONUP => {
            let (x, y) = point(lparam);
            if let Some(next) = app.next {
                let chip = app.chip(&app.items[next]);
                if (chip.left..chip.right).contains(&x) && (chip.top..chip.bottom).contains(&y) {
                    app.activate_index(next);
                }
            }
            0
        }
        ui::WM_DPICHANGED => {
            app.set_dpi((wparam & 0xffff) as u32);
            let suggested = &*(lparam as *const foundation::RECT);
            ui::SetWindowPos(
                hwnd,
                null_mut(),
                suggested.left,
                suggested.top,
                0,
                0,
                ui::SWP_NOZORDER | ui::SWP_NOACTIVATE | ui::SWP_NOSIZE,
            );
            app.fit();
            0
        }
        ui::WM_SETTINGCHANGE => {
            app.update_colors();
            0
        }
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORSTATIC | ui::WM_CTLCOLORLISTBOX => {
            let dc = wparam as gdi::HDC;
            let theme = app.brushes.theme();
            gdi::SetTextColor(dc, colorref(theme.text));
            gdi::SetBkColor(dc, colorref(theme.background));
            app.brushes.background() as isize
        }
        ui::WM_PAINT => {
            let mut paint: gdi::PAINTSTRUCT = zeroed();
            let dc = gdi::BeginPaint(hwnd, &mut paint);
            app.paint(dc);
            gdi::EndPaint(hwnd, &paint);
            0
        }
        ui::WM_ERASEBKGND => 1,
        ui::WM_CLOSE => {
            app.quit();
            0
        }
        ui::WM_DESTROY => {
            if app.hotkey_registered {
                hotkeys::windows::let_go(hwnd, HOTKEY_ID);
                app.hotkey_registered = false;
            }
            app.hwnd = null_mut();
            ui::PostQuitMessage(0);
            0
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
