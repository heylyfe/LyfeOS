#![allow(unsafe_code)]

use daily_core::app::Config;
use daily_core::note_windows::{NoteWindow, NoteWindows};
use daily_core::notes::{Note, NoteColor, Notes, NotesError};
use design_tokens::ui::win32::canvas::{self, button_face, Canvas, Look, CENTER, LEFT};
use design_tokens::ui::win32::smooth::mix;
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::{colorref, Metrics, UiTheme};
use design_tokens::Rgb;
use hotkeys::Shortcut;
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
const IDC_BRING_BACK: i32 = 106;
const IDC_PUT_AWAY: i32 = 107;
const IDC_EDITOR: i32 = 300;
const IDC_SAVE: i32 = 301;
const IDC_TOPMOST: i32 = 302;
const IDC_COLOR: i32 = 310;
const IDC_INBOX: i32 = 306;
const QUICK_CAPTURE_HOTKEY_ID: i32 = 1;
const GWLP_USERDATA: i32 = -21;
const EDGE: i32 = 20;
/// A note on the wall, with the room around it.
const CARD: (i32, i32) = (196, 160);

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
    dpi: u32,
    font: gdi::HFONT,
    strong: gdi::HFONT,
    title_font: gdi::HFONT,
    small: gdi::HFONT,
}

impl Common {
    fn new(hwnd: foundation::HWND) -> Self {
        let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
        let metrics = Metrics::standard();
        Self {
            brushes: Brushes::new(),
            dpi,
            font: win32::create_font(dpi, metrics.font_body, false),
            strong: win32::create_font(dpi, 15, true),
            title_font: win32::create_font(dpi, 22, true),
            small: win32::create_font(dpi, metrics.font_small, false),
        }
    }

    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }
}

impl Drop for Common {
    fn drop(&mut self) {
        for font in [self.font, self.strong, self.title_font, self.small] {
            unsafe {
                gdi::DeleteObject(font);
            }
        }
    }
}

struct ManagerState {
    class: *const AppClass,
    notes: Notes,
    windows: NoteWindows,
    items: Vec<(Note, NoteColor)>,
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
    title: String,
    editor: foundation::HWND,
    save: foundation::HWND,
    topmost: foundation::HWND,
    colors: [foundation::HWND; 6],
    inbox: foundation::HWND,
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

