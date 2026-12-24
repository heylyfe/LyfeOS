#![allow(unsafe_code)]

mod backend;
mod clipboard;
mod dialogs;
mod dib;
mod library;
mod system_media;

pub use backend::WindowsMediaBackend;

use crate::{
    cards, default_install_root, FileSubtitles, LibraryBrowse, LibraryRow, MediaError, MediaKind,
    MediaSession, MediaSettings, PlaybackStatus, PositionStore, ProcessAppLauncher,
    PureRustImageOps, Result, Theme,
};
use design_tokens::ui::win32::{draw_art, window_icons, ArtPlayer};
use design_tokens::ui::{art, colorref, fonts, IconKind, Metrics};
use dib::Dib;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use system_media::{SystemMedia, SystemMediaCommand, SystemMediaInfo};
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    COLORREF, ERROR_SUCCESS, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, ExcludeClipRect,
    FillRect, IntersectClipRect, InvalidateRect, SelectObject, SetBkColor, SetBkMode,
    SetStretchBltMode, SetTextColor, StretchDIBits, UpdateWindow, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER, DT_VCENTER,
    DT_WORDBREAK, FF_DONTCARE, FW_NORMAL, HALFTONE, HBRUSH, HDC, HFONT, HGDIOBJ,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_NONETWORKBUTTON, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, RegisterHotKey, ReleaseCapture, SetCapture, UnregisterHotKey, MOD_NOREPEAT,
    VK_ADD, VK_CONTROL, VK_DOWN, VK_F2, VK_F5, VK_LEFT, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
    VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_RIGHT, VK_SHIFT, VK_SPACE,
    VK_SUBTRACT, VK_UP,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;

pub(crate) const WM_MEDIA_EVENT: u32 = WM_APP + 1;
pub(crate) const WM_SMTC_EVENT: u32 = WM_APP + 2;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 250;
const FRAME_TIMER_ID: usize = 2;
const SLEEP_TIMER_ID: usize = 3;
const POSITION_FLUSH_TICKS: u8 = 20;
const HOTKEY_PLAY: i32 = 1;
const HOTKEY_NEXT: i32 = 2;
const ID_OPEN: usize = 1001;
const ID_PREVIOUS: usize = 1002;
const ID_NEXT: usize = 1003;
const ID_PLAY: usize = 1004;
const ID_COPY: usize = 1005;
const ID_ROTATE_LEFT: usize = 1006;
const ID_ROTATE_RIGHT: usize = 1007;
const ID_ZOOM_IN: usize = 1008;
const ID_ZOOM_OUT: usize = 1009;
const ID_FIT: usize = 1010;
const ID_ACTUAL: usize = 1011;
const ID_DETAILS: usize = 1012;
const ID_MUTE: usize = 1013;
const ID_EXIT: usize = 1014;
const ID_SEEK_BACK: usize = 1015;
const ID_SEEK_FORWARD: usize = 1016;
const ID_VOLUME_DOWN: usize = 1017;
const ID_VOLUME_UP: usize = 1018;
const ID_ADD_PLAYLIST: usize = 1019;
const ID_ADD_QUEUE: usize = 1020;
const ID_SHUFFLE: usize = 1021;
const ID_REPEAT: usize = 1022;
const ID_CLEAR_QUEUE: usize = 1023;
const ID_SLIDESHOW: usize = 1024;
const ID_MINI: usize = 1025;
const ID_RATE_DOWN: usize = 1026;
const ID_RATE_UP: usize = 1027;
const ID_SUBTITLE_TOGGLE: usize = 1028;
const ID_SUBTITLE_OPEN: usize = 1029;
const ID_SUBTITLE_SIZE_DOWN: usize = 1030;
const ID_SUBTITLE_SIZE_UP: usize = 1031;
const ID_SUBTITLE_DELAY_DOWN: usize = 1032;
const ID_SUBTITLE_DELAY_UP: usize = 1033;
const ID_CROP_VIEW: usize = 1034;
const ID_SAVE_AS: usize = 1035;
const ID_OPEN_SKETCH: usize = 1036;
const ID_RESIZE_HALF: usize = 1037;
const ID_RESIZE_DOUBLE: usize = 1038;
const ID_RESIZE_HD: usize = 1039;
const ID_LIBRARY_ADD: usize = 1040;
const ID_LIBRARY_SHOW: usize = 1041;
const ID_LIBRARY_ALL: usize = 1042;
const ID_LIBRARY_ARTISTS: usize = 1043;
const ID_LIBRARY_ALBUMS: usize = 1044;
const ID_LIBRARY_BACK: usize = 1045;
const ID_LIBRARY_OPEN: usize = 1046;
const ID_LIBRARY_QUEUE_NEXT: usize = 1047;
const ID_LIBRARY_LIST: usize = 1048;
const ID_LIBRARY_SEARCH: usize = 1049;
const ID_SUBTITLE_WINDOW: usize = 1050;
const ID_FRAME_BACK: usize = 1051;
const ID_FRAME_NEXT: usize = 1052;
const ID_SECTION: usize = 1053;
const ID_SLEEP: usize = 1054;
const ID_WORD: usize = 1055;
const ID_WORD_FIRST: usize = 1100;
const SS_CENTER_STYLE: WINDOW_STYLE = WINDOW_STYLE(0x0001);

pub fn run(initial_path: Option<PathBuf>) -> Result<()> {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module =
            GetModuleHandleW(PCWSTR::null()).map_err(|error| os("module handle", error))?;
        let instance = HINSTANCE(module.0);
        let class_name = wide_null("LyfeOS.Media.Window");
        let cursor = LoadCursorW(None, IDC_ARROW).map_err(|error| os("cursor", error))?;
        // Media keeps the old class struct, so Windows shrinks the big logo for the title bar.
        let class = WNDCLASSW {
            hIcon: HICON(window_icons(IconKind::Media).0),
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: cursor,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..WNDCLASSW::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(os(
                "window class registration",
                windows::core::Error::from_thread(),
            ));
        }
        let title = wide_null("Media");
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            100,
            100,
            1100,
            750,
            None,
            None,
            Some(instance),
            None,
        )
        .map_err(|error| os("main window creation", error))?;
        let scale = dpi_scale(hwnd);
        MoveWindow(
            hwnd,
            100,
            100,
            scaled(1100, scale),
            scaled(750, scale),
            true,
        )
        .map_err(|error| os("main window sizing", error))?;
        let video_class = wide_null("Static");
        let empty = wide_null("");
        let video = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(video_class.as_ptr()),
            PCWSTR(empty.as_ptr()),
            WS_CHILD,
            0,
            0,
            1,
            1,
            Some(hwnd),
            None,
            Some(instance),
            None,
        )
        .map_err(|error| os("video window creation", error))?;
        let menu = create_menu(hwnd)?;
        DragAcceptFiles(hwnd, true);
        let theme = system_theme();
        let backend = WindowsMediaBackend::new(hwnd, video, theme)?;
        let (positions, position_warning) = PositionStore::load_default();
        let (settings, settings_warning) = MediaSettings::load_default();
        let subtitle_size = settings.subtitles().size_px;
        let mut session = MediaSession::with_state(backend, positions, settings);
        session.set_autoplay_animations(animations_enabled());
        let status_window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(video_class.as_ptr()),
            PCWSTR(empty.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            1,
            1,
            Some(hwnd),
            None,
            Some(instance),
            None,
        )
        .map_err(|error| os("status window creation", error))?;
        let font = create_font(scaled(Metrics::standard().font_body, dpi_scale(hwnd)))
            .ok_or_else(|| MediaError::new("could not create the shared UI font"))?;
        let subtitle_font_size = scaled(subtitle_size as i32, dpi_scale(hwnd));
        let subtitle_font = create_font(subtitle_font_size)
            .ok_or_else(|| MediaError::new("could not create the subtitle font"))?;
        let library_search = create_child(
            hwnd,
            instance,
            "Edit",
            "",
            WS_CHILD | WS_TABSTOP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            WINDOW_EX_STYLE(0),
            ID_LIBRARY_SEARCH,
        )?;
        let library_list = create_child(
            hwnd,
            instance,
            "ListBox",
            "",
            WS_CHILD
                | WS_TABSTOP
                | WS_VSCROLL
                | WS_BORDER
                | WINDOW_STYLE(
                    (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT)
                        as u32,
                ),
            WS_EX_CLIENTEDGE,
            ID_LIBRARY_LIST,
        )?;
        let subtitle_window = create_child(
            hwnd,
            instance,
            "Static",
            "",
            WS_CHILD | SS_CENTER_STYLE,
            WINDOW_EX_STYLE(0),
            ID_SUBTITLE_WINDOW,
        )?;
        for control in [status_window, library_search, library_list] {
            set_font(control, font);
        }
        set_font(subtitle_window, subtitle_font);
        let status_brush = Brush(CreateSolidBrush(COLORREF(colorref(theme.surface))));
        let input_brush = Brush(CreateSolidBrush(COLORREF(colorref(theme.surface_raised))));
        let icon = Dib::from_rgba(64, 64, &IconKind::Media.rgba(64), theme)?;
        let host = Box::new(Host {
            hwnd,
            art: ArtPlayer::default(),
            video,
            status_window,
            status_brush,
            input_brush,
            library_list,
            library_search,
            library_mode: false,
            library_browse: LibraryBrowse::All,
            library_filter: None,
            library_rows: Vec::new(),
            library_cover: None,
            library_warning_count: 0,
            subtitle_window,
            font,
            subtitle_font,
            subtitle_font_size,
            mini_player: false,
            normal_window: None,
            menu,
            session,
            theme,
            dib: None,
            icon,
            drag: None,
            status: None,
            notices: position_warning
                .into_iter()
                .chain(settings_warning)
                .collect(),
            timer_active: false,
            sleep_at: None,
            frame_timer: None,
            global_keys_registered: false,
            system_media: None,
            system_media_info: None,
            position_ticks: 0,
        });
        let host = Box::into_raw(host);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, host as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
        let host_ref = &mut *host;
        host_ref.resize();
        if let Some(path) = initial_path {
            host_ref.open_path(&path);
        } else {
            host_ref.open_dialog();
        }
        // The window can be closed while it asks for a file.
        let result = if IsWindow(Some(hwnd)).as_bool() {
            host_ref.initialize_media_integration();
            message_loop()
        } else {
            Ok(())
        };
        // Not in WM_NCDESTROY: that can arrive inside a dialog that one of the
        // host's own methods opened, and that method still has to finish.
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(host));
        result
    }
}

