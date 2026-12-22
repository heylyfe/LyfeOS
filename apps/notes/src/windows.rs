#![allow(unsafe_code)]

use daily_core::app::Config;
use daily_core::note_windows::{NoteWindow, NoteWindows};
use daily_core::notes::{Note, Notes, NotesError};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::{colorref, Metrics};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const IDC_LIST: i32 = 100;
const IDC_TITLE: i32 = 101;
const IDC_NEW: i32 = 102;
const IDC_OPEN: i32 = 103;
const IDC_DELETE: i32 = 104;
const IDC_MANAGER_DISPLAY: i32 = 105;
const IDC_BRING_BACK: i32 = 106;
const IDC_PUT_AWAY: i32 = 107;
const IDC_EDITOR: i32 = 300;
const IDC_SAVE: i32 = 301;
const IDC_TOPMOST: i32 = 302;
const IDC_NOTE_DISPLAY: i32 = 303;
const IDC_NOTE_STATUS: i32 = 304;
const IDC_COLOR: i32 = 305;
const IDC_INBOX: i32 = 306;
const QUICK_CAPTURE_HOTKEY_ID: i32 = 1;
const GWLP_USERDATA: i32 = -21;

const CLASS_NAME: &str = "LyfeOS.Notes.Window";
/// Notes was started again: show the manager of this one.
const WM_SHOW_MANAGER: u32 = ui::WM_APP + 1;
/// Close this note, but keep it in the set that comes back.
const WM_PUT_AWAY: u32 = ui::WM_APP + 2;

/// Open notes and their windows.
static OPEN_NOTES: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());
static MANAGER: AtomicUsize = AtomicUsize::new(0);
static WINDOW_COUNT: AtomicUsize = AtomicUsize::new(0);

struct OpenRegistration(String);

impl OpenRegistration {
    fn new(path: String, hwnd: foundation::HWND) -> Option<Self> {
        let mut open = OPEN_NOTES.lock().unwrap_or_else(|error| error.into_inner());
        if open.contains_key(&path) {
            return None;
        }
        open.insert(path.clone(), hwnd as usize);
        Some(Self(path))
    }
}

impl Drop for OpenRegistration {
    fn drop(&mut self) {
        OPEN_NOTES
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.0);
    }
}

fn window_of(path: &str) -> Option<foundation::HWND> {
    let open = OPEN_NOTES.lock().unwrap_or_else(|error| error.into_inner());
    open.get(path).map(|hwnd| *hwnd as foundation::HWND)
}

struct Common {
    brushes: Brushes,
    font: gdi::HFONT,
    title_font: gdi::HFONT,
}

impl Common {
    fn new(hwnd: foundation::HWND) -> Option<Self> {
        let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
        let metrics = Metrics::standard();
        let font = win32::create_font(dpi, metrics.font_body, false);
        let title_font = win32::create_font(dpi, metrics.font_title, true);
        if font.is_null() || title_font.is_null() {
            unsafe {
                gdi::DeleteObject(font);
                gdi::DeleteObject(title_font);
            }
            return None;
        }
        Some(Self {
            brushes: Brushes::new(),
            font,
            title_font,
        })
    }
}

impl Drop for Common {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.font);
            gdi::DeleteObject(self.title_font);
        }
    }
}

struct ManagerState {
    class: *const AppClass,
    notes: Notes,
    windows: NoteWindows,
    items: Vec<Note>,
    display: foundation::HWND,
    title: foundation::HWND,
    list: foundation::HWND,
    new: foundation::HWND,
    open: foundation::HWND,
    delete: foundation::HWND,
    bring_back: foundation::HWND,
    put_away: foundation::HWND,
    common: Common,
    notice: String,
}

struct NoteState {
    class: *const AppClass,
    path: String,
    notes: Notes,
    windows: NoteWindows,
    look: NoteWindow,
    display: foundation::HWND,
    editor: foundation::HWND,
    save: foundation::HWND,
    topmost: foundation::HWND,
    color_button: foundation::HWND,
    inbox: foundation::HWND,
    status: foundation::HWND,
    common: Common,
    color_brush: gdi::HBRUSH,
    notice: String,
    _registration: OpenRegistration,
}

enum State {
    Manager(ManagerState),
    Note(NoteState),
}

impl State {
    fn common(&self) -> &Common {
        match self {
            Self::Manager(state) => &state.common,
            Self::Note(state) => &state.common,
        }
    }