    /// The controls that have words in the body font.
    fn controls(&self) -> Vec<foundation::HWND> {
        match self {
            Self::Manager(state) => vec![state.title],
            Self::Note(state) => vec![state.editor],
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
        let common = Common::new(hwnd);
        let config = Config::for_user();
        let button = |id, text| hot_button(hwnd, id, text);
        let mut state = Box::new(Self {
            class,
            notes: Notes::new(config.notes_root),
            windows: NoteWindows::new(&config.data_dir),
            items: Vec::new(),
            title: win32::edit(hwnd, IDC_TITLE, "", 0, 0, 1, 1, false, false),
            new: button(IDC_NEW, "New note"),
            list: wall_list(hwnd),
            open: button(IDC_OPEN, "Open"),
            delete: button(IDC_DELETE, "Move to trash"),
            bring_back: button(IDC_BRING_BACK, "Bring all back"),
            put_away: button(IDC_PUT_AWAY, "Put all away"),
            common,
            notice: String::new(),
        });
        let controls = [
            state.title,
            state.list,
            state.new,
            state.open,
            state.delete,
            state.bring_back,
            state.put_away,
        ];
        if controls.iter().any(|control| control.is_null()) {
            return None;
        }
        for control in controls {
            win32::set_font(control, state.common.font);
        }
        state.refresh_list(hwnd);
        Some(state)
    }

    fn refresh_list(&mut self, hwnd: foundation::HWND) {
        let chosen = self.selected_path();
        match self.notes.list() {
            Ok(items) => {
                let color = |note: &Note| self.windows.get(&note.path).color;
                self.items = items
                    .into_iter()
                    .map(|note| {
                        let color = color(&note);
                        (note, color)
                    })
                    .collect();
            }
            Err(error) => {
                self.notice = error.to_string();
                self.items.clear();
            }
        }
        unsafe {
            let ask = |what, wparam, lparam| ui::SendMessageW(self.list, what, wparam, lparam);
            let top = ask(ui::LB_GETTOPINDEX, 0, 0).max(0) as usize;
            ask(ui::WM_SETREDRAW, 0, 0);
            ask(ui::LB_RESETCONTENT, 0, 0);
            for (note, _) in &self.items {
                let title = win32::wide(&note.title);
                ask(ui::LB_ADDSTRING, 0, title.as_ptr() as isize);
            }
            let chosen = self
                .items
                .iter()
                .position(|(note, _)| Some(&note.path) == chosen.as_ref());
            if let Some(index) = chosen {
                ask(ui::LB_SETCURSEL, index, 0);
            }
            ask(ui::LB_SETTOPINDEX, top, 0);
            ask(ui::WM_SETREDRAW, 1, 0);
            let how = if self.items.is_empty() {
                ui::SW_HIDE
            } else {
                ui::SW_SHOWNA
            };
            ui::ShowWindow(self.list, how);
        }
        self.enable();
        win32::invalidate_tree(hwnd);
    }

    fn blend(&self, hwnd: foundation::HWND) {
        let theme = self.common.brushes.theme();
        canvas::blend_title_bar(hwnd, &theme);
        canvas::theme_scroll_bars(self.list, &theme);
        win32::invalidate_tree(hwnd);
    }

    /// Open and Move to trash need a chosen note.
    fn enable(&self) {
        let chosen = i32::from(self.selected_path().is_some());
        for button in [self.open, self.delete] {
            unsafe {
                if chosen == 0 && input::GetFocus() == button {
                    win32::focus(self.title);
                }
                input::EnableWindow(button, chosen);
            }
        }
    }

    /// A new note gets the next pastel, so the wall is not one colour.
    fn color_new(&self, note: &Note) {
        let pastels = &NoteColor::ALL[1..];
        let look = NoteWindow {
            color: pastels[self.items.len() % pastels.len()],
            ..Default::default()
        };
        // Only the colour is lost if this fails.
        let _ = self.windows.set(&note.path, &look);
    }

    fn selected_path(&self) -> Option<String> {
        let index = unsafe { ui::SendMessageW(self.list, ui::LB_GETCURSEL, 0, 0) };
        if index < 0 {
            return None;
        }
        self.items
            .get(index as usize)
            .map(|(note, _)| note.path.clone())
    }

    fn create_note(&mut self, hwnd: foundation::HWND) {
        let title = win32::window_text(self.title);
        match self.notes.create(&title, "") {
            Ok(note) => {
                self.color_new(&note);
                self.notice.clear();
                win32::set_text(self.title, "");
                self.refresh_list(hwnd);
                open_note(self, &note.path);
            }
            Err(error) => {
                self.notice = error.to_string();
                win32::invalidate_tree(hwnd);
            }
        }
    }

    fn quick_capture(&mut self, hwnd: foundation::HWND) {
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
                self.color_new(&note);
                self.notice.clear();
                self.refresh_list(hwnd);
                open_note(self, &note.path);
            }
            Err(error) => {
                self.notice = error;
                win32::invalidate_tree(hwnd);
            }
        }
    }

    fn open_selected(&mut self) {
        if let Some(path) = self.selected_path() {
            open_note(self, &path);
        } else {
            self.say("Choose a note first.");
        }
    }

    fn delete_selected(&mut self, hwnd: foundation::HWND) {
        let Some(path) = self.selected_path() else {
            self.say("Choose a note first.");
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
                self.notice = format!("Moved to {}", trash.display());
                // Only the look is lost if this fails, and it is not used again.
                let _ = self.windows.forget(&path);
                self.refresh_list(hwnd);
            }
            Err(error) => {
                self.notice = error.to_string();
                win32::invalidate_tree(hwnd);
            }
        }
    }

    fn say(&mut self, notice: &str) {
        self.notice = notice.into();
        unsafe {
            win32::invalidate_tree(ui::GetParent(self.list));
        }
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
        let common = Common::new(hwnd);
        let look = windows.get(&note.path);
        let surface = note_theme(look.color, common.brushes.theme()).background;
        let color_brush = unsafe { gdi::CreateSolidBrush(colorref(surface)) };
        if color_brush.is_null() {
            return None;
        }
        let state = Box::new(Self {
            class,
            path: note.path.clone(),
            notes,
            windows,
            title: note.title.clone(),
            editor: win32::page_text(hwnd, IDC_EDITOR, &note.markdown, false),
            colors: std::array::from_fn(|index| {
                let name = NoteColor::ALL[index].label();
                hot_button(hwnd, IDC_COLOR + index as i32, name)
            }),
            topmost: hot_button(hwnd, IDC_TOPMOST, "Pin"),
            save: hot_button(hwnd, IDC_SAVE, "Save"),
            inbox: hot_button(hwnd, IDC_INBOX, "Send to Inbox"),
            common,
            look,
            color_brush,
            notice: String::new(),
            _registration: registration,
        });
        let single = [state.editor, state.save, state.topmost, state.inbox];
        for control in single.iter().chain(&state.colors) {
            if control.is_null() {
                return None;
            }
            win32::set_font(*control, state.common.font);
        }
        state.name_pin();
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

    fn theme(&self) -> UiTheme {
        note_theme(self.look.color, self.common.brushes.theme())
    }

    fn name_pin(&self) {
        let name = if self.look.on_top { "Unpin" } else { "Pin" };
        win32::set_text(self.topmost, name);
    }

    fn say(&mut self, notice: String) {
        self.notice = notice;
        unsafe {
            gdi::InvalidateRect(ui::GetParent(self.editor), std::ptr::null(), 0);
        }
    }

    /// A scroll bar only when the text is longer than the paper.
    fn fit_scroll_bar(&self) {
        unsafe {
            let mut client = foundation::RECT::default();
            ui::GetClientRect(self.editor, &mut client);
            let lines = ui::SendMessageW(self.editor, controls::EM_GETLINECOUNT, 0, 0) as i32;
            let hdc = gdi::GetDC(self.editor);
            let old = gdi::SelectObject(hdc, self.common.font);
            let mut metrics = std::mem::zeroed();
            gdi::GetTextMetricsW(hdc, &mut metrics);
            gdi::SelectObject(hdc, old);
            gdi::ReleaseDC(self.editor, hdc);
            let long = lines * metrics.tmHeight > client.bottom;
            controls::ShowScrollBar(self.editor, ui::SB_VERT, i32::from(long));
        }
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
            self.say(format!("Could not remember this window: {error}"));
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
        let notice = match &result {
            Ok(()) => {
                unsafe {
                    ui::SendMessageW(self.editor, controls::EM_SETMODIFY, 0, 0);
                }
                "Saved".into()
            }
            Err(error) => error.clone(),
        };
        self.say(notice);
        result
    }

    fn set_color(&mut self, hwnd: foundation::HWND, color: NoteColor) {
        self.look.color = color;
        self.refresh_color(hwnd);
        self.remember(hwnd, true);
    }

    fn refresh_color(&mut self, hwnd: foundation::HWND) {
        let theme = self.theme();
        let brush = unsafe { gdi::CreateSolidBrush(colorref(theme.background)) };
        if brush.is_null() {
            return self.say("Windows could not make this colour.".into());
        }
        canvas::blend_title_bar(hwnd, &theme);
        canvas::theme_scroll_bars(self.editor, &theme);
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
            Ok(inbox) => self.say(format!("Copied to {inbox}")),
            Err(error) => self.say(error.to_string()),
        }
    }
}

