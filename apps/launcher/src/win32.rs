#![allow(unsafe_code)]

use crate::config::Hotkey;
use crate::desktop_win32::WindowsDesktop;
use crate::look::{self, Chosen, Fonts, Icons};
use crate::system::SystemActions;
use crate::{Activation, Config, Item, ItemKind, Launcher, RecentStore, SearchServiceAdapter};
use design_tokens::ui::win32::canvas::{self, Canvas};
use design_tokens::ui::win32::{draw_art, window_icons, ArtPlayer, Brushes};
use design_tokens::ui::{art, colorref, IconKind, Metrics, Rect};
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Graphics::{Dwm as dwm, Gdi as gdi};
use windows_sys::Win32::System::LibraryLoader as loader;
use windows_sys::Win32::System::Threading as threading;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::Shell as shell;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const HOTKEY_ID: i32 = 1;
const WM_SHOW: u32 = ui::WM_APP + 1;
const WM_ICON: u32 = ui::WM_APP + 2;
const CLASS_NAME: &str = "LyfeOS.Launcher.Window";
/// Sizes at 96 DPI.
const SEARCH: i32 = 64;
const HINTS: i32 = 44;
const EDGE: i32 = 12;
const TILE: i32 = 104;
const COLUMNS: i32 = 6;
const ROW: i32 = 48;
const ANSWER: i32 = 140;
const CUE: &str = "Search apps, windows and files, or type “mute Discord”";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