    fn common_mut(&mut self) -> &mut Common {
        match self {
            Self::Manager(state) => &mut state.common,
            Self::Note(state) => &mut state.common,
        }
    }
}

enum CreateKind {
    Manager,
    Note(String),
}

struct CreateParams {
    class: *const AppClass,
    kind: CreateKind,
}

impl ManagerState {
    fn create(hwnd: foundation::HWND, class: *const AppClass) -> Option<Box<Self>> {
        let common = Common::new(hwnd)?;
        let config = Config::for_user();
        let mut state = Box::new(Self {
            class,
            notes: Notes::new(config.notes_root),
            windows: NoteWindows::new(&config.data_dir),
            items: Vec::new(),
            display: win32::static_control(hwnd, IDC_MANAGER_DISPLAY, "Sticky Notes", 0, 0, 1, 1),
            title: win32::edit(hwnd, IDC_TITLE, "", 0, 0, 1, 1, false, false),
            list: win32::listbox(hwnd, IDC_LIST, 0, 0, 1, 1),
            new: win32::button(hwnd, IDC_NEW, "New note", 0, 0, 1, 1),
            open: win32::button(hwnd, IDC_OPEN, "Open", 0, 0, 1, 1),
            delete: win32::button(hwnd, IDC_DELETE, "Move to trash", 0, 0, 1, 1),
            bring_back: win32::button(hwnd, IDC_BRING_BACK, "Bring all back", 0, 0, 1, 1),
            put_away: win32::button(hwnd, IDC_PUT_AWAY, "Put all away", 0, 0, 1, 1),
            common,
            notice: "Sticky Notes".into(),
        });
        if state.display.is_null()
            || state.title.is_null()
            || state.list.is_null()
            || state.new.is_null()
            || state.open.is_null()
            || state.delete.is_null()
            || state.bring_back.is_null()
            || state.put_away.is_null()
        {
            return None;
        }
        for control in [
            state.display,
            state.title,
            state.list,
            state.new,
            state.open,
            state.delete,
            state.bring_back,
            state.put_away,
        ] {
            win32::set_font(control, state.common.font);
        }
        win32::set_font(state.display, state.common.title_font);
        state.refresh_list();
        Some(state)
    }

    fn refresh_list(&mut self) {
        match self.notes.list() {
            Ok(items) => self.items = items,
            Err(error) => {
                self.notice = error.to_string();
                self.items.clear();
            }
        }
        unsafe {
            ui::SendMessageW(self.list, ui::LB_RESETCONTENT, 0, 0);
            for note in &self.items {
                let path = win32::wide(&note.path);
                ui::SendMessageW(self.list, ui::LB_ADDSTRING, 0, path.as_ptr() as isize);
            }
        }
        win32::set_text(self.display, &self.notice);
    }

    fn selected_path(&self) -> Option<String> {
        let index = unsafe { ui::SendMessageW(self.list, ui::LB_GETCURSEL, 0, 0) };
        if index < 0 {
            return None;
        }
        self.items.get(index as usize).map(|note| note.path.clone())
    }

    fn create_note(&mut self) {
        let title = win32::window_text(self.title);
        match self.notes.create(&title, "") {
            Ok(note) => {
                self.notice = format!("created {}", note.path);
                win32::set_text(self.title, "");
                self.refresh_list();
                open_note(self, &note.path);
            }
            Err(error) => {
                self.notice = error.to_string();
                win32::set_text(self.display, &self.notice);
            }
        }
    }

