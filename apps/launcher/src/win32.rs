#![allow(unsafe_code)]

use crate::config::Hotkey;
use crate::desktop_win32::WindowsDesktop;
use crate::icon::icon;
use crate::system::SystemActions;
use crate::{Activation, Config, Item, ItemKind, Launcher, RecentStore, SearchServiceAdapter};
use design_tokens::ui::{art, fonts, win32 as shared, Metrics, Rect, UiTheme};
use design_tokens::Rgb;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{copy_nonoverlapping, null, null_mut};
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::LibraryLoader as loader;
use windows_sys::Win32::System::Threading as threading;
use windows_sys::Win32::UI::Accessibility as accessibility;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::Shell as shell;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const HOTKEY_ID: i32 = 1;
const WM_SHOW: u32 = ui::WM_APP + 1;
const CLASS_NAME: &str = "LyfeOS.Launcher.Window";
const KINDS: [ItemKind; 14] = [
    ItemKind::WindowsApp,
    ItemKind::LyfeOsApp,
    ItemKind::File,
    ItemKind::Folder,
    ItemKind::Workspace,
    ItemKind::Jarvis,
    ItemKind::Calculator,
    ItemKind::Timer,
    ItemKind::Note,
    ItemKind::Screenshot,
    ItemKind::CalendarEvent,
    ItemKind::Alarm,
    ItemKind::Window,
    ItemKind::Sound,
];

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn colorref(color: Rgb) -> u32 {
    color.r as u32 | ((color.g as u32) << 8) | ((color.b as u32) << 16)
}

#[derive(Clone, Copy)]
struct Colors {
    surface: u32,
    text: u32,
    muted: u32,
    accent: u32,
}

impl Colors {
    fn current() -> Self {
        unsafe {
            let mut contrast: accessibility::HIGHCONTRASTW = zeroed();
            contrast.cbSize = size_of::<accessibility::HIGHCONTRASTW>() as u32;
            let changed = ui::SystemParametersInfoW(
                ui::SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                &mut contrast as *mut _ as *mut c_void,
                0,
            );
            if changed != 0 && contrast.dwFlags & accessibility::HCF_HIGHCONTRASTON != 0 {
                return Self {
                    surface: gdi::GetSysColor(gdi::COLOR_WINDOW),
                    text: gdi::GetSysColor(gdi::COLOR_WINDOWTEXT),
                    muted: gdi::GetSysColor(gdi::COLOR_GRAYTEXT),
                    accent: gdi::GetSysColor(gdi::COLOR_WINDOWTEXT),
                };
            }
            // Follow the Windows app mode like Media does; dark is the
            // LyfeOS default when the setting cannot be read.
            let theme = if apps_use_light_theme() {
                UiTheme::light()
            } else {
                UiTheme::dark()
            };
            Self {
                surface: colorref(theme.background),
                text: colorref(theme.text),
                muted: colorref(theme.text_muted),
                accent: colorref(theme.accent),
            }
        }
    }