fn message_loop() -> Result<()> {
    let mut message = MSG::default();
    unsafe {
        loop {
            let result = GetMessageW(&mut message, None, 0, 0);
            if result.0 == -1 {
                return Err(os("message loop", windows::core::Error::from_thread()));
            }
            if result.0 == 0 {
                return Ok(());
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

struct Host {
    hwnd: HWND,
    art: ArtPlayer,
    video: HWND,
    status_window: HWND,
    status_brush: Brush,
    input_brush: Brush,
    library_list: HWND,
    library_search: HWND,
    library_mode: bool,
    library_browse: LibraryBrowse,
    library_filter: Option<String>,
    library_rows: Vec<LibraryRow>,
    library_cover: Option<Dib>,
    library_warning_count: usize,
    subtitle_window: HWND,
    font: HFONT,
    subtitle_font: HFONT,
    subtitle_font_size: i32,
    mini_player: bool,
    normal_window: Option<RECT>,
    menu: HMENU,
    session: MediaSession<WindowsMediaBackend>,
    theme: Theme,
    dib: Option<Dib>,
    icon: Dib,
    drag: Option<(i32, i32)>,
    status: Option<String>,
    notices: Vec<String>,
    timer_active: bool,
    /// When playback pauses by itself.
    sleep_at: Option<Instant>,
    frame_timer: Option<Duration>,
    global_keys_registered: bool,
    system_media: Option<SystemMedia>,
    system_media_info: Option<SystemMediaInfo>,
    position_ticks: u8,
}

impl Host {
    fn open_dialog(&mut self) {
        match self.choose_file("Open local media") {
            Ok(Some(path)) => self.open_path(&path),
            Ok(None) => {}
            Err(error) => self.finish(Err(error), false),
        }
    }

    fn add_dialog(&mut self, queued: bool) {
        let title = if queued {
            "Add to queue"
        } else {
            "Add to playlist"
        };
        match self.choose_file(title) {
            Ok(Some(path)) => self.add_path(&path, queued),
            Ok(None) => {}
            Err(error) => self.finish(Err(error), false),
        }
    }

    fn choose_file(&self, title: &str) -> Result<Option<PathBuf>> {
        use std::os::windows::ffi::OsStringExt;

        let filter = wide_null(
            "Supported media\0*.png;*.jpg;*.jpeg;*.webp;*.gif;*.bmp;*.mp3;*.wav;*.m4a;*.aac;*.wma;*.flac;*.ogg;*.opus;*.mp4;*.m4v;*.mov;*.wmv;*.avi;*.mkv;*.webm;*.mpeg;*.mpg\0All files\0*.*\0\0",
        );
        let mut file = vec![0_u16; 32_768];
        let title = wide_null(title);
        let mut dialog = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.hwnd,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(file.as_mut_ptr()),
            nMaxFile: file.len() as u32,
            lpstrTitle: PCWSTR(title.as_ptr()),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_NONETWORKBUTTON,
            ..OPENFILENAMEW::default()
        };
        if unsafe { GetOpenFileNameW(&mut dialog) }.as_bool() {
            let length = file
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(file.len());
            return Ok(Some(PathBuf::from(std::ffi::OsString::from_wide(
                &file[..length],
            ))));
        }
        let error = unsafe { CommDlgExtendedError() }.0;
        if error == 0 {
            Ok(None)
        } else {
            Err(MediaError::new(format!(
                "open dialog failed with error {error}"
            )))
        }
    }

    fn open_path(&mut self, path: &Path) {
        let (width, height) = self.surface_size();
        let result = self.session.open(path, width, height);
        if result.is_ok() {
            self.library_mode = false;
            self.session.autoload_subtitles(&FileSubtitles);
        }
        self.finish_with_save(result, true);
    }

    fn add_path(&mut self, path: &Path, queued: bool) {
        let result = self.session.add_path(path, queued);
        self.finish(result, false);
    }

    fn step(&mut self, delta: i32) {
        let (width, height) = self.surface_size();
        let result = self.session.step(delta, width, height);
        if result.is_ok() {
            self.session.autoload_subtitles(&FileSubtitles);
        }
        self.finish_with_save(result, true);
    }

    fn step_images(&mut self) {
        let (width, height) = self.surface_size();
        let result = self.session.step_images(width, height);
        if result.is_err() {
            let _ = self.session.set_slideshow(false);
        }
        self.finish_with_save(result, true);
    }

    fn close(&mut self) {
        let result = self.session.flush_state();
        if result.is_ok() {
            self.unregister_global_keys();
            let _ = unsafe { DestroyWindow(self.hwnd) };
        } else {
            self.finish(result, false);
        }
    }

    fn initialize_media_integration(&mut self) {
        match SystemMedia::new(self.hwnd) {
            Ok(system_media) => {
                self.system_media = Some(system_media);
                self.update_system_media();
            }
            Err(error) => {
                self.notices.push(format!(
                    "Windows system media integration is unavailable ({error}); using conflict-safe hotkey fallback"
                ));
                self.register_global_keys();
            }
        }
    }

    fn update_system_media(&mut self) {
        let Some(system_media) = &self.system_media else {
            return;
        };
        let current = self.session.current_item().cloned();
        let kind = current
            .as_ref()
            .map(|item| item.kind())
            .filter(|kind| *kind != MediaKind::Image);
        let playback = self
            .session
            .playback()
            .map(|playback| playback.status)
            .unwrap_or(PlaybackStatus::Idle);
        let mut info = SystemMediaInfo {
            kind,
            title: current
                .as_ref()
                .map(|item| item.name())
                .unwrap_or_else(|| "Media".to_string()),
            artist: String::new(),
            album: String::new(),
            playback,
        };
        if let Some(item) = current.filter(|item| item.kind() == MediaKind::Audio) {
            if let Some(track) = self
                .session
                .music()
                .tracks()
                .iter()
                .find(|track| track.path() == item.path())
            {
                info.title = track.title();
                info.artist = track.artist();
                info.album = track.album();
            }
        }
        if self.system_media_info.as_ref() == Some(&info) {
            return;
        }
        match system_media.update(&info) {
            Ok(()) => self.system_media_info = Some(info),
            Err(error) => {
                self.system_media_info = Some(info);
                if !self
                    .notices
                    .iter()
                    .any(|notice| notice.contains("SMTC update failed"))
                {
                    self.notices.push(format!(
                        "SMTC update failed: {error}; media keys may be unavailable"
                    ));
                }
            }
        }
    }

    fn system_media_command(&mut self, button: i32) {
        match system_media::command(button) {
            Some(SystemMediaCommand::Play)
                if self
                    .session
                    .playback()
                    .is_some_and(|playback| playback.status != PlaybackStatus::Playing) =>
            {
                self.command(ID_PLAY);
            }
            Some(SystemMediaCommand::Pause)
                if self
                    .session
                    .playback()
                    .is_some_and(|playback| playback.status == PlaybackStatus::Playing) =>
            {
                self.command(ID_PLAY);
            }
            Some(SystemMediaCommand::Next) => self.command(ID_NEXT),
            Some(SystemMediaCommand::Previous) => self.command(ID_PREVIOUS),
            _ => {}
        }
    }

    fn register_global_keys(&mut self) {
        let play = unsafe {
            RegisterHotKey(
                Some(self.hwnd),
                HOTKEY_PLAY,
                MOD_NOREPEAT,
                VK_MEDIA_PLAY_PAUSE.0 as u32,
            )
        };
        if play.is_err() {
            self.notices.push(
                "Global media keys are unavailable; another app may own play/pause or next. Media will not override either key."
                    .to_string(),
            );
            self.update_status();
            return;
        }
        let next = unsafe {
            RegisterHotKey(
                Some(self.hwnd),
                HOTKEY_NEXT,
                MOD_NOREPEAT,
                VK_MEDIA_NEXT_TRACK.0 as u32,
            )
        };
        if next.is_err() {
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), HOTKEY_PLAY) };
            self.notices.push(
                "Global media keys are unavailable; another app may own play/pause or next. Media will not override either key."
                    .to_string(),
            );
            self.update_status();
            return;
        }
        self.global_keys_registered = true;
    }

    fn unregister_global_keys(&mut self) {
        if self.global_keys_registered {
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), HOTKEY_PLAY) };
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), HOTKEY_NEXT) };
            self.global_keys_registered = false;
        }
    }

    fn command(&mut self, id: usize) {
        match id {
            ID_OPEN => self.open_dialog(),
            ID_EXIT => self.close(),
            ID_ADD_PLAYLIST => self.add_dialog(false),
            ID_ADD_QUEUE => self.add_dialog(true),
            ID_SHUFFLE => {
                let enabled = !self
                    .session
                    .library()
                    .is_some_and(|library| library.shuffled());
                let result = self.session.set_shuffle(enabled, random_seed());
                self.finish(result, false);
            }
            ID_REPEAT => {
                let result = self.session.cycle_repeat().map(|_| ());
                self.finish(result, false);
            }
            ID_CLEAR_QUEUE => {
                let result = self.session.clear_queue();
                self.finish(result, false);
            }
            ID_SLIDESHOW => {
                let enabled = !self.session.slideshow_enabled();
                let result = self.session.set_slideshow(enabled);
                self.finish(result, false);
            }
            ID_MINI => self.toggle_mini(),
            ID_SLEEP => self.next_sleep(),
            ID_RATE_DOWN => {
                let result = self.session.change_rate(-0.25);
                self.finish_with_save(result, false);
            }
            ID_RATE_UP => {
                let result = self.session.change_rate(0.25);
                self.finish_with_save(result, false);
            }
            ID_SUBTITLE_TOGGLE => {
                let enabled = !self.session.words_enabled();
                let result = self.session.set_subtitles_enabled(enabled);
                self.finish_with_save(result, false);
            }
            ID_WORD => self.save_word(),
            ID_SUBTITLE_OPEN => self.open_subtitle_dialog(),
            ID_SUBTITLE_SIZE_DOWN => {
                let result = self.session.change_subtitle_size(-2);
                self.finish_with_save(result, false);
            }
            ID_SUBTITLE_SIZE_UP => {
                let result = self.session.change_subtitle_size(2);
                self.finish_with_save(result, false);
            }
            ID_SUBTITLE_DELAY_DOWN => {
                let result = self.session.change_subtitle_delay(-500);
                self.finish_with_save(result, false);
            }
            ID_SUBTITLE_DELAY_UP => {
                let result = self.session.change_subtitle_delay(500);
                self.finish_with_save(result, false);
            }
            ID_LIBRARY_ADD => self.add_library_folder(),
            ID_LIBRARY_SHOW => self.show_library(),
            ID_LIBRARY_ALL => self.set_library_browse(LibraryBrowse::All),
            ID_LIBRARY_ARTISTS => self.set_library_browse(LibraryBrowse::Artists),
            ID_LIBRARY_ALBUMS => self.set_library_browse(LibraryBrowse::Albums),
            ID_LIBRARY_BACK => self.library_back(),
            ID_LIBRARY_OPEN => self.library_activate(),
            ID_LIBRARY_QUEUE_NEXT => self.queue_next_selected(),
            ID_CROP_VIEW => {
                let result = self.session.crop_to_view(&PureRustImageOps);
                self.finish(result, true);
            }
            ID_SAVE_AS => self.save_as(false),
            ID_OPEN_SKETCH => self.save_as(true),
            ID_RESIZE_HALF | ID_RESIZE_DOUBLE | ID_RESIZE_HD => self.resize_image(id),
            ID_PREVIOUS => self.step(-1),
            ID_NEXT => self.step(1),
            ID_PLAY => {
                let result = self.session.toggle_playback();
                self.finish_with_save(result, false);
            }
            ID_FRAME_BACK => self.step_frame(false),
            ID_FRAME_NEXT => self.step_frame(true),
            ID_SECTION => {
                let result = self.session.toggle_section();
                self.finish(result, false);
            }
            ID_SEEK_BACK => self.seek(-10.0),
            ID_SEEK_FORWARD => self.seek(10.0),
            ID_MUTE => {
                let result = self.session.toggle_mute();
                self.finish(result, false);
            }
            ID_VOLUME_DOWN => self.change_volume(-0.1),
            ID_VOLUME_UP => self.change_volume(0.1),
            ID_COPY => {
                let result = self.session.copy_current();
                self.finish(result, false);
            }
            ID_ROTATE_LEFT => {
                let result = self.session.rotate_counterclockwise();
                self.finish(result, true);
            }
            ID_ROTATE_RIGHT => {
                let result = self.session.rotate_clockwise();
                self.finish(result, true);
            }
            ID_ZOOM_IN => {
                let result = self.session.zoom_by(1.25);
                self.finish(result, false);
            }
            ID_ZOOM_OUT => {
                let result = self.session.zoom_by(0.8);
                self.finish(result, false);
            }
            ID_FIT => {
                let result = self.session.fit();
                self.finish(result, false);
            }
            ID_ACTUAL => {
                let result = self.session.actual_size();
                self.finish(result, false);
            }
            ID_DETAILS => self.show_details(),
            _ => {}
        }
    }

    fn save_as(&mut self, sketch: bool) {
        if self.session.image().is_none() {
            self.finish(
                Err(MediaError::new("quick edit requires a current image")),
                false,
            );
            return;
        }
        let Some(source) = self
            .session
            .current_item()
            .map(|item| item.path().to_path_buf())
        else {
            self.finish(Err(MediaError::new("no image is open")), false);
            return;
        };
        let destination = match dialogs::choose_png_save(self.hwnd, &source) {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(error) => {
                self.finish(Err(error), false);
                return;
            }
        };
        let result = if sketch {
            default_install_root().and_then(|root| {
                self.session.save_current_as_and_open_sketch(
                    &destination,
                    &root,
                    &PureRustImageOps,
                    &ProcessAppLauncher,
                )
            })
        } else {
            self.session
                .save_current_as(&destination, &PureRustImageOps)
        };
        self.finish(result.map(|_| ()), false);
    }

    fn resize_image(&mut self, id: usize) {
        let result = self
            .session
            .image()
            .map(|image| {
                let (width, height) = if self.session.view().rotation() % 2 == 0 {
                    (image.width(), image.height())
                } else {
                    (image.height(), image.width())
                };
                match id {
                    ID_RESIZE_HALF => (width.max(2) / 2, height.max(2) / 2),
                    ID_RESIZE_DOUBLE => (width.saturating_mul(2), height.saturating_mul(2)),
                    ID_RESIZE_HD => {
                        let height = (u64::from(height) * 1920)
                            .div_ceil(u64::from(width))
                            .min(u64::from(u32::MAX)) as u32;
                        (1920, height.max(1))
                    }
                    _ => (width, height),
                }
            })
            .ok_or_else(|| MediaError::new("the current item is not an image"))
            .and_then(|(width, height)| {
                self.session
                    .resize_current(width, height, &PureRustImageOps)
            });
        self.finish(result, true);
    }

    fn open_subtitle_dialog(&mut self) {
        match dialogs::choose_subtitle(self.hwnd) {
            Ok(Some(path)) => {
                let result = self.session.load_subtitle_file(&path, &FileSubtitles);
                self.finish_with_save(result, false);
            }
            Ok(None) => {}
            Err(error) => self.finish(Err(error), false),
        }
    }

    fn toggle_mini(&mut self) {
        let result = (|| -> Result<()> {
            unsafe {
                let mut current = RECT::default();
                GetWindowRect(self.hwnd, &mut current)
                    .map_err(|error| os("mini player window query", error))?;
                if self.mini_player {
                    let restored = self.normal_window.unwrap_or(current);
                    SetWindowPos(
                        self.hwnd,
                        Some(HWND_NOTOPMOST),
                        restored.left,
                        restored.top,
                        restored.right - restored.left,
                        restored.bottom - restored.top,
                        SWP_SHOWWINDOW,
                    )
                    .map_err(|error| os("restore from mini player", error))?;
                    self.normal_window = None;
                    self.mini_player = false;
                } else {
                    self.normal_window = Some(current);
                    SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOPMOST),
                        current.left,
                        current.top,
                        scaled(480, dpi_scale(self.hwnd)),
                        scaled(220, dpi_scale(self.hwnd)),
                        SWP_SHOWWINDOW,
                    )
                    .map_err(|error| os("enter mini player", error))?;
                    self.mini_player = true;
                    self.library_mode = false;
                }
            }
            Ok(())
        })();
        self.finish(result, false);
        self.resize();
    }

    fn step_frame(&mut self, forward: bool) {
        let result = self.session.step_frame(forward);
        self.finish(result, false);
        self.show_frame();
    }

    fn frame_tick(&mut self) {
        match self.session.frame_tick() {
            Ok(true) => self.show_frame(),
            Ok(false) => {}
            Err(error) => self.finish(Err(error), false),
        }
        self.update_timer();
    }

    /// Redraws only the picture: the next GIF frame has the size of the one before.
    fn show_frame(&mut self) {
        let Some(image) = self.session.image() else {
            return;
        };
        match Dib::from_image(&image.rotated(self.session.view().rotation()), self.theme) {
            Ok(dib) => self.dib = Some(dib),
            Err(error) => self.status = Some(error.to_string()),
        }
        self.invalidate();
    }

    fn seek(&mut self, seconds: f64) {
        let result = self.session.seek_by(seconds);
        self.finish_with_save(result, false);
    }

    fn change_volume(&mut self, delta: f64) {
        let result = self
            .session
            .playback()
            .map(|playback| playback.volume)
            .ok_or_else(|| MediaError::new("the current item is not audio or video"))
            .and_then(|volume| self.session.set_volume(volume + delta));
        self.finish_with_save(result, false);
    }

    fn key(&mut self, key: usize) {
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let control = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        match key {
            key if key == VK_LEFT.0 as usize && shift => self.seek(-10.0),
            key if key == VK_RIGHT.0 as usize && shift => self.seek(10.0),
            key if key == VK_LEFT.0 as usize && control => self.command(ID_FRAME_BACK),
            key if key == VK_RIGHT.0 as usize && control => self.command(ID_FRAME_NEXT),
            key if key == VK_LEFT.0 as usize => self.command(ID_PREVIOUS),
            key if key == VK_RIGHT.0 as usize => self.command(ID_NEXT),
            key if key == VK_SPACE.0 as usize => self.command(ID_PLAY),
            key if key == VK_F5.0 as usize => self.command(ID_SLIDESHOW),
            key if key == VK_F2.0 as usize => self.command(ID_MINI),
            key if key == b'Z' as usize => self.command(ID_SLEEP),
            key if key == b'W' as usize => self.command(ID_WORD),
            key if key == VK_OEM_COMMA.0 as usize => self.command(ID_RATE_DOWN),
            key if key == VK_OEM_PERIOD.0 as usize => self.command(ID_RATE_UP),
            key if control && key == b'L' as usize => self.command(ID_LIBRARY_SHOW),
            key if key == b'L' as usize => self.command(ID_SECTION),
            key if key == VK_UP.0 as usize => self.command(ID_VOLUME_UP),
            key if key == VK_DOWN.0 as usize => self.command(ID_VOLUME_DOWN),
            key if control && key == b'O' as usize => self.command(ID_OPEN),
            key if control && key == b'C' as usize => self.command(ID_COPY),
            key if key == b'I' as usize => self.command(ID_DETAILS),
            key if key == b'M' as usize => self.command(ID_MUTE),
            key if key == b'S' as usize => self.command(ID_SHUFFLE),
            key if key == b'T' as usize => self.command(ID_REPEAT),
            key if key == b'R' as usize && shift => self.command(ID_ROTATE_LEFT),
            key if key == b'R' as usize => self.command(ID_ROTATE_RIGHT),
            key if key == VK_OEM_PLUS.0 as usize || key == VK_ADD.0 as usize => {
                self.command(ID_ZOOM_IN)
            }
            key if key == VK_OEM_MINUS.0 as usize || key == VK_SUBTRACT.0 as usize => {
                self.command(ID_ZOOM_OUT)
            }
            key if key == b'0' as usize => self.command(ID_FIT),
            key if key == b'1' as usize => self.command(ID_ACTUAL),
            _ => {}
        }
    }

    fn wheel(&mut self, delta: i16) {
        let result = if delta > 0 {
            self.session.zoom_by(1.25)
        } else {
            self.session.zoom_by(0.8)
        };
        self.finish(result, false);
    }

    fn begin_drag(&mut self, x: i32, y: i32) {
        if self.session.image().is_some() {
            self.drag = Some((x, y));
            unsafe { SetCapture(self.hwnd) };
        }
    }

    fn drag_to(&mut self, x: i32, y: i32) {
        let Some((last_x, last_y)) = self.drag else {
            return;
        };
        self.drag = Some((x, y));
        let result = self
            .session
            .pan_by((x - last_x) as f64, (y - last_y) as f64);
        self.finish(result, false);
    }

    fn end_drag(&mut self) {
        self.drag = None;
        let _ = unsafe { ReleaseCapture() };
    }

    fn drop(&mut self, handle: HDROP) {
        use std::os::windows::ffi::OsStringExt;

        let handle = DropHandle(handle);
        let count = unsafe { DragQueryFileW(handle.0, u32::MAX, None) };
        let mut opened = false;
        for index in 0..count {
            let length = unsafe { DragQueryFileW(handle.0, index, None) } as usize;
            if length == 0 {
                continue;
            }
            let mut buffer = vec![0_u16; length + 1];
            unsafe { DragQueryFileW(handle.0, index, Some(&mut buffer)) };
            let path = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..length]));
            // The first one opens and the others wait in the queue.
            if opened {
                self.add_path(&path, true);
            } else {
                self.open_path(&path);
                opened = self.status.is_none();
            }
        }
    }

    fn media_event(&mut self, event: u32, generation: usize) {
        self.session.backend_mut().handle_event(event, generation);
        self.refresh_playback();
    }

    fn refresh_playback(&mut self) {
        let result = self.session.refresh_playback();
        self.finish(result, false);
        let (width, height) = self.surface_size();
        match self.session.advance_after_end(width, height) {
            Ok(true) => {
                self.session.autoload_subtitles(&FileSubtitles);
                self.finish_with_save(Ok(()), true);
            }
            Ok(false) => {}
            Err(error) => self.finish(Err(error), false),
        }
    }

    fn timer_tick(&mut self) {
        if self
            .session
            .slideshow_tick(std::time::Duration::from_millis(u64::from(TIMER_MS)))
        {
            self.step_images();
            return;
        }
        self.refresh_playback();
        if self
            .session
            .playback()
            .is_some_and(|playback| playback.status == PlaybackStatus::Playing)
        {
            self.position_ticks += 1;
            if self.position_ticks >= POSITION_FLUSH_TICKS {
                self.position_ticks = 0;
                let result = self.session.flush_state();
                if result.is_err() {
                    self.finish(result, false);
                }
            }
        } else {
            self.position_ticks = 0;
        }
    }

    fn size(&mut self, mode: u32) {
        // Music plays on; a video nobody can see waits.
        let video = self
            .session
            .current_item()
            .is_some_and(|item| item.kind() == MediaKind::Video);
        if mode == SIZE_MINIMIZED
            && video
            && self
                .session
                .playback()
                .is_some_and(|playback| playback.status == PlaybackStatus::Playing)
        {
            let result = self.session.toggle_playback();
            self.finish_with_save(result, false);
        }
        self.resize();
    }

    fn dpi_changed(&mut self, lparam: LPARAM) {
        let rectangle = unsafe { &*(lparam.0 as *const RECT) };
        let _ = unsafe {
            MoveWindow(
                self.hwnd,
                rectangle.left,
                rectangle.top,
                rectangle.right - rectangle.left,
                rectangle.bottom - rectangle.top,
                true,
            )
        };
        self.refresh_ui_font();
        self.resize();
    }

    fn refresh_ui_font(&mut self) {
        let size = scaled(Metrics::standard().font_body, dpi_scale(self.hwnd));
        if let Some(font) = create_font(size) {
            for control in [self.status_window, self.library_search, self.library_list] {
                set_font(control, font);
            }
            let previous = std::mem::replace(&mut self.font, font);
            let _ = unsafe { DeleteObject(HGDIOBJ(previous.0)) };
        }
    }

    fn resize(&mut self) {
        let (width, height) = client_size(self.hwnd);
        let surface_height = (height - self.status_height()).max(1);
        self.session
            .set_viewport(width as f64, surface_height as f64);
        let _ = unsafe { MoveWindow(self.video, 0, 0, width, surface_height, true) };
        let video_visible = !self.library_mode
            && self
                .session
                .current_item()
                .is_some_and(|item| item.kind() == MediaKind::Video);
        let _ = unsafe { ShowWindow(self.video, if video_visible { SW_SHOW } else { SW_HIDE }) };
        self.resize_library(width, surface_height);
        let _ = unsafe {
            MoveWindow(
                self.status_window,
                scaled(10, dpi_scale(self.hwnd)),
                surface_height + 2,
                (width - scaled(20, dpi_scale(self.hwnd))).max(1),
                (self.status_height() - 2).max(1),
                true,
            )
        };
        self.update_subtitles();
        self.update_timer();
        self.update_status();
        self.invalidate();
    }

    fn after_load(&mut self) -> Result<()> {
        let rotated = self
            .session
            .image()
            .map(|image| image.rotated(self.session.view().rotation()));
        self.dib = rotated
            .as_ref()
            .map(|image| Dib::from_image(image, self.theme))
            .transpose()?;
        let video = self
            .session
            .current_item()
            .is_some_and(|item| item.kind() == MediaKind::Video);
        let _ = unsafe {
            ShowWindow(
                self.video,
                if video && !self.library_mode {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            )
        };
        self.resize();
        self.update_title();
        Ok(())
    }

    fn finish(&mut self, result: Result<()>, reload: bool) {
        let result = result.and_then(|_| if reload { self.after_load() } else { Ok(()) });
        self.status = result.as_ref().err().map(ToString::to_string);
        self.update_title();
        self.update_system_media();
        self.update_subtitles();
        self.update_timer();
        self.update_status();
        self.invalidate();
    }

    fn finish_with_save(&mut self, result: Result<()>, reload: bool) {
        self.finish(result, reload);
        let save = self.session.flush_state();
        if save.is_err() {
            self.finish(save, false);
        }
    }

    fn refresh_theme(&mut self) {
        self.theme = system_theme();
        self.session.set_autoplay_animations(animations_enabled());
        self.session.backend_mut().set_theme(self.theme);
        self.status_brush =
            Brush(unsafe { CreateSolidBrush(COLORREF(colorref(self.theme.surface))) });
        self.input_brush =
            Brush(unsafe { CreateSolidBrush(COLORREF(colorref(self.theme.surface_raised))) });
        self.update_library_cover();
        let result = Dib::from_rgba(64, 64, &IconKind::Media.rgba(64), self.theme)
            .map(|icon| self.icon = icon)
            .map_err(MediaError::from);
        self.finish(result, true);
    }

    fn update_title(&mut self) {
        let mut title = if self.library_mode {
            "Music library — Media".to_string()
        } else {
            self.session
                .current_item()
                .map(|item| {
                    let position = self
                        .session
                        .library()
                        .map(|library| library.position())
                        .unwrap_or(1);
                    let count = self
                        .session
                        .library()
                        .map(|library| library.items().len())
                        .unwrap_or(1);
                    format!("{} ({position}/{count}) — Media", item.name())
                })
                .unwrap_or_else(|| "Media".to_string())
        };
        if self.mini_player {
            title = format!("Mini — {title}");
        }
        let title = wide_null(&title);
        let _ = unsafe { SetWindowTextW(self.hwnd, PCWSTR(title.as_ptr())) };
    }

    fn update_status(&self) {
        let status = wide_null(&self.status_text());
        let _ = unsafe { SetWindowTextW(self.status_window, PCWSTR(status.as_ptr())) };
    }

    fn update_subtitles(&mut self) {
        let settings = self.session.subtitle_settings();
        let desired_size = scaled(settings.size_px as i32, dpi_scale(self.hwnd));
        if desired_size != self.subtitle_font_size {
            if let Some(font) = create_font(desired_size) {
                set_font(self.subtitle_window, font);
                let previous = std::mem::replace(&mut self.subtitle_font, font);
                let _ = unsafe { DeleteObject(HGDIOBJ(previous.0)) };
                self.subtitle_font_size = desired_size;
            }
        }
        let text = self.session.subtitle_text().map(str::to_owned);
        let visible = text.is_some() && !self.library_mode;
        let wide = wide_null(text.as_deref().unwrap_or_default());
        let _ = unsafe { SetWindowTextW(self.subtitle_window, PCWSTR(wide.as_ptr())) };
        let (width, height) = client_size(self.hwnd);
        let surface_height = (height - self.status_height()).max(1);
        let subtitle_height = scaled(settings.size_px as i32 * 3, dpi_scale(self.hwnd)).max(48);
        let _ = unsafe {
            MoveWindow(
                self.subtitle_window,
                0,
                (surface_height - subtitle_height).max(0),
                width,
                subtitle_height.min(surface_height),
                true,
            )
        };
        let _ = unsafe {
            ShowWindow(
                self.subtitle_window,
                if visible { SW_SHOW } else { SW_HIDE },
            )
        };
    }

    fn update_timer(&mut self) {
        self.update_frame_timer();
        let playback_active = self.session.playback().is_some_and(|playback| {
            matches!(
                playback.status,
                PlaybackStatus::Playing | PlaybackStatus::Loading
            )
        });
        let slideshow_active = self.session.slideshow_enabled()
            && self
                .session
                .current_item()
                .is_some_and(|item| item.kind() == MediaKind::Image);
        let active =
            (playback_active || slideshow_active) && !unsafe { IsIconic(self.hwnd) }.as_bool();
        if active && !self.timer_active {
            let timer = unsafe { SetTimer(Some(self.hwnd), TIMER_ID, TIMER_MS, None) };
            self.timer_active = timer != 0;
            if timer == 0 {
                self.status = Some("could not start the media timer".to_string());
            }
        } else if !active && self.timer_active {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_ID) };
            self.timer_active = false;
        }
    }

    /// Shows the words of the last line and saves the chosen one.
    fn save_word(&mut self) {
        let Some(line) = self.session.last_subtitle_text().map(cards::Line::new) else {
            let error = MediaError::new("no subtitle or song line has been shown yet");
            return self.finish(Err(error), false);
        };
        let playing = |host: &Self| {
            let playback = host.session.playback();
            playback.is_some_and(|playback| playback.status == PlaybackStatus::Playing)
        };
        let paused = playing(self);
        if paused {
            self.command(ID_PLAY);
        }
        let result = self.choose_word(&line).and_then(|chosen| {
            let Some(chosen) = chosen else {
                return Ok(None);
            };
            let card = line.card(chosen)?;
            let home = std::env::var_os("USERPROFILE")
                .ok_or_else(|| MediaError::new("Windows did not say where Documents is"))?;
            let new = cards::save(&cards::default_note(Path::new(&home)), &card)?;
            let word = line.words().nth(chosen).unwrap_or_default();
            Ok(Some(if new {
                format!("Saved “{word}”. Practise it in Notepad: Practise flashcards")
            } else {
                format!("“{word}” in this line is already a flashcard")
            }))
        });
        if paused && !playing(self) {
            self.command(ID_PLAY);
        }
        match result {
            Ok(said) => {
                self.finish(Ok(()), false);
                self.status = said;
                self.update_status();
            }
            Err(error) => self.finish(Err(error), false),
        }
    }

    fn choose_word(&self, line: &cards::Line) -> Result<Option<usize>> {
        let words: Vec<String> = line.words().map(|word| word.replace('&', "&&")).collect();
        if words.is_empty() {
            return Err(MediaError::new("this line has no words"));
        }
        unsafe {
            let menu = CreatePopupMenu().map_err(|error| os("word menu", error))?;
            for (index, word) in words.iter().enumerate() {
                let word = wide_null(word);
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    ID_WORD_FIRST + index,
                    PCWSTR(word.as_ptr()),
                );
            }
            // Over the place where the line is.
            let mut area = RECT::default();
            let _ = GetWindowRect(self.subtitle_window, &mut area);
            let chosen = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_CENTERALIGN | TPM_BOTTOMALIGN,
                (area.left + area.right) / 2,
                area.top,
                None,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            Ok((chosen.0 as usize).checked_sub(ID_WORD_FIRST))
        }
    }

    /// Off, 30 minutes, 60 minutes, and off again.
    fn next_sleep(&mut self) {
        let minutes = match self.sleep_minutes() {
            None => 30,
            Some(left) if left <= 30 => 60,
            Some(_) => 0,
        };
        unsafe {
            let _ = KillTimer(Some(self.hwnd), SLEEP_TIMER_ID);
        }
        self.sleep_at = None;
        self.status = if minutes == 0 {
            Some("Sleep timer off".to_string())
        } else if unsafe { SetTimer(Some(self.hwnd), SLEEP_TIMER_ID, minutes * 60_000, None) } == 0
        {
            Some("could not start the sleep timer".to_string())
        } else {
            self.sleep_at = Some(Instant::now() + Duration::from_secs(u64::from(minutes) * 60));
            None
        };
        self.update_status();
    }

    fn sleep_minutes(&self) -> Option<u64> {
        let left = self.sleep_at?.saturating_duration_since(Instant::now());
        Some(left.as_secs().div_ceil(60))
    }

    fn fall_asleep(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), SLEEP_TIMER_ID) };
        self.sleep_at = None;
        let playing = self
            .session
            .playback()
            .is_some_and(|playback| playback.status == PlaybackStatus::Playing);
        if playing {
            self.command(ID_PLAY);
        }
        self.status = Some("The sleep timer ended".to_string());
        self.update_status();
    }

    fn update_frame_timer(&mut self) {
        let due = self
            .session
            .frame_due()
            .filter(|_| !unsafe { IsIconic(self.hwnd) }.as_bool());
        if due == self.frame_timer {
            return;
        }
        self.frame_timer = due.filter(|due| {
            let every = due.as_millis().clamp(10, u128::from(u32::MAX)) as u32;
            unsafe { SetTimer(Some(self.hwnd), FRAME_TIMER_ID, every, None) != 0 }
        });
        if self.frame_timer.is_none() {
            let _ = unsafe { KillTimer(Some(self.hwnd), FRAME_TIMER_ID) };
        }
    }

    fn show_details(&self) {
        let Some(image) = self.session.image() else {
            return;
        };
        let text = wide_null(&image.display_text());
        let caption = wide_null("Image details and EXIF");
        unsafe {
            MessageBoxW(
                Some(self.hwnd),
                PCWSTR(text.as_ptr()),
                PCWSTR(caption.as_ptr()),
                MB_OK,
            );
        }
    }

    fn status_text(&self) -> String {
        let mut status = self
            .status
            .clone()
            .unwrap_or_else(|| self.session.status().to_string());
        if self.status.is_none() {
            if let Some(playback) = self.session.playback() {
                status.push_str(&format!(
                    "  |  {}{}  |  Volume {:.0}%{}  |  Speed {}x",
                    format_time(playback.position),
                    playback
                        .duration
                        .map(|duration| format!(" / {}", format_time(duration)))
                        .unwrap_or_default(),
                    playback.volume * 100.0,
                    if playback.muted { " (muted)" } else { "" },
                    playback.rate
                ));
            }
            if let Some(minutes) = self.sleep_minutes() {
                status.push_str(&format!("  |  Pauses in {minutes} min"));
            }
            if let Some(section) = self.session.section_text() {
                status.push_str(&format!("  |  {section}"));
            }
            if let Some(library) = self.session.library() {
                status.push_str(&format!(
                    "  |  Queue {}  |  {}{}",
                    library.queue_len(),
                    library.repeat().label(),
                    if library.shuffled() {
                        "  |  Shuffle on"
                    } else {
                        ""
                    }
                ));
            }
            if self.session.slideshow_enabled() {
                status.push_str("  |  Slideshow on");
            }
            if self.session.subtitles().is_some() {
                let subtitles = self.session.subtitle_settings();
                status.push_str(&format!(
                    "  |  Subtitles {} {}px delay {}ms",
                    if self.session.words_enabled() {
                        "on"
                    } else {
                        "off"
                    },
                    subtitles.size_px,
                    subtitles.delay_ms
                ));
            }
        }
        if self.library_mode {
            status.push_str(&format!(
                "  |  Library {} rows, {} tracks{}",
                self.library_rows.len(),
                self.session.music().len(),
                self.library_filter
                    .as_ref()
                    .map(|filter| format!(", filter {filter}"))
                    .unwrap_or_default()
            ));
        }
        if self.mini_player {
            status.push_str("  |  Mini player on top");
        }
        for notice in &self.notices {
            status.push_str(&format!("  |  {notice}"));
        }
        status
    }

    fn status_height(&self) -> i32 {
        scaled(48, dpi_scale(self.hwnd)).max(20)
    }

    fn surface_size(&self) -> (f64, f64) {
        let (width, height) = client_size(self.hwnd);
        (
            width.max(1) as f64,
            (height - self.status_height()).max(1) as f64,
        )
    }

    fn invalidate(&self) {
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, true) };
    }

    /// The record's place while nothing is open. The words start halfway
    /// down, so it gets the upper half.
    fn art_area(&self, surface_height: i32) -> Option<(design_tokens::ui::Rect, u32)> {
        let empty = self.session.current_item().is_none() && self.dib.is_none();
        let scale = dpi_scale(self.hwnd);
        let area = design_tokens::ui::Rect {
            left: 0,
            top: scaled(16, scale),
            right: client_size(self.hwnd).0,
            bottom: surface_height / 2 - scaled(16, scale),
        };
        (empty && !self.library_mode).then_some((area, (scale * 96.0).round() as u32))
    }

    fn art_tick(&mut self) {
        let surface_height = (client_size(self.hwnd).1 - self.status_height()).max(1);
        let (area, dpi) = self.art_area(surface_height).unzip();
        let (theme, dpi) = (self.theme, dpi.unwrap_or(96));
        let (art, behind) = (&art::RECORD, theme.background);
        self.art.tick(self.hwnd.0, area, art, theme, behind, dpi);
    }

    fn paint(&self) {
        let context = PaintContext::new(self.hwnd);
        let hdc = context.hdc;
        if hdc.0.is_null() {
            return;
        }
        let (width, height) = client_size(self.hwnd);
        let status_height = self.status_height();
        let surface_height = (height - status_height).max(1);
        let client = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        let status = RECT {
            left: 0,
            top: surface_height,
            right: width,
            bottom: height,
        };
        fill(hdc, &status, self.theme.surface);
        let accent = RECT {
            left: 0,
            top: surface_height,
            right: width,
            bottom: (surface_height + 2).min(height),
        };
        fill(hdc, &accent, self.theme.accent);
        unsafe { IntersectClipRect(hdc, 0, 0, width, surface_height) };
        let is_video = self
            .session
            .current_item()
            .is_some_and(|item| item.kind() == MediaKind::Video);
        // The picture goes first and is cut out of the background, so a playing GIF never flickers.
        if let Some(dib) = self
            .dib
            .as_ref()
            .filter(|_| !self.library_mode && !is_video)
        {
            let layout = self.session.view().layout();
            let (x, y) = (coordinate(layout.x), coordinate(layout.y));
            let (width, height) = (dimension(layout.width), dimension(layout.height));
            draw_dib(hdc, dib, x, y, width, height);
            unsafe {
                ExcludeClipRect(hdc, x, y, x.saturating_add(width), y.saturating_add(height))
            };
        }
        fill(hdc, &client, self.theme.background);
        if self.library_mode {
            self.paint_library(hdc, width, surface_height);
        } else if !is_video && self.dib.is_none() {
            let record = self.art_area(surface_height).and_then(|(area, dpi)| {
                let (theme, step) = (self.theme, self.art.step());
                let behind = theme.background;
                draw_art(hdc.0, area, &art::RECORD, step, theme, behind, dpi)
            });
            if record.is_none() {
                let x = (width - self.icon.width) / 2;
                let y = (surface_height - self.icon.height) / 2 - scaled(48, dpi_scale(self.hwnd));
                draw_dib(
                    hdc,
                    &self.icon,
                    x,
                    y.max(0),
                    self.icon.width,
                    self.icon.height,
                );
            }
            let mut rectangle = RECT {
                left: scaled(24, dpi_scale(self.hwnd)),
                top: (surface_height / 2).max(0),
                right: (width - scaled(24, dpi_scale(self.hwnd))).max(0),
                bottom: surface_height,
            };
            let text = if self.session.current_item().is_some() {
                "Audio playback uses Windows Media Foundation. Space plays or pauses; Shift+Left/Right seeks."
            } else {
                "Open a local image, audio file, or video. You can also drop a file here.\n\nImages: wheel zooms, drag pans, R rotates, Ctrl+C copies, I shows EXIF."
            };
            let previous_font = unsafe { SelectObject(hdc, self.font.into()) };
            draw_text(
                hdc,
                &mut rectangle,
                text,
                self.theme.text,
                DT_CENTER | DT_VCENTER | DT_WORDBREAK,
            );
            unsafe { SelectObject(hdc, previous_font) };
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if self.timer_active {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_ID) };
        }
        self.unregister_global_keys();
        let _ = self.session.flush_state();
        let _ = unsafe { DestroyMenu(self.menu) };
        let _ = unsafe { DeleteObject(HGDIOBJ(self.font.0)) };
        let _ = unsafe { DeleteObject(HGDIOBJ(self.subtitle_font.0)) };
    }
}