    fn quick_capture(&mut self) {
        let captured = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| format!("system clock is before the Unix epoch: {error}"))
            .and_then(|duration| {
                u64::try_from(duration.as_millis())
                    .map_err(|_| "system clock timestamp is out of range".to_owned())
            })
            .and_then(|unix_ms| {
                self.notes
                    .quick_capture(unix_ms)
                    .map_err(|error| error.to_string())
            });
        match captured {
            Ok(note) => {
                self.notice = format!("created {}", note.path);
                self.refresh_list();
                open_note(self, &note.path);
            }
            Err(error) => {
                self.notice = error;
                win32::set_text(self.display, &self.notice);
            }
        }
    }

    fn open_selected(&mut self) {
        if let Some(path) = self.selected_path() {
            open_note(self, &path);
        } else {
            self.notice = "Select a note first.".into();
            win32::set_text(self.display, &self.notice);
        }
    }

    fn delete_selected(&mut self) {
        let Some(path) = self.selected_path() else {
            self.notice = "Select a note first.".into();
            win32::set_text(self.display, &self.notice);
            return;
        };
        if let Some(hwnd) = window_of(&path) {
            // Saves what was typed, so the trash holds all of it.
            unsafe {
                ui::SendMessageW(hwnd, WM_PUT_AWAY, 0, 0);
            }
            if window_of(&path).is_some() {
                return;
            }
        }
        match self.notes.delete(&path) {
            Ok(trash) => {
                self.notice = format!("moved {path} to {}", trash.display());
                // Only the look is lost if this fails, and it is not used again.
                let _ = self.windows.forget(&path);
                self.refresh_list();
            }
            Err(error) => {
                self.notice = error.to_string();
                win32::set_text(self.display, &self.notice);
            }
        }
    }

    fn say(&mut self, notice: &str) {
        self.notice = notice.into();
        win32::set_text(self.display, &self.notice);
    }

    fn bring_back(&mut self) {
        let mut missing = Vec::new();
        for path in self.windows.open_notes() {
            if window_of(&path).is_some() {
                continue;
            }
            match self.notes.open(&path) {
                Ok(_) => open_note(self, &path),
                // Deleted or renamed outside Notes.
                Err(NotesError::NotFound(_)) => {
                    let _ = self.windows.forget(&path);
                    missing.push(path);
                }
                Err(error) => self.say(&error.to_string()),
            }
        }
        if !missing.is_empty() {
            self.say(&format!("Moved or deleted: {}", missing.join(", ")));
        }
    }

    fn put_away(&mut self) {
        let open: Vec<usize> = OPEN_NOTES
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .values()
            .copied()
            .collect();
        for hwnd in open {
            unsafe {
                ui::SendMessageW(hwnd as foundation::HWND, WM_PUT_AWAY, 0, 0);
            }
        }
    }
}

impl NoteState {
    fn create(hwnd: foundation::HWND, class: *const AppClass, path: String) -> Option<Box<Self>> {
        let config = Config::for_user();
        let notes = Notes::new(config.notes_root);
        let windows = NoteWindows::new(&config.data_dir);
        let note = notes.open(&path).ok()?;
        let registration = OpenRegistration::new(note.path.clone(), hwnd)?;
        let common = Common::new(hwnd)?;
        let look = windows.get(&note.path);
        let colors = look.color.colors(common.brushes.theme());
        let color_brush = unsafe { gdi::CreateSolidBrush(colorref(colors.surface)) };
        if color_brush.is_null() {
            return None;
        }
        let state = Box::new(Self {
            class,
            path: note.path.clone(),
            notes,
            windows,
            display: win32::static_control(hwnd, IDC_NOTE_DISPLAY, &note.title, 0, 0, 1, 1),
            editor: win32::edit(hwnd, IDC_EDITOR, &note.markdown, 0, 0, 1, 1, true, false),
            save: win32::button(hwnd, IDC_SAVE, "Save", 0, 0, 1, 1),
            topmost: win32::checkbox(hwnd, IDC_TOPMOST, "Always on top", 0, 0, 1, 1),
            color_button: win32::button(
                hwnd,
                IDC_COLOR,
                &format!("Colour: {}", look.color.label()),
                0,
                0,
                1,
                1,
            ),
            inbox: win32::button(hwnd, IDC_INBOX, "Send to Inbox", 0, 0, 1, 1),
            status: win32::static_control(hwnd, IDC_NOTE_STATUS, &note.path, 0, 0, 1, 1),
            common,
            look,
            color_brush,
            notice: String::new(),
            _registration: registration,
        });
        if state.display.is_null()
            || state.editor.is_null()
            || state.save.is_null()
            || state.topmost.is_null()
            || state.color_button.is_null()
            || state.inbox.is_null()
            || state.status.is_null()
        {
            return None;
        }
        for control in [
            state.display,
            state.editor,
            state.save,
            state.topmost,
            state.color_button,
            state.inbox,
            state.status,
        ] {
            win32::set_font(control, state.common.font);
        }
        win32::set_font(state.display, state.common.title_font);
        if state.look.on_top {
            unsafe {
                ui::SendMessageW(
                    state.topmost,
                    ui::BM_SETCHECK,
                    controls::BST_CHECKED as usize,
                    0,
                );
            }
        }
        Some(state)
    }