#[derive(Default)]
struct Options {
    config: Option<PathBuf>,
    show: bool,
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
        let help = "Launcher\n\nUsage: launcher.exe [--config PATH] [--show] [--clear-recents]\n\nStarts hidden and registers the configured hotkey. --show opens the window once.\n--clear-recents clears local recent items and exits. Ctrl+Q or Alt+F4 exits.";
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
    let hotkey = Hotkey::parse(&config.hotkey)?;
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
                ui::PostMessageW(existing, WM_SHOW, 0, 0);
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
        let hwnd = ui::CreateWindowExW(
            ui::WS_EX_TOOLWINDOW | ui::WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            ui::WS_POPUP | ui::WS_CLIPCHILDREN,
            0,
            0,
            720,
            480,
            null_mut(),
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

        // Windows 11 then draws the round corners, the edge and the shadow.
        let round = dwm::DWMWCP_ROUND;
        let corners = dwm::DwmSetWindowAttribute(
            hwnd,
            dwm::DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const round).cast(),
            size_of_val(&round) as u32,
        );
        if corners < 0 {
            let style = ui::GetWindowLongPtrW(hwnd, ui::GWL_STYLE) | ui::WS_BORDER as isize;
            ui::SetWindowLongPtrW(hwnd, ui::GWL_STYLE, style);
        }
        let mut app = Box::new(App {
            hwnd,
            instance,
            launcher,
            hotkey,
            edit: null_mut(),
            list: null_mut(),
            items: Vec::new(),
            mode: None,
            previous: null_mut(),
            visible: false,
            activating: false,
            hiding: false,
            suppress_change: false,
            hotkey_registered: false,
            rows: 0,
            art: ArtPlayer::default(),
            brushes: Brushes::new(),
            fonts: Fonts::new(96),
            icons: Icons::new(hwnd, WM_ICON),
            dpi: 96,
        });
        ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, &mut *app as *mut App as isize);
        let result = (|| {
            app.initialize()?;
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Grid,
    Results,
    /// One sum, in large.
    Answer,
}

struct App {
    hwnd: foundation::HWND,
    instance: foundation::HINSTANCE,
    launcher: Launcher<SearchServiceAdapter>,
    hotkey: Hotkey,
    edit: foundation::HWND,
    list: foundation::HWND,
    items: Vec<Item>,
    mode: Option<ViewMode>,
    previous: foundation::HWND,
    visible: bool,
    activating: bool,
    hiding: bool,
    suppress_change: bool,
    hotkey_registered: bool,
    /// Empty pictures, which are what sets the size of tiles and rows.
    rows: isize,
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
            self.update_colors();
            self.layout();
            let registered = input::RegisterHotKey(
                self.hwnd,
                HOTKEY_ID,
                self.hotkey.modifiers | input::MOD_NOREPEAT,
                self.hotkey.key,
            );
            // Helper may own the hotkey. Launcher then opens its window instead.
            self.hotkey_registered = registered != 0;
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

    fn create_list(&mut self, mode: ViewMode) -> Result<(), String> {
        unsafe {
            if !self.list.is_null() {
                ui::DestroyWindow(self.list);
                self.list = null_mut();
            }
            self.mode = None;
            let view_style = match mode {
                ViewMode::Grid => controls::LVS_ICON | controls::LVS_AUTOARRANGE,
                _ => controls::LVS_REPORT | controls::LVS_NOCOLUMNHEADER,
            };
            let class = wide("SysListView32");
            let title = wide("Results");
            self.list = ui::CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                ui::WS_CHILD
                    | ui::WS_VISIBLE
                    | ui::WS_TABSTOP
                    | view_style
                    | controls::LVS_SINGLESEL
                    | controls::LVS_SHOWSELALWAYS
                    | controls::LVS_SHAREIMAGELISTS,
                0,
                0,
                1,
                1,
                self.hwnd,
                null_mut(),
                self.instance,
                null(),
            );
            if self.list.is_null() {
                return Err(format!(
                    "could not create the result list: {}",
                    std::io::Error::last_os_error()
                ));
            }
            self.mode = Some(mode);
            // The rows are drawn here, so they only need the size.
            let size = match mode {
                ViewMode::Grid => 48,
                ViewMode::Results => ROW,
                ViewMode::Answer => ANSWER,
            };
            let (tall, wide) = (self.px(size), if mode == ViewMode::Grid { size } else { 1 });
            let old = self.rows;
            self.rows =
                controls::ImageList_Create(self.px(wide), tall, controls::ILC_COLOR32, 0, 1);
            let which = if mode == ViewMode::Grid {
                controls::LVSIL_NORMAL
            } else {
                controls::LVSIL_SMALL
            };
            ui::SendMessageW(
                self.list,
                controls::LVM_SETIMAGELIST,
                which as usize,
                self.rows,
            );
            if old != 0 {
                controls::ImageList_Destroy(old);
            }
            ui::SendMessageW(self.list, ui::WM_SETFONT, self.fonts.body as usize, 1);
            ui::SendMessageW(
                self.list,
                controls::LVM_SETEXTENDEDLISTVIEWSTYLE,
                0,
                (controls::LVS_EX_FULLROWSELECT | controls::LVS_EX_DOUBLEBUFFER) as isize,
            );
            if mode != ViewMode::Grid {
                // Readers get the second column too.
                self.insert_column(0, "Name");
                self.insert_column(1, "Type and location");
            }
            self.apply_list_colors();
            self.layout();
            Ok(())
        }
    }

    unsafe fn insert_column(&self, index: i32, text: &str) {
        let text = wide(text);
        let mut column = controls::LVCOLUMNW {
            mask: controls::LVCF_TEXT | controls::LVCF_WIDTH,
            pszText: text.as_ptr() as *mut u16,
            ..zeroed()
        };
        ui::SendMessageW(
            self.list,
            controls::LVM_INSERTCOLUMNW,
            index as usize,
            &mut column as *mut _ as isize,
        );
    }

    fn refresh_query(&mut self) -> Result<(), String> {
        let query = unsafe { window_text(self.edit) };
        self.items = self.launcher.query(&query);
        let sum = |item: &Item| item.kind == ItemKind::Calculator;
        let mode = match self.items.as_slice() {
            _ if query.trim().is_empty() => ViewMode::Grid,
            [item] if sum(item) && item.target.path().is_none() => ViewMode::Answer,
            _ => ViewMode::Results,
        };
        if self.mode != Some(mode) {
            self.create_list(mode)?;
        }
        self.populate_list();
        Ok(())
    }

    fn populate_list(&mut self) {
        unsafe {
            if self.list.is_null() {
                return;
            }
            ui::SendMessageW(self.list, controls::LVM_DELETEALLITEMS, 0, 0);
            for (index, item) in self.items.iter().enumerate() {
                let title = wide(&item.title);
                let mut entry = controls::LVITEMW {
                    mask: controls::LVIF_TEXT | controls::LVIF_PARAM,
                    iItem: index as i32,
                    pszText: title.as_ptr() as *mut u16,
                    lParam: index as isize + 1,
                    ..zeroed()
                };
                ui::SendMessageW(
                    self.list,
                    controls::LVM_INSERTITEMW,
                    0,
                    &mut entry as *mut _ as isize,
                );
                if self.mode != Some(ViewMode::Grid) {
                    let subtitle = wide(&format!("{} · {}", item.kind.label(), item.subtitle));
                    let mut subitem = controls::LVITEMW {
                        mask: controls::LVIF_TEXT,
                        iItem: index as i32,
                        iSubItem: 1,
                        pszText: subtitle.as_ptr() as *mut u16,
                        ..zeroed()
                    };
                    ui::SendMessageW(
                        self.list,
                        controls::LVM_SETITEMTEXTW,
                        index,
                        &mut subitem as *mut _ as isize,
                    );
                }
            }
            if !self.items.is_empty() {
                let mut selected = controls::LVITEMW {
                    state: controls::LVIS_SELECTED | controls::LVIS_FOCUSED,
                    stateMask: controls::LVIS_SELECTED | controls::LVIS_FOCUSED,
                    ..zeroed()
                };
                ui::SendMessageW(
                    self.list,
                    controls::LVM_SETITEMSTATE,
                    0,
                    &mut selected as *mut _ as isize,
                );
                ui::SendMessageW(self.list, controls::LVM_ENSUREVISIBLE, 0, 0);
            }
            // Without results the window says so itself.
            let how = if self.items.is_empty() {
                ui::SW_HIDE
            } else {
                ui::SW_SHOWNA
            };
            ui::ShowWindow(self.list, how);
            if self.items.is_empty() {
                self.art.play(self.hwnd);
            }
            gdi::InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn selected_index(&self) -> i32 {
        unsafe {
            if self.list.is_null() {
                return -1;
            }
            ui::SendMessageW(
                self.list,
                controls::LVM_GETNEXTITEM,
                usize::MAX,
                controls::LVNI_SELECTED as isize,
            ) as i32
        }
    }

    fn activate_selected(&mut self) {
        let index = self.selected_index();
        if index >= 0 {
            self.activate_index(index as usize);
        }
    }

    fn activate_index(&mut self, index: usize) {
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
                    self.items = vec![Item::inline(
                        "action:timer:created",
                        "Timer created — open Clock manually",
                        "Do not enter the same timer again; it was already saved",
                        ItemKind::Timer,
                    )];
                    self.populate_list();
                    self.show_message(
                        "Timer created, but Clock did not open",
                        &format!(
                            "{error}\n\nThe timer was already saved. Open Clock from the app grid; do not retry the same timer."
                        ),
                    );
                }
            },
            Ok(Activation::Results(items)) => {
                let result = self.show_action_results(items);
                self.activating = false;
                if let Err(error) = result {
                    self.show_error(error);
                }
            }
            Ok(Activation::Done { restore }) => {
                self.activating = false;
                self.hide(restore);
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

    fn show_action_results(&mut self, items: Vec<Item>) -> Result<(), String> {
        unsafe {
            self.suppress_change = true;
            let empty = wide("");
            ui::SetWindowTextW(self.edit, empty.as_ptr());
            self.suppress_change = false;
        }
        self.items = items;
        if self.mode != Some(ViewMode::Results) {
            self.create_list(ViewMode::Results)?;
        }
        self.populate_list();
        unsafe {
            input::SetFocus(self.edit);
        }
        Ok(())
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
            if let Err(error) = self.refresh_query() {
                let message = wide(&error);
                let title = wide("Launcher");
                ui::MessageBoxW(
                    self.hwnd,
                    message.as_ptr(),
                    title.as_ptr(),
                    ui::MB_OK | ui::MB_ICONERROR,
                );
                return;
            }
            let scale = self.scale();
            let work_width = work.right - work.left;
            let work_height = work.bottom - work.top;
            let width = (720.0 * scale) as i32;
            let height = (480.0 * scale) as i32;
            let width = width.min(work_width - (32.0 * scale) as i32).max(320);
            let height = height.min(work_height - (32.0 * scale) as i32).max(240);
            let x = work.left + (work_width - width) / 2;
            let y = work.top + (work_height - height) / 3;
            self.layout();
            self.visible = true;
            ui::SetWindowPos(
                self.hwnd,
                ui::HWND_TOPMOST,
                x,
                y,
                width,
                height,
                ui::SWP_SHOWWINDOW,
            );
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
            self.hiding = true;
            ui::ShowWindow(self.hwnd, ui::SW_HIDE);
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
        let mut client = foundation::RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        let (top, bottom) = self.lines();
        self.items.is_empty().then_some(Rect {
            left: 0,
            top: top + self.px(16),
            right: client.right,
            bottom: bottom - self.px(look::NOTHING),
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

    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    /// Six tiles share what the scroll bar leaves.
    fn tile(&self) -> (i32, i32) {
        let mut client = foundation::RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
            let bar = hidpi::GetSystemMetricsForDpi(ui::SM_CXVSCROLL, self.dpi);
            let width = (client.right - 2 * self.px(EDGE) - bar) / COLUMNS;
            (width, self.px(TILE))
        }
    }

    /// The lines below the search and above the key hints.
    fn lines(&self) -> (i32, i32) {
        let mut client = foundation::RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        (self.px(SEARCH), client.bottom - self.px(HINTS))
    }

    fn layout(&self) {
        unsafe {
            let mut client: foundation::RECT = zeroed();
            ui::GetClientRect(self.hwnd, &mut client);
            let (top, bottom) = self.lines();
            let (left, tall) = (self.px(52), self.px(32));
            let width = client.right - left - self.px(20);
            let above = (top - tall) / 2;
            ui::MoveWindow(self.edit, left, above, width.max(1), tall, 1);
            if !self.list.is_null() {
                let edge = self.px(EDGE);
                let width = (client.right - 2 * edge).max(1);
                let (top, bottom) = (top + self.px(9), bottom - self.px(8));
                if self.mode == Some(ViewMode::Grid) {
                    let (wide, tall) = self.tile();
                    let spacing = (tall << 16 | wide) as isize;
                    ui::SendMessageW(self.list, controls::LVM_SETICONSPACING, 0, spacing);
                }
                ui::MoveWindow(self.list, edge, top, width, (bottom - top).max(1), 1);
                let bar = if self.mode == Some(ViewMode::Answer) {
                    0
                } else {
                    hidpi::GetSystemMetricsForDpi(ui::SM_CXVSCROLL, self.dpi)
                };
                let row = width - bar;
                for (column, width) in [(0, row - 1), (1, 1)] {
                    let how = controls::LVM_SETCOLUMNWIDTH;
                    ui::SendMessageW(self.list, how, column, width as isize);
                }
            }
        }
    }

    fn set_dpi(&mut self, dpi: u32) {
        if dpi == self.dpi {
            return;
        }
        unsafe {
            let had_list_focus = !self.list.is_null() && input::GetFocus() == self.list;
            self.dpi = dpi;
            self.recreate_fonts();
            if let Some(mode) = self.mode {
                let _ = self.create_list(mode);
                self.populate_list();
            }
            self.layout();
            if had_list_focus {
                self.focus_list();
            }
        }
    }

    fn recreate_fonts(&mut self) {
        let old = std::mem::replace(&mut self.fonts, Fonts::new(self.dpi));
        for (child, font) in [(self.edit, self.fonts.search), (self.list, self.fonts.body)] {
            if !child.is_null() {
                unsafe {
                    ui::SendMessageW(child, ui::WM_SETFONT, font as usize, 1);
                }
            }
        }
        drop(old);
    }

    fn update_colors(&mut self) {
        self.brushes.refresh();
        self.apply_list_colors();
        for child in [self.hwnd, self.edit, self.list] {
            if !child.is_null() {
                unsafe {
                    gdi::InvalidateRect(child, null(), 1);
                }
            }
        }
    }

    fn apply_list_colors(&self) {
        unsafe {
            if self.list.is_null() {
                return;
            }
            let theme = self.brushes.theme();
            let behind = colorref(theme.background) as isize;
            ui::SendMessageW(self.list, controls::LVM_SETBKCOLOR, 0, behind);
            canvas::theme_scroll_bars(self.list, &theme);
        }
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
        let item = self.items.get(self.selected_index().max(0) as usize);
        let typed = unsafe { ui::GetWindowTextLengthW(self.edit) } > 0;
        look::paint_window(&mut canvas, &self.fonts, self.lines(), item, typed);
        canvas.present(dc, 0, 0);
        if let Some(area) = self.art_area() {
            let (step, behind) = (self.art.step(), theme.background);
            draw_art(dc, area, &art::CAT, step, theme, behind, self.dpi);
        }
    }

    /// Draws a whole tile or row in place of the list.
    unsafe fn paint_item(&mut self, draw: &controls::NMLVCUSTOMDRAW) -> u32 {
        match draw.nmcd.dwDrawStage {
            controls::CDDS_PREPAINT => return controls::CDRF_NOTIFYITEMDRAW,
            controls::CDDS_ITEMPREPAINT => {}
            _ => return controls::CDRF_DODEFAULT,
        }
        let index = draw.nmcd.dwItemSpec;
        let Some(item) = self.items.get(index) else {
            return controls::CDRF_SKIPDEFAULT;
        };
        let grid = self.mode == Some(ViewMode::Grid);
        let mut place = foundation::RECT {
            left: if grid {
                controls::LVIR_ICON
            } else {
                controls::LVIR_BOUNDS
            } as i32,
            ..Default::default()
        };
        let asked = &mut place as *mut _ as isize;
        if ui::SendMessageW(self.list, controls::LVM_GETITEMRECT, index, asked) == 0 {
            return controls::CDRF_SKIPDEFAULT;
        }
        if grid {
            let ((wide, tall), middle) = (self.tile(), (place.left + place.right) / 2);
            place.left = middle - wide / 2;
            place.right = place.left + wide;
            place.bottom = place.top + tall;
        }
        let (width, height) = (place.right - place.left, place.bottom - place.top);
        let theme = self.brushes.theme();
        let Some(mut canvas) = Canvas::new(width, height, theme, self.dpi) else {
            return controls::CDRF_DODEFAULT;
        };
        let chosen = Chosen(
            index as i32 == self.selected_index(),
            input::GetFocus() == self.list,
        );
        let (icons, fonts) = (&mut self.icons, &self.fonts);
        match self.mode {
            Some(ViewMode::Grid) => look::paint_tile(&mut canvas, item, icons, fonts, chosen),
            Some(ViewMode::Answer) => look::paint_answer(&mut canvas, item, fonts),
            _ => look::paint_row(&mut canvas, item, icons, fonts, chosen),
        }
        canvas.present(draw.nmcd.hdc, place.left, place.top);
        controls::CDRF_SKIPDEFAULT
    }
}

impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            if self.hotkey_registered && !self.hwnd.is_null() {
                input::UnregisterHotKey(self.hwnd, HOTKEY_ID);
            }
            if !self.hwnd.is_null() {
                ui::DestroyWindow(self.hwnd);
            }
            if self.rows != 0 {
                controls::ImageList_Destroy(self.rows);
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

/// Writes the hint into the empty search line. Windows' own needs a newer
/// version of its controls than this program asks for.
unsafe extern "system" fn search_proc(
    hwnd: foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    let result = shell::DefSubclassProc(hwnd, message, wparam, lparam);
    if message == ui::WM_PAINT && ui::GetWindowTextLengthW(hwnd) == 0 {
        let parent = ui::GetWindowLongPtrW(ui::GetParent(hwnd), ui::GWLP_USERDATA);
        if let Some(app) = (parent as *const App).as_ref() {
            let dc = gdi::GetDC(hwnd);
            let mut place = foundation::RECT::default();
            ui::GetClientRect(hwnd, &mut place);
            // Leaves the text cursor visible.
            place.left += app.px(3);
            let old = gdi::SelectObject(dc, app.fonts.search);
            gdi::SetBkMode(dc, gdi::TRANSPARENT as i32);
            gdi::SetTextColor(dc, colorref(app.brushes.theme().text_muted));
            let how = gdi::DT_SINGLELINE | gdi::DT_NOPREFIX | gdi::DT_END_ELLIPSIS;
            gdi::DrawTextW(dc, wide(CUE).as_ptr(), -1, &mut place, how);
            gdi::SelectObject(dc, old);
            gdi::ReleaseDC(hwnd, dc);
        }
    }
    result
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
            input::VK_DOWN if input::GetFocus() == app.edit => {
                // The first one is chosen already, so go to the next at once.
                app.focus_list();
                ui::SendMessageW(app.list, ui::WM_KEYDOWN, message.wParam, message.lParam);
                true
            }
            input::VK_UP if input::GetFocus() == app.list && app.selected_index() <= 0 => {
                input::SetFocus(app.edit);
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
            if let Err(error) = app.refresh_query() {
                let text = wide(&error);
                let title = wide("Launcher");
                app.activating = true;
                ui::MessageBoxW(
                    app.hwnd,
                    text.as_ptr(),
                    title.as_ptr(),
                    ui::MB_OK | ui::MB_ICONERROR,
                );
                app.activating = false;
            }
            0
        }
        ui::WM_NOTIFY => {
            let header = &*(lparam as *const controls::NMHDR);
            if header.hwndFrom == app.list && header.code == controls::LVN_ITEMACTIVATE {
                let activated = &*(lparam as *const controls::NMITEMACTIVATE);
                if activated.iItem >= 0 {
                    app.activate_index(activated.iItem as usize);
                }
            }
            if header.hwndFrom == app.list && header.code == controls::NM_CUSTOMDRAW {
                let draw = &*(lparam as *const controls::NMLVCUSTOMDRAW);
                return app.paint_item(draw) as isize;
            }
            let news = [
                controls::LVN_ITEMCHANGED,
                controls::NM_SETFOCUS,
                controls::NM_KILLFOCUS,
            ];
            if header.hwndFrom == app.list && news.contains(&header.code) {
                gdi::InvalidateRect(app.list, null(), 0);
                gdi::InvalidateRect(hwnd, null(), 0);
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
        ui::WM_SIZE => {
            app.layout();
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
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                ui::SWP_NOZORDER | ui::SWP_NOACTIVATE,
            );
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
                input::UnregisterHotKey(hwnd, HOTKEY_ID);
                app.hotkey_registered = false;
            }
            app.hwnd = null_mut();
            ui::PostQuitMessage(0);
            0
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