struct PaintContext {
    hwnd: HWND,
    paint: PAINTSTRUCT,
    hdc: windows::Win32::Graphics::Gdi::HDC,
}

impl PaintContext {
    fn new(hwnd: HWND) -> Self {
        let mut paint = PAINTSTRUCT::default();
        let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
        Self { hwnd, paint, hdc }
    }
}

impl Drop for PaintContext {
    fn drop(&mut self) {
        let _ = unsafe { EndPaint(self.hwnd, &self.paint) };
    }
}

struct Brush(HBRUSH);

impl Drop for Brush {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0 .0)) };
    }
}

struct DropHandle(HDROP);

impl Drop for DropHandle {
    fn drop(&mut self) {
        unsafe { DragFinish(self.0) };
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        dispatch(hwnd, message, wparam, lparam)
    }))
    .unwrap_or_else(|_| {
        PostQuitMessage(1);
        LRESULT(0)
    })
}

unsafe fn dispatch(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let pointer = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if pointer == 0 {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let host = &mut *(pointer as *mut Host);
    match message {
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let notification = (wparam.0 >> 16) as u32;
            match (id, notification) {
                (ID_LIBRARY_LIST, LBN_SELCHANGE) => host.library_selection_changed(),
                (ID_LIBRARY_LIST, LBN_DBLCLK) => host.library_activate(),
                (ID_LIBRARY_SEARCH, EN_CHANGE) => host.populate_library(),
                _ => host.command(id),
            }
            LRESULT(0)
        }
        WM_DRAWITEM => {
            if lparam.0 != 0 {
                host.draw_library_item(&mut *(lparam.0 as *mut DRAWITEMSTRUCT));
            }
            LRESULT(1)
        }
        WM_MEASUREITEM => {
            if lparam.0 != 0 {
                host.measure_library_item(&mut *(lparam.0 as *mut MEASUREITEMSTRUCT));
            }
            LRESULT(1)
        }
        WM_KEYDOWN => {
            host.key(wparam.0);
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HOTKEY_PLAY => host.command(ID_PLAY),
                HOTKEY_NEXT => host.command(ID_NEXT),
                _ => {}
            }
            LRESULT(0)
        }
        WM_PAINT => {
            host.paint();
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC if lparam.0 == host.status_window.0 as isize => {
            let hdc = HDC(wparam.0 as *mut c_void);
            SetBkMode(hdc, TRANSPARENT);
            SetBkColor(hdc, COLORREF(colorref(host.theme.surface)));
            SetTextColor(hdc, COLORREF(colorref(host.theme.text_muted)));
            LRESULT(host.status_brush.0 .0 as isize)
        }
        WM_CTLCOLORSTATIC if lparam.0 == host.subtitle_window.0 as isize => {
            let hdc = HDC(wparam.0 as *mut c_void);
            SetBkMode(hdc, TRANSPARENT);
            SetBkColor(hdc, COLORREF(colorref(host.theme.surface)));
            SetTextColor(hdc, COLORREF(colorref(host.theme.text)));
            LRESULT(host.status_brush.0 .0 as isize)
        }
        WM_CTLCOLOREDIT if lparam.0 == host.library_search.0 as isize => {
            let hdc = HDC(wparam.0 as *mut c_void);
            SetBkColor(hdc, COLORREF(colorref(host.theme.surface_raised)));
            SetTextColor(hdc, COLORREF(colorref(host.theme.text)));
            LRESULT(host.input_brush.0 .0 as isize)
        }
        message if message == WM_SYSCOLORCHANGE || message == WM_SETTINGCHANGE => {
            host.refresh_theme();
            LRESULT(0)
        }
        WM_SIZE => {
            host.size(wparam.0 as u32);
            LRESULT(0)
        }
        WM_ACTIVATE if wparam.0 & 0xFFFF != WA_INACTIVE as usize => {
            host.art.play(hwnd.0);
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_TIMER => {
            if wparam.0 == FRAME_TIMER_ID {
                host.frame_tick();
            } else if wparam.0 == SLEEP_TIMER_ID {
                host.fall_asleep();
            } else if wparam.0 == ArtPlayer::TIMER {
                host.art_tick();
            } else {
                host.timer_tick();
            }
            LRESULT(0)
        }
        WM_MEDIA_EVENT => {
            host.media_event(wparam.0 as u32, lparam.0 as usize);
            LRESULT(0)
        }
        WM_SMTC_EVENT => {
            host.system_media_command(wparam.0 as i32);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            host.wheel((wparam.0 >> 16) as i16);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = mouse_position(lparam);
            host.begin_drag(x, y);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = mouse_position(lparam);
            host.drag_to(x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            host.end_drag();
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            host.command(ID_FIT);
            LRESULT(0)
        }
        WM_DROPFILES => {
            host.drop(HDROP(lparam.0 as *mut c_void));
            LRESULT(0)
        }
        WM_DPICHANGED => {
            host.dpi_changed(lparam);
            LRESULT(0)
        }
        WM_CLOSE => {
            host.close();
            LRESULT(0)
        }
        WM_NCDESTROY => {
            if host.timer_active {
                let _ = KillTimer(Some(hwnd), TIMER_ID);
            }
            let _ = SetMenu(hwnd, None);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn create_menu(hwnd: HWND) -> Result<HMENU> {
    let menu = unsafe { CreateMenu() }.map_err(|error| os("menu creation", error))?;
    unsafe {
        append_popup(
            menu,
            "&File",
            &[(ID_OPEN, "&Open...\tCtrl+O"), (ID_EXIT, "E&xit")],
        )?;
        append_popup(
            menu,
            "&Navigate",
            &[
                (ID_PREVIOUS, "&Previous\tLeft"),
                (ID_NEXT, "&Next\tRight"),
                (ID_PLAY, "&Play / pause\tSpace"),
                (ID_FRAME_BACK, "Previous frame\tCtrl+Left"),
                (ID_FRAME_NEXT, "Next frame\tCtrl+Right"),
                (ID_SECTION, "&Loop a section: start, end, off\tL"),
                (ID_SEEK_BACK, "Back 10 seconds\tShift+Left"),
                (ID_SEEK_FORWARD, "Forward 10 seconds\tShift+Right"),
                (ID_VOLUME_DOWN, "Volume down\tDown"),
                (ID_VOLUME_UP, "Volume up\tUp"),
                (ID_MUTE, "&Mute\tM"),
                (ID_RATE_DOWN, "Slower\t,"),
                (ID_RATE_UP, "Faster\t."),
                (ID_SLEEP, "Sleep timer: 30 min, 60 min, off\tZ"),
                (ID_MINI, "Mini player on top\tF2"),
            ],
        )?;
        append_popup(
            menu,
            "&Playlist",
            &[
                (ID_ADD_PLAYLIST, "&Add to playlist..."),
                (ID_ADD_QUEUE, "Add to &queue..."),
                (ID_SHUFFLE, "&Shuffle\tS"),
                (ID_REPEAT, "Repeat mode\tT"),
                (ID_CLEAR_QUEUE, "&Clear queue"),
                (ID_SLIDESHOW, "Slideshow\tF5"),
            ],
        )?;
        append_popup(
            menu,
            "&Library",
            &[
                (ID_LIBRARY_ADD, "&Add folder..."),
                (ID_LIBRARY_SHOW, "&Show music library\tCtrl+L"),
                (ID_LIBRARY_ALL, "All tracks"),
                (ID_LIBRARY_ARTISTS, "Browse by &artist"),
                (ID_LIBRARY_ALBUMS, "Browse by al&bum"),
                (ID_LIBRARY_BACK, "&Back to groups"),
                (ID_LIBRARY_OPEN, "&Open selected"),
                (ID_LIBRARY_QUEUE_NEXT, "&Queue next"),
            ],
        )?;
        append_popup(
            menu,
            "&Subtitles",
            &[
                (ID_SUBTITLE_OPEN, "&Open SRT/VTT/LRC..."),
                (ID_SUBTITLE_TOGGLE, "&Toggle subtitles or lyrics"),
                (ID_WORD, "Save a &word as a flashcard...\tW"),
                (ID_SUBTITLE_SIZE_DOWN, "Smaller text"),
                (ID_SUBTITLE_SIZE_UP, "Larger text"),
                (ID_SUBTITLE_DELAY_DOWN, "500 ms earlier"),
                (ID_SUBTITLE_DELAY_UP, "500 ms later"),
            ],
        )?;
        append_popup(
            menu,
            "&Image",
            &[
                (ID_ZOOM_IN, "Zoom &in\t+"),
                (ID_ZOOM_OUT, "Zoom &out\t-"),
                (ID_FIT, "&Fit\t0"),
                (ID_ACTUAL, "&Actual size\t1"),
                (ID_ROTATE_LEFT, "Rotate &left\tShift+R"),
                (ID_ROTATE_RIGHT, "Rotate &right\tR"),
                (ID_COPY, "&Copy rotated image\tCtrl+C"),
                (ID_CROP_VIEW, "Crop to &visible view"),
                (ID_RESIZE_HALF, "Resize to 50%"),
                (ID_RESIZE_DOUBLE, "Resize to 200%"),
                (ID_RESIZE_HD, "Resize to 1920 px wide"),
                (ID_SAVE_AS, "&Save as new PNG..."),
                (ID_OPEN_SKETCH, "Save a new PNG and open in &Sketch..."),
                (ID_DETAILS, "Image details and &EXIF\tI"),
            ],
        )?;
        SetMenu(hwnd, Some(menu)).map_err(|error| os("menu assignment", error))?;
    }
    Ok(menu)
}

unsafe fn append_popup(menu: HMENU, label: &str, items: &[(usize, &str)]) -> Result<()> {
    let popup = CreatePopupMenu().map_err(|error| os("popup menu creation", error))?;
    for (id, text) in items {
        let text = wide_null(text);
        AppendMenuW(popup, MF_STRING, *id, PCWSTR(text.as_ptr()))
            .map_err(|error| os("menu item", error))?;
    }
    let label = wide_null(label);
    AppendMenuW(menu, MF_POPUP, popup.0 as usize, PCWSTR(label.as_ptr()))
        .map_err(|error| os("popup menu", error))?;
    Ok(())
}

fn draw_dib(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    dib: &Dib,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) {
    unsafe {
        SetStretchBltMode(hdc, HALFTONE);
        StretchDIBits(
            hdc,
            x,
            y,
            width,
            height,
            0,
            0,
            dib.width,
            dib.height,
            Some(dib.pixels.as_ptr().cast::<c_void>()),
            &dib.info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

fn fill(hdc: windows::Win32::Graphics::Gdi::HDC, rectangle: &RECT, color: design_tokens::Rgb) {
    let brush = Brush(unsafe { CreateSolidBrush(COLORREF(colorref(color))) });
    unsafe { FillRect(hdc, rectangle, brush.0) };
}

fn draw_text(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    rectangle: &mut RECT,
    text: &str,
    color: design_tokens::Rgb,
    format: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, COLORREF(colorref(color)));
        DrawTextW(hdc, &mut wide, rectangle, format);
    }
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rectangle = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rectangle) }.is_ok() {
        (
            (rectangle.right - rectangle.left).max(1),
            (rectangle.bottom - rectangle.top).max(1),
        )
    } else {
        (1, 1)
    }
}

fn system_theme() -> Theme {
    let mut high_contrast = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..HIGHCONTRASTW::default()
    };
    let result = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            high_contrast.cbSize,
            Some((&mut high_contrast as *mut HIGHCONTRASTW).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if result.is_ok() && high_contrast.dwFlags.contains(HCF_HIGHCONTRASTON) {
        return Theme::high_contrast();
    }
    if apps_use_dark_theme() {
        Theme::dark()
    } else {
        Theme::light()
    }
}

/// The "Show animations in Windows" setting. A GIF then waits for Space.
fn animations_enabled() -> bool {
    let mut enabled = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut BOOL).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    enabled.as_bool()
}

fn apps_use_dark_theme() -> bool {
    let subkey = wide_null("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value_name = wide_null("AppsUseLightTheme");
    let mut value = 1_u32;
    let mut bytes = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value_name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast::<c_void>()),
            Some(&mut bytes),
        )
    };
    status == ERROR_SUCCESS && bytes == std::mem::size_of::<u32>() as u32 && value == 0
}

fn dpi_scale(hwnd: HWND) -> f64 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        dpi as f64 / 96.0
    }
}