    /// Puts the window where it was. Windows moves it back on screen when that
    /// monitor is gone.
    fn restore(&self, hwnd: foundation::HWND) {
        unsafe {
            if let Some([left, top, right, bottom]) = self.look.place {
                let placement = ui::WINDOWPLACEMENT {
                    length: std::mem::size_of::<ui::WINDOWPLACEMENT>() as u32,
                    // The window is shown once it is complete.
                    showCmd: ui::SW_HIDE as u32,
                    rcNormalPosition: foundation::RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                    ..Default::default()
                };
                ui::SetWindowPlacement(hwnd, &placement);
            }
        }
        self.apply_on_top(hwnd);
    }

    fn apply_on_top(&self, hwnd: foundation::HWND) {
        let order = if self.look.on_top {
            ui::HWND_TOPMOST
        } else {
            ui::HWND_NOTOPMOST
        };
        let flags = ui::SWP_NOMOVE | ui::SWP_NOSIZE | ui::SWP_NOACTIVATE;
        unsafe {
            ui::SetWindowPos(hwnd, order, 0, 0, 0, 0, flags);
        }
    }

    fn remember(&mut self, hwnd: foundation::HWND, open: bool) {
        let mut placement = ui::WINDOWPLACEMENT {
            length: std::mem::size_of::<ui::WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { ui::GetWindowPlacement(hwnd, &mut placement) } != 0 {
            let place = placement.rcNormalPosition;
            self.look.place = Some([place.left, place.top, place.right, place.bottom]);
        }
        self.look.open = open;
        if let Err(error) = self.windows.set(&self.path, &self.look) {
            self.notice = format!("could not remember this window: {error}");
            win32::set_text(self.status, &self.notice);
        }
    }

    /// Saves what was typed since the last save.
    fn save_edits(&mut self) -> Result<(), String> {
        if unsafe { ui::SendMessageW(self.editor, controls::EM_GETMODIFY, 0, 0) } == 0 {
            return Ok(());
        }
        self.save()
    }

    /// Whether the window may go. Asks when the text could not be saved.
    fn close(&mut self, hwnd: foundation::HWND, comes_back: bool) -> bool {
        if let Err(error) = self.save_edits() {
            let question = win32::wide(&format!(
                "{} could not be saved: {error}\n\nClose it and lose the changes?",
                self.path
            ));
            let title = win32::wide("Notes");
            let style = ui::MB_YESNO | ui::MB_ICONWARNING | ui::MB_DEFBUTTON2;
            let answer = unsafe { ui::MessageBoxW(hwnd, question.as_ptr(), title.as_ptr(), style) };
            if answer != ui::IDYES {
                return false;
            }
        }
        self.remember(hwnd, comes_back);
        true
    }

    fn save(&mut self) -> Result<(), String> {
        let markdown = win32::window_text(self.editor);
        let result = self
            .notes
            .save(&self.path, &markdown)
            .map(|_| ())
            .map_err(|error| error.to_string());
        self.notice = match &result {
            Ok(()) => {
                unsafe {
                    ui::SendMessageW(self.editor, controls::EM_SETMODIFY, 0, 0);
                }
                format!("saved {}", self.path)
            }
            Err(error) => error.clone(),
        };
        win32::set_text(self.status, &self.notice);
        result
    }

    fn cycle_color(&mut self, hwnd: foundation::HWND) {
        self.look.color = self.look.color.next();
        win32::set_text(
            self.color_button,
            &format!("Colour: {}", self.look.color.label()),
        );
        self.refresh_color(hwnd);
        self.remember(hwnd, true);
    }

    fn refresh_color(&mut self, hwnd: foundation::HWND) {
        let colors = self.look.color.colors(self.common.brushes.theme());
        let brush = unsafe { gdi::CreateSolidBrush(colorref(colors.surface)) };
        if brush.is_null() {
            self.notice = "could not create the note colour brush".into();
            win32::set_text(self.status, &self.notice);
            return;
        }
        unsafe {
            gdi::DeleteObject(self.color_brush);
        }
        self.color_brush = brush;
        win32::invalidate_tree(hwnd);
    }

    fn send_to_inbox(&mut self) {
        if self.save().is_err() {
            return;
        }
        match self.notes.send_to_inbox(&self.path) {
            Ok(inbox) => self.notice = format!("created {inbox}; original kept"),
            Err(error) => self.notice = error.to_string(),
        }
        win32::set_text(self.status, &self.notice);
    }
}

impl Drop for NoteState {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.color_brush);
        }
    }
}

