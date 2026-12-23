#![allow(unsafe_code)]

mod annotation;
mod capture;
mod clipboard;
mod icon;
mod ocr;
mod overlay;
mod pin;

use annotation::{AnnotationEditor, WM_ANNOTATION_CANCEL, WM_ANNOTATION_COMMIT, WM_ANNOTATION_PIN};
use capture::{cursor_position, WindowsCapture};
use clipboard::WindowsClipboard;
use notifications_core::windows::{ToastBackend, WindowsPresence, DEFAULT_AUMID};
use notifications_core::{FixedActivity, Now, PolicyState, Thumbnail};
use ocr::WindowsOcr;
use overlay::{CaptureDestination, MouseEvent, MouseKind, OverlayGroup, WM_SELECTION_MOUSE};
use pin::{PinGroup, WM_PIN_CLOSED};
use screenshot_config::{CaptureMode, Modifiers};
use std::error::Error;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, SYSTEMTIME, WPARAM};
use windows_sys::Win32::System::Console::FreeConsole;
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, VK_1, VK_9, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, IsWindow,
    PostQuitMessage, RegisterClassExW, TranslateMessage, MSG, WM_CLIPBOARDUPDATE, WM_DESTROY,
    WM_DESTROYCLIPBOARD, WM_DISPLAYCHANGE, WM_HOTKEY, WM_RENDERALLFORMATS, WM_RENDERFORMAT,
    WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::{
    color_at, complete_copy, copy_color_with_retry, copy_text, default_notepad_vault,
    default_save_folder, load_settings, monitor_at, save_frame_png, send_frame_to_vault,
    write_with_retry, CaptureHistory, CommitOutcome, CopiedImage, Feedback, Frame, LoadedSettings,
    OcrBackend, OneShot, Point, Rect, RetryPolicy, ScreenshotSession, SelectionError,
    SelectionMode, SelectionState, SessionError, COLOR_PICKER_HOTKEY, PIN_HOTKEY,
};

const ID_CAPTURE: i32 = 1;
const ID_CANCEL: i32 = 2;
const ID_MONITOR: i32 = 3;
const ID_ACTIVE: i32 = 4;
const ID_DESKTOP: i32 = 5;
const ID_COMMIT: i32 = 6;
const ID_DESKTOP_ALT: i32 = 7;
const ID_HISTORY: i32 = 8;
const ID_OCR: i32 = 9;
const ID_MONITOR_FIRST: i32 = 10;
const ID_MONITOR_LAST: i32 = 18;
const ID_VAULT: i32 = 19;
const ID_PIN: i32 = 20;
const ID_COLOR: i32 = 21;

static APP: AtomicPtr<WindowsApp> = AtomicPtr::new(null_mut());

struct WindowsApp {
    hwnd: HWND,
    settings: LoadedSettings,
    clipboard: Option<WindowsClipboard>,
    session: Option<ScreenshotSession<WindowsCapture, WindowsClipboard>>,
    overlays: OverlayGroup,
    annotation: Option<Box<AnnotationEditor>>,
    pins: PinGroup,
    feedback: Option<Feedback<ToastBackend>>,
    selection_hotkeys: Vec<i32>,
    history: CaptureHistory,
    destination: CaptureDestination,
    /// Set once a one-shot capture has started: quit when nothing is open.
    quit_when_idle: bool,
}

impl WindowsApp {
    fn new(settings: LoadedSettings) -> Self {
        let feedback = ToastBackend::new(DEFAULT_AUMID).ok().map(|backend| {
            Feedback::new(
                &settings.screenshot,
                settings.notifications.clone(),
                backend,
                Box::new(FixedActivity(PolicyState::Normal)),
                Box::new(WindowsPresence),
            )
        });
        Self {
            hwnd: null_mut(),
            settings,
            clipboard: None,
            session: None,
            overlays: OverlayGroup::default(),
            annotation: None,
            pins: PinGroup::default(),
            feedback,
            selection_hotkeys: Vec::new(),
            history: CaptureHistory::default(),
            destination: CaptureDestination::Image,
            quit_when_idle: false,
        }
    }