    fn high_contrast() -> bool {
        unsafe {
            let mut contrast: accessibility::HIGHCONTRASTW = zeroed();
            contrast.cbSize = size_of::<accessibility::HIGHCONTRASTW>() as u32;
            ui::SystemParametersInfoW(
                ui::SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                &mut contrast as *mut _ as *mut c_void,
                0,
            ) != 0
                && contrast.dwFlags & accessibility::HCF_HIGHCONTRASTON != 0
        }
    }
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
        let window_class = ui::WNDCLASSEXW {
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
            ui::WS_POPUP | ui::WS_BORDER | ui::WS_CLIPCHILDREN,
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

        let colors = Colors::current();
        let brush = gdi::CreateSolidBrush(colors.surface);
        let (font, title_font) = create_fonts(96);
        let mut app = Box::new(App {
            hwnd,
            instance,
            launcher,
            hotkey,
            edit: null_mut(),
            list: null_mut(),
            title: null_mut(),
            footer: null_mut(),
            nothing: null_mut(),
            cat: Rect::default(),
            art: shared::ArtPlayer::default(),
            items: Vec::new(),
            mode: None,
            previous: null_mut(),
            visible: false,
            activating: false,
            hiding: false,
            suppress_change: false,
            hotkey_registered: false,
            large_icons: 0,
            small_icons: 0,
            brush,
            font,
            title_font,
            colors,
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
}

struct App {
    hwnd: foundation::HWND,
    instance: foundation::HINSTANCE,
    launcher: Launcher<SearchServiceAdapter>,
    hotkey: Hotkey,
    edit: foundation::HWND,
    list: foundation::HWND,
    title: foundation::HWND,
    footer: foundation::HWND,
    /// Shown with a cat in an empty box in place of an empty list.
    nothing: foundation::HWND,
    cat: Rect,
    art: shared::ArtPlayer,
    items: Vec<Item>,
    mode: Option<ViewMode>,
    previous: foundation::HWND,
    visible: bool,
    activating: bool,
    hiding: bool,
    suppress_change: bool,
    hotkey_registered: bool,
    large_icons: isize,
    small_icons: isize,
    brush: gdi::HBRUSH,
    font: gdi::HFONT,
    title_font: gdi::HFONT,
    colors: Colors,
    dpi: u32,
}

impl App {
    fn initialize(&mut self) -> Result<(), String> {
        unsafe {
            self.large_icons = create_image_list(32)?;
            self.small_icons = create_image_list(16)?;
            self.title = self.create_child("STATIC", "Launcher", ui::WS_CHILD | ui::WS_VISIBLE, 0);
            self.edit = self.create_child(
                "EDIT",
                "",
                ui::WS_CHILD
                    | ui::WS_VISIBLE
                    | ui::WS_TABSTOP
                    | ui::WS_BORDER
                    | ui::ES_AUTOHSCROLL as u32
                    | ui::ES_NOHIDESEL as u32,
                ui::WS_EX_CLIENTEDGE,
            );
            self.footer = self.create_child(
                "STATIC",
                "Enter open   Esc hide   Tab switch   Ctrl+Q quit",
                ui::WS_CHILD | ui::WS_VISIBLE,
                0,
            );
            self.nothing = self.create_child("STATIC", "Nothing found.", ui::WS_CHILD, 0);
            if [self.title, self.edit, self.footer, self.nothing]
                .iter()
                .any(|child| child.is_null())
            {
                return Err(format!(
                    "could not create launcher controls: {}",
                    std::io::Error::last_os_error()
                ));
            }
            ui::SendMessageW(self.title, ui::WM_SETFONT, self.title_font as usize, 1);
            ui::SendMessageW(self.edit, ui::WM_SETFONT, self.font as usize, 1);
            ui::SendMessageW(self.footer, ui::WM_SETFONT, self.font as usize, 1);
            ui::SendMessageW(self.nothing, ui::WM_SETFONT, self.font as usize, 1);
            let cue = wide("Search apps, open windows, files, or type “mute Discord”");
            ui::SendMessageW(
                self.edit,
                controls::EM_SETCUEBANNER,
                1,
                cue.as_ptr() as isize,
            );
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
                ViewMode::Results => controls::LVS_REPORT | controls::LVS_NOSORTHEADER,
            };
            let class = wide("SysListView32");
            let title = wide("Results");
            self.list = ui::CreateWindowExW(
                ui::WS_EX_CLIENTEDGE,
                class.as_ptr(),
                title.as_ptr(),
                ui::WS_CHILD
                    | ui::WS_VISIBLE
                    | ui::WS_TABSTOP
                    | ui::WS_BORDER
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
            let empty = wide("");
            if Colors::high_contrast() {
                controls::SetWindowTheme(self.list, null(), null());
            } else {
                controls::SetWindowTheme(self.list, empty.as_ptr(), empty.as_ptr());
            }
            ui::SendMessageW(self.list, ui::WM_SETFONT, self.font as usize, 1);
            ui::SendMessageW(
                self.list,
                controls::LVM_SETIMAGELIST,
                controls::LVSIL_NORMAL as usize,
                self.large_icons,
            );
            ui::SendMessageW(
                self.list,
                controls::LVM_SETIMAGELIST,
                controls::LVSIL_SMALL as usize,
                self.small_icons,
            );
            ui::SendMessageW(
                self.list,
                controls::LVM_SETEXTENDEDLISTVIEWSTYLE,
                0,
                (controls::LVS_EX_FULLROWSELECT | controls::LVS_EX_DOUBLEBUFFER) as isize,
            );
            if mode == ViewMode::Results {
                self.insert_column(0, "Name", 240);
                self.insert_column(1, "Type and location", 420);
            }
            self.apply_list_colors();
            self.layout();
            Ok(())
        }
    }

    unsafe fn insert_column(&self, index: i32, text: &str, width: i32) {
        let text = wide(text);
        let scale = self.scale();
        let mut column = controls::LVCOLUMNW {
            mask: controls::LVCF_TEXT | controls::LVCF_WIDTH,
            cx: (width as f32 * scale) as i32,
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
        let mode = if query.trim().is_empty() {
            ViewMode::Grid
        } else {
            ViewMode::Results
        };
        self.items = self.launcher.query(&query);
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
                    mask: controls::LVIF_TEXT | controls::LVIF_IMAGE | controls::LVIF_PARAM,
                    iItem: index as i32,
                    pszText: title.as_ptr() as *mut u16,
                    iImage: kind_index(item.kind),
                    lParam: index as isize + 1,
                    ..zeroed()
                };
                ui::SendMessageW(
                    self.list,
                    controls::LVM_INSERTITEMW,
                    0,
                    &mut entry as *mut _ as isize,
                );
                if self.mode == Some(ViewMode::Results) {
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
            let (list, nothing) = if self.items.is_empty() {
                (ui::SW_HIDE, ui::SW_SHOWNA)
            } else {
                (ui::SW_SHOWNA, ui::SW_HIDE)
            };
            ui::ShowWindow(self.list, list);
            let already = ui::ShowWindow(self.nothing, nothing) != 0;
            if self.items.is_empty() && !already {
                self.art.play(self.hwnd);
            }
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

    /// In high contrast this window uses the user's own colours: no cat.
    fn art_area(&self, theme: UiTheme) -> Option<Rect> {
        (self.items.is_empty() && theme.name != "high-contrast").then_some(self.cat)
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

    fn layout(&mut self) {
        unsafe {
            let mut client: foundation::RECT = zeroed();
            ui::GetClientRect(self.hwnd, &mut client);
            let scale = self.scale();
            let margin = (20.0 * scale) as i32;
            let width = (client.right - client.left - 2 * margin).max(1);
            let title_height = (34.0 * scale) as i32;
            let search_height = (36.0 * scale) as i32;
            let footer_height = (24.0 * scale) as i32;
            let gap = (8.0 * scale) as i32;
            let search_y = margin + title_height + gap;
            let list_y = search_y + search_height + gap;
            let list_height = (client.bottom - list_y - margin - footer_height).max(1);
            ui::MoveWindow(self.title, margin, margin, width, title_height, 1);
            ui::MoveWindow(self.edit, margin, search_y, width, search_height, 1);
            if !self.list.is_null() {
                ui::MoveWindow(self.list, margin, list_y, width, list_height, 1);
            }
            ui::MoveWindow(self.nothing, margin, list_y, width, footer_height, 1);
            self.cat = Rect {
                left: margin,
                top: list_y + footer_height + gap,
                right: margin + width,
                bottom: list_y + list_height - gap,
            };
            ui::MoveWindow(
                self.footer,
                margin,
                client.bottom - margin - footer_height,
                width,
                footer_height,
                1,
            );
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
        unsafe {
            let (font, title_font) = create_fonts(self.dpi);
            let old_font = self.font;
            let old_title = self.title_font;
            self.font = font;
            self.title_font = title_font;
            for child in [self.title, self.edit, self.footer, self.nothing, self.list] {
                if !child.is_null() {
                    let selected = if child == self.title {
                        title_font
                    } else {
                        font
                    };
                    ui::SendMessageW(child, ui::WM_SETFONT, selected as usize, 1);
                }
            }
            gdi::DeleteObject(old_font);
            gdi::DeleteObject(old_title);
        }
    }

    fn update_colors(&mut self) {
        unsafe {
            self.colors = Colors::current();
            let old = self.brush;
            self.brush = gdi::CreateSolidBrush(self.colors.surface);
            gdi::DeleteObject(old);
            self.apply_list_colors();
            let empty = wide("");
            if Colors::high_contrast() {
                controls::SetWindowTheme(self.edit, null(), null());
            } else {
                controls::SetWindowTheme(self.edit, empty.as_ptr(), empty.as_ptr());
            }
            for child in [
                self.hwnd,
                self.title,
                self.edit,
                self.footer,
                self.nothing,
                self.list,
            ] {
                if !child.is_null() {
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
            for (message, color) in [
                (controls::LVM_SETBKCOLOR, self.colors.surface),
                (controls::LVM_SETTEXTBKCOLOR, self.colors.surface),
                (controls::LVM_SETTEXTCOLOR, self.colors.text),
            ] {
                ui::SendMessageW(self.list, message, 0, color as isize);
            }
        }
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
            if self.large_icons != 0 {
                controls::ImageList_Destroy(self.large_icons);
            }
            if self.small_icons != 0 {
                controls::ImageList_Destroy(self.small_icons);
            }
            gdi::DeleteObject(self.brush);
            gdi::DeleteObject(self.font);
            gdi::DeleteObject(self.title_font);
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

/// Reads `AppsUseLightTheme` (per-user, read-only). Missing means dark.
fn apps_use_light_theme() -> bool {
    use windows_sys::Win32::System::Registry as registry;
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let name = wide("AppsUseLightTheme");
    let mut value = 0_u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        registry::RegGetValueW(
            registry::HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            registry::RRF_RT_REG_DWORD,
            null_mut(),
            &mut value as *mut u32 as *mut c_void,
            &mut size,
        )
    };
    status == foundation::ERROR_SUCCESS && value != 0
}

fn create_fonts(dpi: u32) -> (gdi::HFONT, gdi::HFONT) {
    unsafe {
        let metrics = Metrics::standard();
        let face = wide(fonts::UI);
        let normal = gdi::CreateFontW(
            -Metrics::scale(metrics.font_body + 2, dpi),
            0,
            0,
            0,
            gdi::FW_NORMAL as i32,
            0,
            0,
            0,
            gdi::DEFAULT_CHARSET as u32,
            gdi::OUT_DEFAULT_PRECIS as u32,
            gdi::CLIP_DEFAULT_PRECIS as u32,
            gdi::CLEARTYPE_QUALITY as u32,
            (gdi::DEFAULT_PITCH | gdi::FF_DONTCARE) as u32,
            face.as_ptr(),
        );
        let title = gdi::CreateFontW(
            -Metrics::scale(metrics.font_title, dpi),
            0,
            0,
            0,
            gdi::FW_SEMIBOLD as i32,
            0,
            0,
            0,
            gdi::DEFAULT_CHARSET as u32,
            gdi::OUT_DEFAULT_PRECIS as u32,
            gdi::CLIP_DEFAULT_PRECIS as u32,
            gdi::CLEARTYPE_QUALITY as u32,
            (gdi::DEFAULT_PITCH | gdi::FF_DONTCARE) as u32,
            face.as_ptr(),
        );
        (normal, title)
    }
}

fn create_image_list(size: i32) -> Result<isize, String> {
    unsafe {
        let list =
            controls::ImageList_Create(size, size, controls::ILC_COLOR32, KINDS.len() as i32, 1);
        if list == 0 {
            return Err(format!(
                "could not create the icon image list: {}",
                std::io::Error::last_os_error()
            ));
        }
        for kind in KINDS {
            let bitmap = icon(kind, size as u32);
            let dc = gdi::GetDC(null_mut());
            let mut info: gdi::BITMAPINFO = zeroed();
            info.bmiHeader = gdi::BITMAPINFOHEADER {
                biSize: size_of::<gdi::BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: gdi::BI_RGB,
                biSizeImage: bitmap.pixels.len() as u32,
                ..zeroed()
            };
            let mut bits: *mut c_void = null_mut();
            let handle =
                gdi::CreateDIBSection(dc, &info, gdi::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if handle.is_null() || bits.is_null() {
                gdi::ReleaseDC(null_mut(), dc);
                controls::ImageList_Destroy(list);
                return Err(format!(
                    "could not create an original icon: {}",
                    std::io::Error::last_os_error()
                ));
            }
            copy_nonoverlapping(bitmap.pixels.as_ptr(), bits as *mut u8, bitmap.pixels.len());
            let added = controls::ImageList_Add(list, handle, null_mut());
            gdi::DeleteObject(handle);
            gdi::ReleaseDC(null_mut(), dc);
            if added < 0 {
                controls::ImageList_Destroy(list);
                return Err("could not add an original icon to the image list".to_string());
            }
        }
        Ok(list)
    }
}

fn kind_index(kind: ItemKind) -> i32 {
    KINDS
        .iter()
        .position(|candidate| *candidate == kind)
        .unwrap_or(0) as i32
}

fn pretranslate(app: &mut App, message: &ui::MSG) -> bool {
    unsafe {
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
                app.focus_list();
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
        ui::WM_TIMER if wparam == shared::ArtPlayer::TIMER => {
            let theme = shared::system_theme();
            let area = app.art_area(theme).filter(|_| app.visible);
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
            let child = lparam as foundation::HWND;
            let color = if child == app.title {
                app.colors.accent
            } else if child == app.footer || child == app.nothing {
                app.colors.muted
            } else {
                app.colors.text
            };
            gdi::SetTextColor(dc, color);
            gdi::SetBkColor(dc, app.colors.surface);
            app.brush as isize
        }
        ui::WM_PAINT => {
            let mut paint: gdi::PAINTSTRUCT = zeroed();
            let dc = gdi::BeginPaint(hwnd, &mut paint);
            let mut client: foundation::RECT = zeroed();
            ui::GetClientRect(hwnd, &mut client);
            gdi::FillRect(dc, &client, app.brush);
            let theme = shared::system_theme();
            if let Some(area) = app.art_area(theme) {
                let (step, behind) = (app.art.step(), theme.background);
                shared::draw_art(dc, area, &art::CAT, step, theme, behind, app.dpi);
            }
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