fn bring_to_front(hwnd: foundation::HWND) {
    unsafe {
        if ui::IsIconic(hwnd) != 0 {
            ui::ShowWindow(hwnd, ui::SW_RESTORE);
        }
        ui::SetForegroundWindow(hwnd);
    }
}

/// Hands over to a Notes that is already running. Two at once would open the
/// same notes twice.
fn already_running() -> bool {
    unsafe {
        let hwnd = ui::FindWindowW(win32::wide(CLASS_NAME).as_ptr(), std::ptr::null());
        if hwnd.is_null() {
            return false;
        }
        let mut process = 0;
        ui::GetWindowThreadProcessId(hwnd, &mut process);
        ui::AllowSetForegroundWindow(process);
        ui::PostMessageW(hwnd, WM_SHOW_MANAGER, 0, 0) != 0
    }
}

fn open_note(manager: &mut ManagerState, path: &str) {
    let note = match manager.notes.open(path) {
        Ok(note) => note,
        Err(error) => {
            manager.notice = error.to_string();
            win32::set_text(manager.display, &manager.notice);
            return;
        }
    };
    if let Some(hwnd) = window_of(&note.path) {
        bring_to_front(hwnd);
        return;
    }
    let params = CreateParams {
        class: manager.class,
        kind: CreateKind::Note(note.path),
    };
    let result = unsafe {
        (*manager.class).create(
            &format!("Notes · {path}"),
            340,
            420,
            &params as *const CreateParams as *const c_void,
        )
    };
    if let Err(error) = result {
        manager.notice = error;
        win32::set_text(manager.display, &manager.notice);
    }
}

pub fn run() -> Result<(), String> {
    if already_running() {
        return Ok(());
    }
    let class = AppClass::register(CLASS_NAME, IconKind::Notes, Some(window_proc))?;
    let hwnd = open_manager(&class)?;
    if let Some(State::Manager(manager)) = unsafe { state_of(hwnd) } {
        manager.bring_back();
    }
    bring_to_front(hwnd);
    win32::message_loop()
}

fn open_manager(class: &AppClass) -> Result<foundation::HWND, String> {
    let params = CreateParams {
        class,
        kind: CreateKind::Manager,
    };
    let hwnd = class.create(
        "Sticky Notes",
        560,
        500,
        &params as *const CreateParams as *const c_void,
    )?;
    MANAGER.store(hwnd as usize, Ordering::Relaxed);
    unsafe {
        if input::RegisterHotKey(
            hwnd,
            QUICK_CAPTURE_HOTKEY_ID,
            input::MOD_CONTROL | input::MOD_ALT | input::MOD_NOREPEAT,
            0x4d,
        ) == 0
        {
            win32::show_error(
                hwnd,
                "Ctrl+Alt+M is unavailable. Use New note; no other app's hotkey was changed.",
            );
        }
    }
    Ok(hwnd)
}