    fn register_global_hotkeys(&mut self) -> std::io::Result<()> {
        let hotkey = &self.settings.screenshot.hotkey;
        let mut modifiers = MOD_NOREPEAT;
        if hotkey.modifiers.contains(Modifiers::ALT) {
            modifiers |= MOD_ALT;
        }
        if hotkey.modifiers.contains(Modifiers::CTRL) {
            modifiers |= MOD_CONTROL;
        }
        if hotkey.modifiers.contains(Modifiers::SHIFT) {
            modifiers |= MOD_SHIFT;
        }
        if hotkey.modifiers.contains(Modifiers::WIN) {
            modifiers |= windows_sys::Win32::UI::Input::KeyboardAndMouse::MOD_WIN;
        }
        let key = hotkey.virtual_key().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "unsupported hotkey")
        })?;
        let capture_label = hotkey.to_string();
        let hotkeys = [
            (ID_CAPTURE, modifiers, key, capture_label.as_str()),
            (
                ID_HISTORY,
                MOD_NOREPEAT | MOD_CONTROL | MOD_ALT,
                u32::from(b'R'),
                "Ctrl+Alt+R history",
            ),
            (
                ID_OCR,
                MOD_NOREPEAT | MOD_CONTROL | MOD_ALT,
                u32::from(b'T'),
                "Ctrl+Alt+T OCR",
            ),
            (
                ID_VAULT,
                MOD_NOREPEAT | MOD_CONTROL | MOD_ALT,
                u32::from(b'N'),
                "Ctrl+Alt+N Notepad vault",
            ),
            (
                ID_PIN,
                MOD_NOREPEAT | MOD_CONTROL | MOD_ALT,
                u32::from(b'P'),
                PIN_HOTKEY,
            ),
            (
                ID_COLOR,
                MOD_NOREPEAT | MOD_CONTROL | MOD_ALT,
                u32::from(b'K'),
                COLOR_PICKER_HOTKEY,
            ),
        ];
        for (id, modifiers, key, label) in hotkeys {
            if unsafe { RegisterHotKey(self.hwnd, id, modifiers, key) } == 0 {
                self.unregister_global_hotkeys();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AddrInUse,
                    format!("cannot register {label}; another app may own it"),
                ));
            }
        }
        Ok(())
    }

    fn unregister_global_hotkeys(&self) {
        for id in [ID_CAPTURE, ID_HISTORY, ID_OCR, ID_VAULT, ID_PIN, ID_COLOR] {
            unsafe {
                UnregisterHotKey(self.hwnd, id);
            }
        }
    }

    fn register_selection_hotkeys(&mut self) -> std::io::Result<()> {
        self.unregister_selection_hotkeys();
        let color_only = self.destination == CaptureDestination::Color;
        let hotkeys = [
            (ID_CANCEL, 0, VK_ESCAPE as u32),
            (ID_MONITOR, 0, u32::from(b'F')),
            (ID_ACTIVE, 0, u32::from(b'A')),
            (ID_DESKTOP, MOD_SHIFT, u32::from(b'F')),
            (ID_DESKTOP_ALT, 0, u32::from(b'D')),
            (ID_COMMIT, 0, VK_RETURN as u32),
            (ID_MONITOR_FIRST, 0, VK_1 as u32),
            (ID_MONITOR_FIRST + 1, 0, VK_1 as u32 + 1),
            (ID_MONITOR_FIRST + 2, 0, VK_1 as u32 + 2),
            (ID_MONITOR_FIRST + 3, 0, VK_1 as u32 + 3),
            (ID_MONITOR_FIRST + 4, 0, VK_1 as u32 + 4),
            (ID_MONITOR_FIRST + 5, 0, VK_1 as u32 + 5),
            (ID_MONITOR_FIRST + 6, 0, VK_1 as u32 + 6),
            (ID_MONITOR_FIRST + 7, 0, VK_1 as u32 + 7),
            (ID_MONITOR_LAST, 0, VK_9 as u32),
        ];
        for (id, modifiers, key) in hotkeys
            .into_iter()
            .filter(|(id, _, _)| !color_only || matches!(*id, ID_CANCEL | ID_COMMIT))
        {
            if unsafe { RegisterHotKey(self.hwnd, id, MOD_NOREPEAT | modifiers, key) } == 0 {
                self.unregister_selection_hotkeys();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AddrInUse,
                    format!("cannot register selection hotkey {id}; another app may own it"),
                ));
            }
            self.selection_hotkeys.push(id);
        }
        Ok(())
    }

    fn unregister_selection_hotkeys(&mut self) {
        for id in self.selection_hotkeys.drain(..) {
            unsafe {
                UnregisterHotKey(self.hwnd, id);
            }
        }
    }

    fn begin_selection(&mut self, destination: CaptureDestination) {
        if self.annotation.is_some() {
            return;
        }
        self.finish_selection();
        let point = cursor_position().unwrap_or_default();
        let mut session = ScreenshotSession::new(
            WindowsCapture::new(),
            self.clipboard
                .as_ref()
                .expect("clipboard is initialized")
                .clone(),
            self.settings.screenshot.clone(),
        );
        if let Err(error) = session.begin(point) {
            self.report_error(&error.to_string());
            return;
        }
        self.destination = destination;
        let immediate = destination != CaptureDestination::Color
            && self.settings.screenshot.default_mode != CaptureMode::Region;
        self.session = Some(session);
        if immediate {
            self.commit_selection(false);
            return;
        }
        if let Err(error) = self.register_selection_hotkeys() {
            self.finish_selection();
            self.report_error(&error.to_string());
            return;
        }
        let desktop = self
            .session
            .as_ref()
            .and_then(|session| session.desktop())
            .expect("selection has a desktop")
            .clone();
        if let Err(error) = self.overlays.show(self.hwnd, &desktop, self.destination) {
            self.finish_selection();
            self.report_error(&error.to_string());
            return;
        }
        self.update_overlay(point);
    }

    fn cancel_selection(&mut self) {
        self.finish_selection();
    }

    fn finish_selection(&mut self) {
        self.overlays.hide();
        self.unregister_selection_hotkeys();
        self.session = None;
        self.destination = CaptureDestination::Image;
    }

    /// `special`: Ctrl was held to annotate an image, or Shift to copy a table.
    fn commit_selection(&mut self, special: bool) {
        let destination = self.destination;
        if destination == CaptureDestination::Color {
            self.copy_color_at(cursor_position().unwrap_or_default());
            return;
        }
        let result = {
            let Some(session) = self.session.as_mut() else {
                return;
            };
            match destination {
                CaptureDestination::Image if special => session.commit_annotation(),
                CaptureDestination::Image => session.commit(),
                CaptureDestination::Ocr => session.commit_ocr(),
                CaptureDestination::Vault => session.commit_vault(),
                CaptureDestination::Color => return,
            }
        };
        match result {
            Ok(CommitOutcome::Copied(copied)) => {
                self.finish_selection();
                self.record_and_show_copied(copied);
            }
            Ok(CommitOutcome::Ocr(frame)) => {
                self.finish_selection();
                self.copy_text(frame, special);
            }
            Ok(CommitOutcome::Vault(frame)) => {
                self.finish_selection();
                self.send_vault(frame);
            }
            Ok(CommitOutcome::Annotate(document)) => {
                self.finish_selection();
                match AnnotationEditor::show(self.hwnd, document) {
                    Ok(editor) => self.annotation = Some(editor),
                    Err(error) => self.report_error(&error.to_string()),
                }
            }
            Err(SessionError::Selection(SelectionError::EmptySelection)) => {
                self.report_error("Drag a region with a non-zero width and height");
            }
            Err(error) => {
                self.finish_selection();
                self.report_error(&error.to_string());
            }
        }
    }

    fn handle_hotkey(&mut self, id: i32) {
        match id {
            ID_CAPTURE => self.begin_selection(CaptureDestination::Image),
            ID_HISTORY => self.recopy_previous(),
            ID_OCR => self.begin_selection(CaptureDestination::Ocr),
            ID_VAULT => self.begin_selection(CaptureDestination::Vault),
            ID_PIN => self.pin_latest(),
            ID_COLOR => self.begin_selection(CaptureDestination::Color),
            ID_CANCEL => self.cancel_selection(),
            ID_COMMIT => self.commit_selection(false),
            ID_MONITOR => {
                let point = cursor_position().unwrap_or_default();
                let index = self
                    .session
                    .as_ref()
                    .and_then(|session| session.desktop())
                    .and_then(|desktop| monitor_at(&desktop.monitors, point))
                    .unwrap_or(0);
                self.choose_mode(SelectionMode::Monitor(index));
            }
            ID_ACTIVE => self.choose_mode(SelectionMode::ActiveWindow),
            ID_DESKTOP | ID_DESKTOP_ALT => self.choose_mode(SelectionMode::Desktop),
            ID_MONITOR_FIRST..=ID_MONITOR_LAST => {
                self.choose_mode(SelectionMode::Monitor((id - ID_MONITOR_FIRST) as usize));
            }
            _ => {}
        }
    }

    fn choose_mode(&mut self, mode: SelectionMode) {
        if self.destination == CaptureDestination::Color {
            return;
        }
        let result = self
            .session
            .as_mut()
            .expect("selection hotkey has a session")
            .choose(mode);
        if let Err(error) = result {
            self.report_error(&error.to_string());
        } else {
            self.commit_selection(false);
        }
    }

    fn handle_mouse(&mut self, event: MouseEvent) {
        if self.session.is_none() {
            return;
        }
        if self.destination == CaptureDestination::Color {
            match event.kind {
                MouseKind::Up => self.copy_color_at(event.point),
                _ => self.update_overlay(event.point),
            }
            return;
        }
        match event.kind {
            MouseKind::Down => {
                let result = self
                    .session
                    .as_mut()
                    .expect("mouse event has a session")
                    .adjust(event.point, event.point);
                if let Err(error) = result {
                    self.report_error(&error.to_string());
                }
                self.update_overlay(event.point);
            }
            MouseKind::Move => {
                if event.dragging {
                    let result = self
                        .session
                        .as_mut()
                        .expect("mouse event has a session")
                        .drag(event.point);
                    if let Err(error) = result {
                        self.report_error(&error.to_string());
                    }
                }
                self.update_overlay(event.point);
            }
            MouseKind::Up => {
                let result = self
                    .session
                    .as_mut()
                    .expect("mouse event has a session")
                    .drag(event.point);
                if let Err(error) = result {
                    self.report_error(&error.to_string());
                    return;
                }
                // The overlay never has the keyboard, so its own key state is old.
                let key = match self.destination {
                    CaptureDestination::Ocr => VK_SHIFT,
                    _ => VK_CONTROL,
                };
                let special = unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
                self.commit_selection(special);
            }
        }
    }

    fn update_overlay(&mut self, cursor: Point) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let Some(desktop) = session.desktop().cloned() else {
            return;
        };
        let selection = match session.selection().state() {
            SelectionState::Selecting(selection) => match selection.mode {
                SelectionMode::Region => {
                    let region = Rect::from_points(selection.anchor, selection.current);
                    region.intersection(selection.desktop)
                }
                _ => selection.region().ok(),
            },
            _ => None,
        };
        let color = if self.destination == CaptureDestination::Color {
            color_at(&desktop, cursor)
        } else {
            None
        };
        self.overlays.update(&desktop, selection, cursor, color);
    }

    fn pin_latest(&mut self) {
        match self.history.previous_payload() {
            Ok(Some(payload)) => {
                self.pin_frame(payload.frame().clone());
            }
            Ok(None) => self.report_error("capture an image before pinning it"),
            Err(error) => self.report_error(&error.to_string()),
        }
    }

    fn pin_frame(&mut self, frame: Frame) -> bool {
        let cursor = cursor_position().unwrap_or_default();
        match self.pins.show(self.hwnd, frame, cursor) {
            Ok(()) => true,
            Err(error) => {
                self.report_error(&error.to_string());
                false
            }
        }
    }

    fn copy_color_at(&mut self, point: Point) {
        let color = self
            .session
            .as_ref()
            .and_then(|session| session.desktop())
            .and_then(|desktop| color_at(desktop, point));
        let Some(color) = color else {
            self.report_error("the cursor is outside the captured desktop");
            return;
        };
        let result = copy_color_with_retry(
            self.clipboard.as_mut().expect("clipboard is initialized"),
            color,
            RetryPolicy::default(),
            &mut |duration| std::thread::sleep(duration),
        );
        match result {
            Ok(hex) => {
                self.finish_selection();
                if let Some(feedback) = self.feedback.as_mut() {
                    if let Err(error) = feedback.color_copied(&hex, now()) {
                        eprintln!("Screenshot notification: {error}");
                    }
                }
            }
            Err(error) => self.report_error(&error.to_string()),
        }
    }

    fn record_and_show_copied(&mut self, mut copied: CopiedImage) {
        if let Err(error) = self.history.push_frame(copied.payload.frame()) {
            copied.history_error = Some(format!("history was not updated: {error}"));
        }
        self.show_copied(copied);
    }

    fn show_copied(&mut self, copied: CopiedImage) {
        let thumbnail = copied
            .saved_path
            .as_ref()
            .and_then(|path| Thumbnail::new(path.clone(), "Copied screenshot").ok());
        if let Some(feedback) = self.feedback.as_mut() {
            if let Err(error) = feedback.copied(&copied, thumbnail.as_ref(), now()) {
                eprintln!("Screenshot notification: {error}");
            }
        }
    }

    fn recopy_previous(&mut self) {
        let result = (|| -> Result<CopiedImage, SessionError> {
            let payload = self
                .history
                .recopy_payload()?
                .ok_or(SessionError::NoHistory)?;
            let clipboard_attempts = write_with_retry(
                self.clipboard.as_mut().expect("clipboard is initialized"),
                &payload,
                true,
                RetryPolicy::default(),
                &mut |duration| std::thread::sleep(duration),
            )?;
            Ok(CopiedImage {
                payload,
                clipboard_attempts,
                saved_path: None,
                save_error: None,
                history_error: None,
            })
        })();
        match result {
            Ok(copied) => {
                self.history.mark_recopied();
                self.show_copied(copied);
            }
            Err(error) => self.report_error(&error.to_string()),
        }
    }

    fn copy_text(&mut self, frame: Frame, table: bool) {
        let recognized = std::thread::scope(|scope| {
            scope
                .spawn(|| WindowsOcr::new(table).recognize(&frame))
                .join()
                .map_err(|_| crate::OcrError::Backend("OCR worker panicked".to_owned()))?
        });
        let result = recognized.and_then(|text| {
            copy_text(
                self.clipboard.as_mut().expect("clipboard is initialized"),
                &text,
                RetryPolicy::default(),
                &mut |duration| std::thread::sleep(duration),
            )
        });
        match result {
            Ok(copied) => {
                let mut warnings = Vec::new();
                if self.settings.screenshot.auto_save {
                    let save_result = (|| -> Result<(), Box<dyn Error>> {
                        let folder = if self.settings.screenshot.save_folder.is_empty() {
                            default_save_folder()?
                        } else {
                            self.settings.screenshot.save_folder.clone()
                        };
                        save_frame_png(&frame, &folder, unix_time_ms()?)?;
                        Ok(())
                    })();
                    if let Err(error) = save_result {
                        warnings.push(format!("auto-save failed: {error}"));
                    }
                }
                if let Err(error) = self.history.push_frame(&frame) {
                    warnings.push(format!("history was not updated: {error}"));
                }
                let warning = (!warnings.is_empty()).then(|| warnings.join("\n"));
                if let Some(feedback) = self.feedback.as_mut() {
                    if let Err(error) =
                        feedback.text_copied(copied.text.chars().count(), warning.as_deref(), now())
                    {
                        eprintln!("Screenshot notification: {error}");
                    }
                }
            }
            Err(error) => self.report_error(&error.to_string()),
        }
    }

    fn send_vault(&mut self, frame: Frame) {
        let root = if self.settings.screenshot.notepad_vault.is_empty() {
            default_notepad_vault()
        } else {
            PathBuf::from(&self.settings.screenshot.notepad_vault)
        };
        let result = (|| -> Result<_, Box<dyn Error>> {
            Ok(send_frame_to_vault(
                self.clipboard.as_mut().expect("clipboard is initialized"),
                &frame,
                &root,
                unix_time_ms()?,
                RetryPolicy::default(),
                &mut |duration| std::thread::sleep(duration),
            )?)
        })();
        match result {
            Ok(copied) => {
                let warning = self
                    .history
                    .push_frame(&frame)
                    .err()
                    .map(|error| format!("history was not updated: {error}"));
                if let Some(feedback) = self.feedback.as_mut() {
                    if let Err(error) = feedback.vault_link_copied(
                        &copied.attachment.markdown,
                        warning.as_deref(),
                        now(),
                    ) {
                        eprintln!("Screenshot notification: {error}");
                    }
                }
            }
            Err(error) => self.report_error(&error.to_string()),
        }
    }

    fn finish_annotation(&mut self, commit: bool, save: bool) {
        let Some(editor) = self.annotation.take() else {
            return;
        };
        if !commit {
            return;
        }
        let result = (|| -> Result<CopiedImage, Box<dyn Error>> {
            let payload = editor.document().into_payload()?;
            let mut config = self.settings.screenshot.clone();
            config.auto_save |= save;
            let copied = complete_copy(
                self.clipboard.as_mut().expect("clipboard is initialized"),
                &payload,
                &config,
                RetryPolicy::default(),
                unix_time_ms()?,
                &mut |duration| std::thread::sleep(duration),
            )?;
            Ok(copied)
        })();
        match result {
            Ok(copied) => self.record_and_show_copied(copied),
            Err(error) => {
                self.annotation = Some(editor);
                self.report_error(&error.to_string());
            }
        }
    }

    fn report_error(&mut self, message: &str) {
        eprintln!("Screenshot: {message}");
        if let Some(feedback) = self.feedback.as_mut() {
            let _ = feedback.error(message, now());
        }
    }

    fn handle_message(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_HOTKEY => {
                self.handle_hotkey(wparam as i32);
                Some(0)
            }
            WM_SELECTION_MOUSE => {
                let event = unsafe { *(lparam as *const MouseEvent) };
                self.handle_mouse(event);
                Some(0)
            }
            WM_ANNOTATION_COMMIT => {
                self.finish_annotation(true, wparam != 0);
                Some(0)
            }
            WM_ANNOTATION_CANCEL => {
                self.finish_annotation(false, false);
                Some(0)
            }
            WM_ANNOTATION_PIN => {
                let rendered = self
                    .annotation
                    .as_ref()
                    .map(|editor| editor.document().render());
                match rendered {
                    Some(Ok(frame)) => {
                        self.pin_frame(frame);
                    }
                    Some(Err(error)) => self.report_error(&error.to_string()),
                    None => {}
                }
                Some(0)
            }
            WM_PIN_CLOSED => Some(0),
            WM_DISPLAYCHANGE => {
                if self.session.is_some() {
                    self.finish_selection();
                    self.report_error("Monitors changed during selection; try again");
                }
                Some(0)
            }
            WM_CLIPBOARDUPDATE => {
                if let Some(clipboard) = &self.clipboard {
                    clipboard.clear_if_owner_changed();
                }
                Some(0)
            }
            WM_DESTROYCLIPBOARD => {
                if let Some(clipboard) = &self.clipboard {
                    clipboard.clear();
                }
                Some(0)
            }
            WM_RENDERFORMAT => {
                if let Some(clipboard) = &self.clipboard {
                    clipboard.render_format(wparam as u32);
                }
                Some(0)
            }
            WM_RENDERALLFORMATS => {
                if let Some(clipboard) = &self.clipboard {
                    clipboard.render_all_formats();
                }
                Some(0)
            }
            WM_DESTROY => {
                self.pins.hide();
                self.overlays.hide();
                self.unregister_selection_hotkeys();
                self.unregister_global_hotkeys();
                unsafe {
                    PostQuitMessage(0);
                }
                Some(0)
            }
            _ => None,
        }
    }

    fn quit_if_done(&self) {
        if self.quit_when_idle
            && self.session.is_none()
            && self.annotation.is_none()
            && self.pins.is_empty()
        {
            unsafe {
                PostQuitMessage(0);
            }
        }
    }

    fn shutdown(&mut self) {
        self.finish_selection();
        self.pins.hide();
        self.annotation = None;
        if !self.hwnd.is_null() {
            self.unregister_global_hotkeys();
            unsafe {
                RemoveClipboardFormatListener(self.hwnd);
                if IsWindow(self.hwnd) != 0 {
                    DestroyWindow(self.hwnd);
                }
            }
        }
        self.clipboard = None;
    }
}

