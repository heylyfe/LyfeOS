#![allow(unsafe_code)]

mod backend;
mod clipboard;
mod dib;

pub use backend::WindowsMediaBackend;

use crate::{
    icon_rgba, MediaError, MediaKind, MediaSession, PlaybackStatus, PositionStore, Result, Theme,
};
use design_tokens::ui::colorref;
use dib::Dib;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    COLORREF, ERROR_SUCCESS, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect,
    SetBkMode, SetStretchBltMode, SetTextColor, StretchDIBits, UpdateWindow, DIB_RGB_COLORS,
    DT_CENTER, DT_VCENTER, DT_WORDBREAK, HALFTONE, HBRUSH, HDC, HGDIOBJ, PAINTSTRUCT, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_NONETWORKBUTTON, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, RegisterHotKey, ReleaseCapture, SetCapture, UnregisterHotKey, MOD_NOREPEAT,
    VK_CONTROL, VK_DOWN, VK_F5, VK_LEFT, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_RIGHT,
    VK_SHIFT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;

pub(crate) const WM_MEDIA_EVENT: u32 = WM_APP + 1;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 250;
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

pub fn run(initial_path: Option<PathBuf>) -> Result<()> {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module =
            GetModuleHandleW(PCWSTR::null()).map_err(|error| os("module handle", error))?;
        let instance = HINSTANCE(module.0);
        let class_name = wide_null("LyfeOS.Media.Window");
        let cursor = LoadCursorW(None, IDC_ARROW).map_err(|error| os("cursor", error))?;
        let class = WNDCLASSW {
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
        let session = MediaSession::with_positions(backend, positions);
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
        let status_brush = Brush(CreateSolidBrush(COLORREF(colorref(theme.surface))));
        let icon = Dib::from_rgba(64, 64, &icon_rgba(64, theme), theme)?;
        let host = Box::new(Host {
            hwnd,
            video,
            status_window,
            status_brush,
            menu,
            session,
            theme,
            dib: None,
            icon,
            drag: None,
            status: None,
            notices: position_warning.into_iter().collect(),
            timer_active: false,
            global_keys_registered: false,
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
        host_ref.register_global_keys();
        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0);
            if result.0 == -1 {
                return Err(os("message loop", windows::core::Error::from_thread()));
            }
            if result.0 == 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        Ok(())
    }
}

struct Host {
    hwnd: HWND,
    video: HWND,
    status_window: HWND,
    status_brush: Brush,
    menu: HMENU,
    session: MediaSession<WindowsMediaBackend>,
    theme: Theme,
    dib: Option<Dib>,
    icon: Dib,
    drag: Option<(i32, i32)>,
    status: Option<String>,
    notices: Vec<String>,
    timer_active: bool,
    global_keys_registered: bool,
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
        self.finish_with_save(result, true);
    }

    fn add_path(&mut self, path: &Path, queued: bool) {
        let result = self.session.add_path(path, queued);
        self.finish(result, false);
    }

    fn step(&mut self, delta: i32) {
        let (width, height) = self.surface_size();
        let result = self.session.step(delta, width, height);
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
        let result = self.session.flush_positions();
        if result.is_ok() {
            self.unregister_global_keys();
            let _ = unsafe { DestroyWindow(self.hwnd) };
        } else {
            self.finish(result, false);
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
            ID_PREVIOUS => self.step(-1),
            ID_NEXT => self.step(1),
            ID_PLAY => {
                let result = self.session.toggle_playback();
                self.finish_with_save(result, false);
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
        self.finish(result, false);
    }

    fn key(&mut self, key: usize) {
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let control = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        match key {
            key if key == VK_LEFT.0 as usize && shift => self.seek(-10.0),
            key if key == VK_RIGHT.0 as usize && shift => self.seek(10.0),
            key if key == VK_LEFT.0 as usize => self.command(ID_PREVIOUS),
            key if key == VK_RIGHT.0 as usize => self.command(ID_NEXT),
            key if key == VK_SPACE.0 as usize => self.command(ID_PLAY),
            key if key == VK_F5.0 as usize => self.command(ID_SLIDESHOW),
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
            key if key == b'+' as usize || key == b'=' as usize => self.command(ID_ZOOM_IN),
            key if key == b'-' as usize => self.command(ID_ZOOM_OUT),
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
        let length = unsafe { DragQueryFileW(handle.0, 0, None) } as usize;
        if length == 0 {
            return;
        }
        let mut buffer = vec![0_u16; length + 1];
        unsafe { DragQueryFileW(handle.0, 0, Some(&mut buffer)) };
        let path = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..length]));
        self.open_path(&path);
    }

    fn media_event(&mut self, event: u32) {
        self.session.backend_mut().handle_event(event);
        self.refresh_playback();
    }

    fn refresh_playback(&mut self) {
        let result = self.session.refresh_playback();
        self.finish(result, false);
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
                let result = self.session.flush_positions();
                if result.is_err() {
                    self.finish(result, false);
                }
            }
        } else {
            self.position_ticks = 0;
        }
    }

    fn size(&mut self, mode: u32) {
        if mode == SIZE_MINIMIZED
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
        self.resize();
    }

    fn resize(&mut self) {
        let (width, height) = client_size(self.hwnd);
        let surface_height = (height - self.status_height()).max(1);
        self.session
            .set_viewport(width as f64, surface_height as f64);
        let _ = unsafe { MoveWindow(self.video, 0, 0, width, surface_height, true) };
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
        let _ = unsafe { ShowWindow(self.video, if video { SW_SHOW } else { SW_HIDE }) };
        self.resize();
        self.update_title();
        Ok(())
    }

    fn finish(&mut self, result: Result<()>, reload: bool) {
        let result = result.and_then(|_| if reload { self.after_load() } else { Ok(()) });
        self.status = result.as_ref().err().map(ToString::to_string);
        self.update_title();
        self.update_timer();
        self.update_status();
        self.invalidate();
    }

    fn finish_with_save(&mut self, result: Result<()>, reload: bool) {
        self.finish(result, reload);
        let save = self.session.flush_positions();
        if save.is_err() {
            self.finish(save, false);
        }
    }

    fn refresh_theme(&mut self) {
        self.theme = system_theme();
        self.session.backend_mut().set_theme(self.theme);
        self.status_brush =
            Brush(unsafe { CreateSolidBrush(COLORREF(colorref(self.theme.surface))) });
        let result = Dib::from_rgba(64, 64, &icon_rgba(64, self.theme), self.theme)
            .map(|icon| self.icon = icon)
            .map_err(MediaError::from);
        self.finish(result, true);
    }

    fn update_title(&mut self) {
        let title = self
            .session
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
            .unwrap_or_else(|| "Media".to_string());
        let title = wide_null(&title);
        let _ = unsafe { SetWindowTextW(self.hwnd, PCWSTR(title.as_ptr())) };
    }

    fn update_status(&self) {
        let status = wide_null(&self.status_text());
        let _ = unsafe { SetWindowTextW(self.status_window, PCWSTR(status.as_ptr())) };
    }

    fn update_timer(&mut self) {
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
                    "  |  {}{}  |  Volume {:.0}%{}",
                    format_time(playback.position),
                    playback
                        .duration
                        .map(|duration| format!(" / {}", format_time(duration)))
                        .unwrap_or_default(),
                    playback.volume * 100.0,
                    if playback.muted { " (muted)" } else { "" }
                ));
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
        }
        for notice in &self.notices {
            status.push_str(&format!("  |  {notice}"));
        }
        status
    }

    fn status_height(&self) -> i32 {
        scaled(30, dpi_scale(self.hwnd)).max(20)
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
        fill(hdc, &client, self.theme.background);
        let is_video = self
            .session
            .current_item()
            .is_some_and(|item| item.kind() == MediaKind::Video);
        if !is_video {
            if let Some(dib) = &self.dib {
                let layout = self.session.view().layout();
                draw_dib(
                    hdc,
                    dib,
                    coordinate(layout.x),
                    coordinate(layout.y),
                    dimension(layout.width),
                    dimension(layout.height),
                );
            } else {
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
                draw_text(
                    hdc,
                    &mut rectangle,
                    text,
                    self.theme.text,
                    DT_CENTER | DT_VCENTER | DT_WORDBREAK,
                );
            }
        }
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
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if self.timer_active {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_ID) };
        }
        self.unregister_global_keys();
        let _ = self.session.flush_positions();
        let _ = unsafe { DestroyMenu(self.menu) };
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
            host.command(wparam.0 & 0xffff);
            LRESULT(0)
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
            SetTextColor(hdc, COLORREF(colorref(host.theme.text_muted)));
            LRESULT(host.status_brush.0 .0 as isize)
        }
        message if message == WM_SYSCOLORCHANGE || message == WM_SETTINGCHANGE => {
            host.refresh_theme();
            LRESULT(0)
        }
        WM_SIZE => {
            host.size(wparam.0 as u32);
            LRESULT(0)
        }
        WM_TIMER => {
            host.timer_tick();
            LRESULT(0)
        }
        WM_MEDIA_EVENT => {
            host.media_event(wparam.0 as u32);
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
            drop(Box::from_raw(pointer as *mut Host));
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
                (ID_SEEK_BACK, "Back 10 seconds\tShift+Left"),
                (ID_SEEK_FORWARD, "Forward 10 seconds\tShift+Right"),
                (ID_VOLUME_DOWN, "Volume down\tDown"),
                (ID_VOLUME_UP, "Volume up\tUp"),
                (ID_MUTE, "&Mute\tM"),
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
            "&Image",
            &[
                (ID_ZOOM_IN, "Zoom &in\t+"),
                (ID_ZOOM_OUT, "Zoom &out\t-"),
                (ID_FIT, "&Fit\t0"),
                (ID_ACTUAL, "&Actual size\t1"),
                (ID_ROTATE_LEFT, "Rotate &left\tShift+R"),
                (ID_ROTATE_RIGHT, "Rotate &right\tR"),
                (ID_COPY, "&Copy rotated image\tCtrl+C"),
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

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn os(operation: &str, error: windows::core::Error) -> MediaError {
    MediaError::new(format!("{operation}: {error}"))
}