fn layout(hwnd: foundation::HWND, state: &State) {
    let mut client = foundation::RECT::default();
    unsafe {
        if ui::GetClientRect(hwnd, &mut client) == 0 {
            return;
        }
    }
    let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
    let scale = |value| Metrics::scale(value, dpi);
    let padding = scale(Metrics::standard().window_padding);
    let gap = scale(Metrics::standard().gap);
    let width = (client.right - client.left).max(scale(280));
    let content = width - 2 * padding;
    match state {
        State::Manager(state) => {
            let display_height = scale(48);
            let row_height = scale(40);
            unsafe {
                ui::MoveWindow(state.display, padding, padding, content, display_height, 1);
                let title_y = padding + display_height + gap;
                let new_width = scale(104);
                ui::MoveWindow(
                    state.title,
                    padding,
                    title_y,
                    content - new_width - gap,
                    row_height,
                    1,
                );
                ui::MoveWindow(
                    state.new,
                    padding + content - new_width,
                    title_y,
                    new_width,
                    row_height,
                    1,
                );
                let list_y = title_y + row_height + gap;
                let button_y = client.bottom - padding - row_height;
                ui::MoveWindow(
                    state.list,
                    padding,
                    list_y,
                    content,
                    (button_y - row_height - list_y - 2 * gap).max(scale(120)),
                    1,
                );
                let open_width = (content - gap) / 2;
                let right = padding + open_width + gap;
                let right_width = content - open_width - gap;
                let set_y = button_y - row_height - gap;
                ui::MoveWindow(state.bring_back, padding, set_y, open_width, row_height, 1);
                ui::MoveWindow(state.put_away, right, set_y, right_width, row_height, 1);
                ui::MoveWindow(state.open, padding, button_y, open_width, row_height, 1);
                ui::MoveWindow(
                    state.delete,
                    padding + open_width + gap,
                    button_y,
                    content - open_width - gap,
                    row_height,
                    1,
                );
            }
        }
        State::Note(state) => {
            let display_height = scale(44);
            let row_height = scale(40);
            let status_height = scale(24);
            unsafe {
                ui::MoveWindow(state.display, padding, padding, content, display_height, 1);
                let editor_y = padding + display_height + gap;
                let row_y = client.bottom - padding - status_height - gap - row_height;
                let color_y = row_y - row_height - gap;
                ui::MoveWindow(
                    state.editor,
                    padding,
                    editor_y,
                    content,
                    (color_y - editor_y - gap).max(scale(120)),
                    1,
                );
                let color_width = (content - gap) / 2;
                ui::MoveWindow(
                    state.color_button,
                    padding,
                    color_y,
                    color_width,
                    row_height,
                    1,
                );
                ui::MoveWindow(
                    state.inbox,
                    padding + color_width + gap,
                    color_y,
                    content - color_width - gap,
                    row_height,
                    1,
                );
                let save_width = scale(88);
                ui::MoveWindow(state.save, padding, row_y, save_width, row_height, 1);
                ui::MoveWindow(
                    state.topmost,
                    padding + save_width + gap,
                    row_y,
                    content - save_width - gap,
                    row_height,
                    1,
                );
                ui::MoveWindow(
                    state.status,
                    padding,
                    row_y + row_height + gap,
                    content,
                    status_height,
                    1,
                );
            }
        }
    }
}

unsafe fn state_of<'a>(hwnd: foundation::HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

unsafe fn note_control_colors(state: &NoteState, hdc: gdi::HDC) -> isize {
    let colors = state.look.color.colors(state.common.brushes.theme());
    gdi::SetTextColor(hdc, colorref(colors.text));
    gdi::SetBkColor(hdc, colorref(colors.surface));
    state.color_brush as isize
}