unsafe extern "system" fn host_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let app = APP.load(Ordering::SeqCst);
    if !app.is_null() {
        let app = unsafe { &mut *app };
        if let Some(result) = app.handle_message(message, wparam, lparam) {
            app.quit_if_done();
            return result;
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Without `one_shot`, wait for the hotkeys. With it, capture once and exit when the capture is copied or cancelled.
pub fn run_windows(one_shot: Option<OneShot>) -> Result<(), Box<dyn Error>> {
    let settings = load_settings()?;
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mut app = Box::new(WindowsApp::new(settings));
    APP.store(&mut *app, Ordering::SeqCst);
    let result = (|| -> Result<(), Box<dyn Error>> {
        app.hwnd = create_host_window()?;
        app.clipboard = Some(WindowsClipboard::new(app.hwnd)?);
        // When Helper owns the hotkeys, opening Screenshot captures once.
        let one_shot = one_shot.or_else(|| {
            app.register_global_hotkeys()
                .is_err()
                .then_some(OneShot::Image)
        });
        if unsafe { AddClipboardFormatListener(app.hwnd) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        unsafe {
            FreeConsole();
        }
        if let Some(kind) = one_shot {
            app.begin_selection(match kind {
                OneShot::Image => CaptureDestination::Image,
                OneShot::Text => CaptureDestination::Ocr,
            });
            app.quit_when_idle = true;
            app.quit_if_done();
        }
        unsafe {
            let mut message: MSG = zeroed();
            loop {
                let result = GetMessageW(&mut message, null_mut(), 0, 0);
                if result == -1 {
                    return Err(std::io::Error::last_os_error().into());
                }
                if result == 0 {
                    break;
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        Ok(())
    })();
    app.shutdown();
    APP.store(null_mut(), Ordering::SeqCst);
    result
}

fn create_host_window() -> std::io::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("LyfeOS.Screenshot.Host");
        let window_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(host_wndproc),
            hInstance: instance,
            hIcon: icon::handle(),
            hIconSm: icon::small_handle(),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassExW(&window_class);
        let title = wide("Screenshot");
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(hwnd)
        }
    }
}

pub fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

/// Where Windows itself puts screenshots.
pub(crate) fn screenshots_folder() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Screenshots, SHGetKnownFolderPath};
    unsafe {
        let mut path = null_mut();
        let result = SHGetKnownFolderPath(&FOLDERID_Screenshots, 0, null_mut(), &mut path);
        let found = (result >= 0 && !path.is_null()).then(|| {
            let length = (0..).take_while(|at| *path.add(*at) != 0).count();
            std::ffi::OsString::from_wide(std::slice::from_raw_parts(path, length)).into()
        });
        CoTaskMemFree(path.cast());
        found
    }
}

fn unix_time_ms() -> Result<i64, Box<dyn Error>> {
    Ok(i64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
    )?)
}

fn now() -> Now {
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let mut local = SYSTEMTIME::default();
    unsafe {
        GetLocalTime(&mut local);
    }
    Now {
        unix_secs,
        local_minute: local.wHour * 60 + local.wMinute,
    }
}