impl Drop for NoteState {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.color_brush);
        }
    }
}

/// The wall: notes hang below each other, then in the next column.
fn wall_list(hwnd: foundation::HWND) -> foundation::HWND {
    let style = ui::WS_CHILD
        | ui::WS_TABSTOP
        | ui::WS_HSCROLL
        | (ui::LBS_OWNERDRAWFIXED
            | ui::LBS_HASSTRINGS
            | ui::LBS_MULTICOLUMN
            | ui::LBS_NOTIFY
            | ui::LBS_NOINTEGRALHEIGHT) as u32;
    win32::control(hwnd, IDC_LIST, "ListBox", "", style, 0, 0, 1, 1)
}

fn hot_button(hwnd: foundation::HWND, id: i32, text: &str) -> foundation::HWND {
    let button = win32::button(hwnd, id, text, 0, 0, 1, 1);
    canvas::watch_mouse(button);
    button
}

/// The window's colours on this paper. A pastel is light in every theme.
fn note_theme(color: NoteColor, theme: UiTheme) -> UiTheme {
    let colors = color.colors(theme);
    if color == NoteColor::Theme || theme.name == "high-contrast" {
        return UiTheme {
            background: colors.surface,
            ..theme
        };
    }
    let (paper, ink) = (colors.surface, colors.text);
    let white = Rgb {
        r: 255,
        g: 255,
        b: 255,
    };
    UiTheme {
        background: paper,
        surface: paper,
        surface_raised: mix(paper, white, 0.6),
        border: mix(paper, ink, 0.18),
        text: ink,
        text_muted: mix(paper, ink, 0.72),
        ..UiTheme::light()
    }
}