unsafe extern "system" fn window_proc(
    hwnd: foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        ui::WM_NCCREATE => {
            let create = &*(lparam as *const ui::CREATESTRUCTW);
            let params = &*(create.lpCreateParams as *const CreateParams);
            let state = match &params.kind {
                CreateKind::Manager => {
                    ManagerState::create(hwnd, params.class).map(|state| State::Manager(*state))
                }
                CreateKind::Note(path) => NoteState::create(hwnd, params.class, path.clone())
                    .map(|state| State::Note(*state)),
            };
            let Some(state) = state else {
                return 0;
            };
            ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(state)) as isize);
            WINDOW_COUNT.fetch_add(1, Ordering::Relaxed);
            1
        }
        ui::WM_CREATE => {
            if let Some(State::Note(note)) = state_of(hwnd) {
                note.restore(hwnd);
                note.remember(hwnd, true);
            }
            0
        }
        ui::WM_EXITSIZEMOVE => {
            if let Some(State::Note(note)) = state_of(hwnd) {
                note.remember(hwnd, true);
            }
            0
        }
        WM_SHOW_MANAGER => {
            let manager = MANAGER.load(Ordering::Relaxed) as foundation::HWND;
            if !manager.is_null() {
                bring_to_front(manager);
            } else if let Some(State::Note(note)) = state_of(hwnd) {
                match open_manager(&*note.class) {
                    Ok(manager) => bring_to_front(manager),
                    Err(error) => win32::show_error(hwnd, &error),
                }
            }
            0
        }
        ui::WM_CLOSE | WM_PUT_AWAY => {
            let may_close = match state_of(hwnd) {
                Some(State::Note(note)) => note.close(hwnd, message == WM_PUT_AWAY),
                _ => true,
            };
            if may_close {
                ui::DestroyWindow(hwnd);
            }
            0
        }
        // Signing out or shutting down: the open notes come back next time.
        ui::WM_ENDSESSION if wparam != 0 => {
            if let Some(State::Note(note)) = state_of(hwnd) {
                let _ = note.save_edits();
                note.remember(hwnd, true);
            }
            0
        }
        ui::WM_SIZE => {
            if let Some(state) = state_of(hwnd) {
                layout(hwnd, state);
            }
            0
        }
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            let dpi = hidpi::GetDpiForWindow(hwnd).max(96);
            let (width, height) = match state_of(hwnd) {
                Some(State::Manager(_)) => (520, 460),
                _ => (320, 400),
            };
            info.ptMinTrackSize.x = Metrics::scale(width, dpi);
            info.ptMinTrackSize.y = Metrics::scale(height, dpi);
            0
        }
        ui::WM_HOTKEY if wparam == QUICK_CAPTURE_HOTKEY_ID as usize => {
            if let Some(State::Manager(state)) = state_of(hwnd) {
                state.quick_capture();
            }
            0
        }
        ui::WM_COMMAND => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let id = (wparam & 0xffff) as i32;
            let notification = (wparam >> 16) as u32;
            match state {
                State::Manager(state) => match id {
                    IDC_NEW => state.create_note(),
                    IDC_OPEN => state.open_selected(),
                    IDC_DELETE => state.delete_selected(),
                    IDC_BRING_BACK => state.bring_back(),
                    IDC_PUT_AWAY => state.put_away(),
                    IDC_LIST if notification == ui::LBN_DBLCLK => state.open_selected(),
                    _ => {}
                },
                State::Note(state) => match id {
                    IDC_SAVE => {
                        let _ = state.save();
                    }
                    IDC_COLOR => state.cycle_color(hwnd),
                    IDC_INBOX => state.send_to_inbox(),
                    IDC_TOPMOST => {
                        state.look.on_top = ui::SendMessageW(state.topmost, ui::BM_GETCHECK, 0, 0)
                            == controls::BST_CHECKED as isize;
                        state.apply_on_top(hwnd);
                        state.remember(hwnd, true);
                    }
                    _ => {}
                },
            }
            0
        }
        ui::WM_DRAWITEM => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            let primary = item.CtlID as i32 == IDC_NEW || item.CtlID as i32 == IDC_SAVE;
            win32::draw_button(
                item,
                &state.common().brushes,
                hidpi::GetDpiForWindow(hwnd),
                primary,
                false,
            );
            1
        }
        ui::WM_CTLCOLOREDIT => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            match state {
                State::Note(note) if lparam as foundation::HWND == note.editor => {
                    note_control_colors(note, wparam as gdi::HDC)
                }
                _ => win32::static_colors(&state.common().brushes, wparam as gdi::HDC, true, false)
                    as isize,
            }
        }
        ui::WM_CTLCOLORSTATIC | ui::WM_CTLCOLORLISTBOX => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            match state {
                State::Note(note) if lparam as foundation::HWND == note.display => {
                    note_control_colors(note, wparam as gdi::HDC)
                }
                _ => win32::static_colors(&state.common().brushes, wparam as gdi::HDC, true, false)
                    as isize,
            }
        }
        ui::WM_CTLCOLORBTN => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            win32::static_colors(&state.common().brushes, wparam as gdi::HDC, false, false) as isize
        }
        ui::WM_ERASEBKGND => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            win32::erase_background(hwnd, wparam as gdi::HDC, &state.common().brushes) as isize
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => {
            if let Some(state) = state_of(hwnd) {
                state.common_mut().brushes.refresh();
                match state {
                    State::Note(note) => note.refresh_color(hwnd),
                    State::Manager(_) => win32::invalidate_tree(hwnd),
                }
            }
            0
        }
        ui::WM_DESTROY => {
            if matches!(state_of(hwnd), Some(State::Manager(_))) {
                MANAGER.store(0, Ordering::Relaxed);
                input::UnregisterHotKey(hwnd, QUICK_CAPTURE_HOTKEY_ID);
            }
            0
        }
        ui::WM_NCDESTROY => {
            let pointer = ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut State;
            if !pointer.is_null() {
                drop(Box::from_raw(pointer));
                if WINDOW_COUNT.fetch_sub(1, Ordering::Relaxed) == 1 {
                    ui::PostQuitMessage(0);
                }
            }
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