fn scaled(value: i32, scale: f64) -> i32 {
    (value as f64 * scale).round().max(1.0) as i32
}

fn coordinate(value: f64) -> i32 {
    value.clamp(i32::MIN as f64, i32::MAX as f64) as i32
}

fn dimension(value: f64) -> i32 {
    value.clamp(1.0, i32::MAX as f64) as i32
}

fn mouse_position(lparam: LPARAM) -> (i32, i32) {
    ((lparam.0 as i16) as i32, ((lparam.0 >> 16) as i16) as i32)
}

fn random_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15)
}

fn format_time(duration: std::time::Duration) -> String {
    let seconds = duration.as_secs();
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            (seconds / 60) % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

fn create_child(
    hwnd: HWND,
    instance: HINSTANCE,
    class: &str,
    text: &str,
    style: WINDOW_STYLE,
    ex_style: WINDOW_EX_STYLE,
    id: usize,
) -> Result<HWND> {
    let class = wide_null(class);
    let text = wide_null(text);
    unsafe {
        CreateWindowExW(
            ex_style,
            PCWSTR(class.as_ptr()),
            PCWSTR(text.as_ptr()),
            style,
            0,
            0,
            1,
            1,
            Some(hwnd),
            Some(HMENU(id as *mut c_void)),
            Some(instance),
            None,
        )
        .map_err(|error| os("child control creation", error))
    }
}

fn create_font(pixel_size: i32) -> Option<HFONT> {
    let face = wide_null(fonts::UI);
    let font = unsafe {
        CreateFontW(
            -pixel_size.max(1),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            PCWSTR(face.as_ptr()),
        )
    };
    (!font.0.is_null()).then_some(font)
}

fn set_font(hwnd: HWND, font: HFONT) {
    unsafe {
        SendMessageW(
            hwnd,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
    }
}

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn os(operation: &str, error: windows::core::Error) -> MediaError {
    MediaError::new(format!("{operation}: {error}"))
}