/// What a note says, without the title that is above it already.
fn preview(note: &Note) -> String {
    let mut lines = note.markdown.trim_start().lines().peekable();
    lines.next_if(|line| line.trim_start_matches('#').trim() == note.title);
    let text: Vec<_> = lines
        .map(|line| line.trim_start_matches('#').trim())
        .skip_while(|line| line.is_empty())
        .take(8)
        .collect();
    text.join("\n")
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
            manager.say(&error.to_string());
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
            440,
            &params as *const CreateParams as *const c_void,
        )
    };
    if let Err(error) = result {
        manager.say(&error);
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
    if let Some(State::Manager(manager)) = unsafe { state_of(hwnd) } {
        win32::focus(manager.title);
    }
    win32::message_loop()
}

fn open_manager(class: &AppClass) -> Result<foundation::HWND, String> {
    let params = CreateParams {
        class,
        kind: CreateKind::Manager,
    };
    let hwnd = class.create(
        "Sticky Notes",
        680,
        600,
        &params as *const CreateParams as *const c_void,
    )?;
    MANAGER.store(hwnd as usize, Ordering::Relaxed);
    take_shortcut(hwnd);
    Ok(hwnd)
}

fn take_shortcut(hwnd: foundation::HWND) {
    if let Err(keys) = hotkeys::windows::take(hwnd, QUICK_CAPTURE_HOTKEY_ID, Shortcut::QuickNote) {
        let words = format!(
            "Another app uses {keys}. New note still works, and you can pick other keys in Settings, under Shortcuts."
        );
        win32::show_error(hwnd, &words);
    }
}

fn client_of(hwnd: foundation::HWND) -> foundation::RECT {
    let mut client = foundation::RECT::default();
    unsafe {
        ui::GetClientRect(hwnd, &mut client);
    }
    client
}

fn layout(hwnd: foundation::HWND, state: &State) {
    let client = client_of(hwnd);
    let px = |value| state.common().px(value);
    let edge = px(EDGE);
    let place = |child, left: i32, top: i32, width: i32, height: i32| unsafe {
        ui::MoveWindow(child, left, top, width.max(1), height.max(1), 1);
    };
    match state {
        State::Manager(state) => {
            let (right, bottom) = (client.right - edge, client.bottom - edge);
            place(state.title, edge, edge, right - edge - px(120), px(40));
            place(state.new, right - px(112), edge, px(112), px(40));
            let wall = state.wall(hwnd);
            let width = wall.right - wall.left;
            place(
                state.list,
                wall.left,
                wall.top,
                width,
                wall.bottom - wall.top,
            );
            // Whole notes only, sharing what is left over.
            let columns = (width / px(CARD.0)).max(1);
            unsafe {
                let column = (width / columns) as usize;
                ui::SendMessageW(state.list, ui::LB_SETCOLUMNWIDTH, column, 0);
            }
            let top = bottom - px(40);
            place(state.open, edge, top, px(84), px(40));
            place(state.delete, edge + px(92), top, px(128), px(40));
            place(state.put_away, right - px(116), top, px(116), px(40));
            place(state.bring_back, right - px(244), top, px(124), px(40));
        }
        State::Note(state) => {
            let edge = px(16);
            let (right, bottom) = (client.right - edge, client.bottom - px(12));
            let save = bottom - px(36);
            let dots = save - px(40);
            let top = px(52);
            place(
                state.editor,
                edge,
                top,
                client.right - edge - px(6),
                dots - px(8) - top,
            );
            for (index, dot) in (0..).zip(&state.colors) {
                place(*dot, edge + index * px(34), dots, px(28), px(28));
            }
            place(state.topmost, right - px(72), dots - px(2), px(72), px(32));
            place(state.save, edge, save, px(72), px(36));
            place(state.inbox, edge + px(80), save, px(124), px(36));
            state.fit_scroll_bar();
        }
    }
    win32::invalidate_tree(hwnd);
}

impl ManagerState {
    /// Where the notes hang.
    fn wall(&self, hwnd: foundation::HWND) -> foundation::RECT {
        let client = client_of(hwnd);
        let px = |value| self.common.px(value);
        foundation::RECT {
            left: px(EDGE - 6),
            top: px(EDGE + 80),
            right: client.right - px(EDGE - 6),
            bottom: client.bottom - px(EDGE + 52),
        }
    }

    fn paint(&self, hwnd: foundation::HWND, canvas: &mut Canvas) {
        let theme = canvas.theme;
        let common = &self.common;
        canvas.fill(canvas.all, theme.background);
        let line = foundation::RECT {
            left: common.px(EDGE + 2),
            top: common.px(EDGE + 46),
            right: canvas.all.right - common.px(EDGE),
            bottom: common.px(EDGE + 70),
        };
        let hint;
        let notice = if self.notice.is_empty() {
            let keys = hotkeys::Saved::load().keys(Shortcut::QuickNote);
            hint = format!("{keys} makes a note from anywhere.");
            &hint
        } else {
            &self.notice
        };
        canvas.text(notice, line, common.font, theme.text_muted, LEFT);
        if self.items.is_empty() {
            let words = ("No notes yet", "Write a title at the top to start one.");
            canvas.empty_state(self.wall(hwnd), words, common.title_font, common.font);
        }
    }

    /// One note on the wall: coloured paper with a folded corner.
    fn paint_note(&self, item: &controls::DRAWITEMSTRUCT) {
        let Some((note, color)) = self.items.get(item.itemID as usize) else {
            return;
        };
        let rect = item.rcItem;
        let theme = self.common.brushes.theme();
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let Some(mut canvas) = Canvas::new(width, height, theme, self.common.dpi) else {
            return;
        };
        let px = |value| self.common.px(value);
        canvas.fill(canvas.all, theme.background);
        let paper = note_theme(*color, theme);
        let mut face = foundation::RECT {
            left: px(6),
            top: px(6),
            right: width - px(6),
            bottom: height - px(6),
        };
        let is = |state| item.itemState & state != 0;
        if is(controls::ODS_SELECTED) {
            let ring = if is(controls::ODS_FOCUS) {
                theme.focus_ring
            } else {
                theme.text_muted
            };
            let outer = win32::smooth::inset(face, -px(4));
            canvas.boxed(outer, px(16), px(2), theme.background, ring);
        }
        canvas.boxed(face, px(12), px(1), paper.background, paper.border);
        // Turned up at the corner: what is behind shows, then the fold.
        let fold = px(20) as f32;
        let (right, bottom) = (face.right as f32, face.bottom as f32);
        let corner = foundation::RECT {
            left: face.right - px(21),
            top: face.bottom - px(21),
            right: face.right + 1,
            bottom: face.bottom + 1,
        };
        // Stops at the paper's round corner, before the ring around a chosen note.
        let round = px(12) as f32;
        let edge = move |x: f32, y: f32| {
            let (dx, dy) = (x - right + round, y - bottom + round);
            let beyond = dx.max(0.0).hypot(dy.max(0.0)) - round - 1.0;
            let cut = (right - x + bottom - y - fold) / std::f32::consts::SQRT_2;
            cut.max(beyond)
        };
        canvas.shape(corner, theme.background, edge);
        canvas.shape(corner, paper.border, move |x, y| {
            let inside = (right - fold - x).max(bottom - fold - y);
            inside.max(-edge(x, y))
        });
        face = win32::smooth::inset(face, px(12));
        let title = foundation::RECT {
            bottom: face.top + px(24),
            ..face
        };
        canvas.text(&note.title, title, self.common.strong, paper.text, LEFT);
        let words = foundation::RECT {
            top: title.bottom + px(4),
            bottom: face.bottom - px(4),
            ..face
        };
        canvas.lines(&preview(note), words, self.common.small, paper.text);
        canvas.present(item.hDC, rect.left, rect.top);
    }
}

impl NoteState {
    fn paint(&self, canvas: &mut Canvas) {
        let theme = canvas.theme;
        let common = &self.common;
        canvas.fill(canvas.all, theme.background);
        let title = foundation::RECT {
            left: common.px(16),
            top: common.px(8),
            right: canvas.all.right - common.px(16),
            bottom: common.px(44),
        };
        canvas.text(&self.title, title, common.title_font, theme.text, LEFT);
        let notice = foundation::RECT {
            left: common.px(16 + 80 + 124 + 10),
            top: canvas.all.bottom - common.px(48),
            right: canvas.all.right - common.px(12),
            bottom: canvas.all.bottom - common.px(12),
        };
        canvas.text(&self.notice, notice, common.small, theme.text_muted, LEFT);
    }

    /// A drop of colour; the paper's own has a ring around it.
    fn paint_color(&self, item: &controls::DRAWITEMSTRUCT, index: usize) {
        let theme = self.theme();
        let size = item.rcItem.right - item.rcItem.left;
        let Some(mut canvas) = Canvas::new(size, size, theme, self.common.dpi) else {
            return;
        };
        canvas.fill(canvas.all, theme.background);
        let color = NoteColor::ALL[index];
        let drop = note_theme(color, self.common.brushes.theme()).background;
        let middle = (size as f32 / 2.0, size as f32 / 2.0);
        let one = canvas.px(1) as f32;
        let focused = item.itemState & controls::ODS_FOCUS != 0
            && item.itemState & controls::ODS_NOFOCUSRECT == 0;
        if focused || color == self.look.color {
            let ring = if focused {
                theme.focus_ring
            } else {
                theme.text
            };
            canvas.dot(middle, 14.0 * one, ring);
            canvas.dot(middle, 12.0 * one, theme.background);
        }
        canvas.dot(middle, 10.0 * one, mix(drop, theme.text, 0.35));
        canvas.dot(middle, 9.0 * one, drop);
        canvas.present(item.hDC, item.rcItem.left, item.rcItem.top);
    }
}

fn paint_button(item: &controls::DRAWITEMSTRUCT, state: &State) {
    let id = item.CtlID as i32;
    let common = state.common();
    let (theme, look) = match state {
        State::Manager(_) => (
            common.brushes.theme(),
            match id {
                IDC_NEW => Look::Primary,
                IDC_BRING_BACK | IDC_PUT_AWAY => Look::Quiet,
                _ => Look::Soft,
            },
        ),
        State::Note(note) => {
            let index = usize::try_from(id - IDC_COLOR).unwrap_or(usize::MAX);
            if index < note.colors.len() {
                return note.paint_color(item, index);
            }
            let quiet = id == IDC_TOPMOST && !note.look.on_top;
            (note.theme(), if quiet { Look::Quiet } else { Look::Soft })
        }
    };
    let face = button_face(item, look, 20, theme.background, theme, common.dpi);
    let Some((mut canvas, color)) = face else {
        return;
    };
    let text = win32::window_text(item.hwndItem);
    canvas.text(&text, canvas.all, common.font, color, CENTER);
    canvas.present(item.hDC, item.rcItem.left, item.rcItem.top);
}

unsafe fn state_of<'a>(hwnd: foundation::HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

unsafe fn note_control_colors(state: &NoteState, hdc: gdi::HDC) -> isize {
    let theme = state.theme();
    gdi::SetTextColor(hdc, colorref(theme.text));
    gdi::SetBkColor(hdc, colorref(theme.background));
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
            match state_of(hwnd) {
                Some(State::Note(note)) => {
                    note.refresh_color(hwnd);
                    note.restore(hwnd);
                    note.remember(hwnd, true);
                }
                Some(State::Manager(manager)) => manager.blend(hwnd),
                None => {}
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
                Some(State::Manager(_)) => (600, 460),
                _ => (320, 320),
            };
            info.ptMinTrackSize.x = Metrics::scale(width, dpi);
            info.ptMinTrackSize.y = Metrics::scale(height, dpi);
            0
        }
        changed if changed == hotkeys::windows::changed() => {
            if matches!(state_of(hwnd), Some(State::Manager(_))) {
                // Settings made sure that the new keys are free.
                let _ = hotkeys::windows::take(hwnd, QUICK_CAPTURE_HOTKEY_ID, Shortcut::QuickNote);
                gdi::InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        ui::WM_HOTKEY if wparam == QUICK_CAPTURE_HOTKEY_ID as usize => {
            if let Some(State::Manager(state)) = state_of(hwnd) {
                state.quick_capture(hwnd);
            }
            0
        }
        ui::WM_COMMAND => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let mut id = (wparam & 0xffff) as i32;
            let notification = (wparam >> 16) as u32;
            if id == ui::IDOK {
                // Enter: presses the button it is on, or does what the box is for.
                id = match ui::GetDlgCtrlID(input::GetFocus()) {
                    IDC_TITLE => IDC_NEW,
                    IDC_LIST => IDC_OPEN,
                    other => other,
                };
            }
            match state {
                State::Manager(state) => match id {
                    IDC_NEW => state.create_note(hwnd),
                    IDC_OPEN => state.open_selected(),
                    IDC_DELETE => state.delete_selected(hwnd),
                    IDC_BRING_BACK => state.bring_back(),
                    IDC_PUT_AWAY => state.put_away(),
                    IDC_LIST if notification == ui::LBN_DBLCLK => state.open_selected(),
                    IDC_LIST if notification == ui::LBN_SELCHANGE => state.enable(),
                    _ => {}
                },
                State::Note(state) => match id {
                    IDC_SAVE => {
                        let _ = state.save();
                    }
                    IDC_EDITOR if notification == ui::EN_CHANGE => state.fit_scroll_bar(),
                    IDC_INBOX => state.send_to_inbox(),
                    IDC_TOPMOST => {
                        state.look.on_top = !state.look.on_top;
                        state.name_pin();
                        state.apply_on_top(hwnd);
                        state.remember(hwnd, true);
                    }
                    IDC_COLOR..=315 => {
                        state.set_color(hwnd, NoteColor::ALL[(id - IDC_COLOR) as usize]);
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
            match state {
                State::Manager(state) if item.CtlID as i32 == IDC_LIST => state.paint_note(item),
                _ => paint_button(item, state),
            }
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
        ui::WM_CTLCOLORLISTBOX => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            state.common().brushes.background() as isize
        }
        // The colours and titles may have changed in the notes' own windows.
        ui::WM_ACTIVATE => {
            if let Some(State::Manager(state)) = state_of(hwnd) {
                if wparam & 0xffff != 0 {
                    state.refresh_list(hwnd);
                }
            }
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        ui::WM_PAINT => {
            let Some(state) = state_of(hwnd) else {
                return ui::DefWindowProcW(hwnd, message, wparam, lparam);
            };
            let mut paint = std::mem::zeroed();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            let client = client_of(hwnd);
            let theme = match state {
                State::Manager(state) => state.common.brushes.theme(),
                State::Note(note) => note.theme(),
            };
            let canvas = Canvas::new(client.right, client.bottom, theme, state.common().dpi);
            if let Some(mut canvas) = canvas {
                match state {
                    State::Manager(state) => state.paint(hwnd, &mut canvas),
                    State::Note(note) => note.paint(&mut canvas),
                }
                canvas.present(hdc, 0, 0);
            }
            gdi::EndPaint(hwnd, &paint);
            0
        }
        ui::WM_ERASEBKGND => 1,
        // Asked only while the list is made, and the one way to get more than 255 pixels.
        ui::WM_MEASUREITEM => {
            let dpi = hidpi::GetDpiForWindow(hwnd).max(96);
            (*(lparam as *mut controls::MEASUREITEMSTRUCT)).itemHeight =
                Metrics::scale(CARD.1, dpi) as u32;
            1
        }
        ui::WM_DPICHANGED => {
            if let Some(state) = state_of(hwnd) {
                let old = std::mem::replace(state.common_mut(), Common::new(hwnd));
                for control in state.controls() {
                    win32::set_font(control, state.common().font);
                }
                drop(old);
                if let State::Manager(state) = state {
                    let list = wall_list(hwnd);
                    if !list.is_null() {
                        let how = ui::SWP_NOMOVE | ui::SWP_NOSIZE | ui::SWP_NOACTIVATE;
                        ui::SetWindowPos(list, state.new, 0, 0, 0, 0, how);
                        ui::DestroyWindow(std::mem::replace(&mut state.list, list));
                        canvas::theme_scroll_bars(list, &state.common.brushes.theme());
                        state.refresh_list(hwnd);
                    }
                }
                let to = &*(lparam as *const foundation::RECT);
                let (width, height) = (to.right - to.left, to.bottom - to.top);
                let how = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
                let first = std::ptr::null_mut();
                ui::SetWindowPos(hwnd, first, to.left, to.top, width, height, how);
            }
            0
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => {
            if let Some(state) = state_of(hwnd) {
                state.common_mut().brushes.refresh();
                match state {
                    State::Note(note) => note.refresh_color(hwnd),
                    State::Manager(state) => state.blend(hwnd),
                }
            }
            0
        }
        ui::WM_DESTROY => {
            if matches!(state_of(hwnd), Some(State::Manager(_))) {
                MANAGER.store(0, Ordering::Relaxed);
                hotkeys::windows::let_go(hwnd, QUICK_CAPTURE_HOTKEY_ID);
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
