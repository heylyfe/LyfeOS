//! One small tool window for apps that only need fields, a list, a row of
//! buttons and a status line (Archive, Recovery, Settings, Packages).

use super::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Controls::Dialogs as dialogs;
use windows_sys::Win32::UI::Shell as shell;

const IDC_LIST: i32 = 100;
const IDC_FIELD: i32 = 200;
const IDC_BUTTON: i32 = 300;
const WM_WAKE: u32 = ui::WM_APP + 1;
const LABEL_WIDTH: i32 = 96;

pub struct Field {
    pub label: &'static str,
    /// Shows dots instead of the text.
    pub secret: bool,
}

pub struct Spec {
    pub class: &'static str,
    pub title: &'static str,
    pub icon: IconKind,
    /// Also the smallest size, in 96-DPI pixels.
    pub size: (i32, i32),
    /// One muted line under the title bar.
    pub intro: &'static str,
    pub fields: &'static [Field],
    /// Read out as the list's name.
    pub list: &'static str,
    /// The first one is the primary button.
    pub buttons: &'static [&'static str],
    /// Starting the app again shows the open window instead of a second one.
    pub single: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The window is ready.
    Start,
    Button(usize),
    /// The person typed in a field.
    Typed(usize),
    /// Enter in a field.
    Submit(usize),
    Selected,
    /// Double click or Enter on a row.
    Open(usize),
    /// Files or folders dropped on the window.
    Files(Vec<PathBuf>),
    /// A [`Waker`] was used, at least once since the last one.
    Wake,
}

pub trait Panel {
    fn event(&mut self, view: &View, event: Event);

    /// Return `false` to keep the window open, for example to stop work first.
    fn closing(&mut self, _view: &View) -> bool {
        true
    }
}

/// Tells the window from any thread that there is something to read.
#[derive(Clone, Copy)]
pub struct Waker(isize);

impl Waker {
    pub fn wake(self) {
        unsafe {
            ui::PostMessageW(self.0 as foundation::HWND, WM_WAKE, 0, 0);
        }
    }
}

pub struct View {
    hwnd: foundation::HWND,
    intro: foundation::HWND,
    fields: Vec<(foundation::HWND, foundation::HWND)>,
    list_label: foundation::HWND,
    list: foundation::HWND,
    buttons: Vec<foundation::HWND>,
    status: foundation::HWND,
}

impl View {
    pub fn waker(&self) -> Waker {
        Waker(self.hwnd as isize)
    }

    pub fn close(&self) {
        unsafe {
            ui::PostMessageW(self.hwnd, ui::WM_CLOSE, 0, 0);
        }
    }

    pub fn field(&self, index: usize) -> String {
        window_text(self.fields[index].1)
    }

    pub fn set_field(&self, index: usize, value: &str) {
        set_text(self.fields[index].1, value);
    }

    /// Selects the text too, so typing replaces it.
    pub fn focus_field(&self, index: usize) {
        let edit = self.fields[index].1;
        focus(edit);
        unsafe {
            ui::SendMessageW(edit, controls::EM_SETSEL, 0, -1);
        }
    }

    pub fn say(&self, text: &str) {
        set_text(self.status, text);
    }

    pub fn enable(&self, button: usize, enabled: bool) {
        unsafe {
            // A disabled control keeps the keyboard focus and swallows keys.
            if !enabled && input::GetFocus() == self.buttons[button] {
                focus(self.list);
            }
            input::EnableWindow(self.buttons[button], i32::from(enabled));
        }
    }

    pub fn set_button(&self, button: usize, text: &str) {
        set_text(self.buttons[button], text);
    }

    /// Replaces the list. Each row has a label and a value on the right.
    pub fn set_rows<'a>(&self, rows: impl IntoIterator<Item = (&'a str, &'a str)>) {
        unsafe {
            ui::SendMessageW(self.list, ui::WM_SETREDRAW, 0, 0);
            ui::SendMessageW(self.list, ui::LB_RESETCONTENT, 0, 0);
            for (label, value) in rows {
                let text = wide(&format!("{}\t{value}", label.replace('\t', " ")));
                ui::SendMessageW(self.list, ui::LB_ADDSTRING, 0, text.as_ptr() as isize);
            }
            ui::SendMessageW(self.list, ui::WM_SETREDRAW, 1, 0);
            gdi::InvalidateRect(self.list, null(), 1);
        }
    }

    pub fn selected(&self) -> Option<usize> {
        usize::try_from(unsafe { ui::SendMessageW(self.list, ui::LB_GETCURSEL, 0, 0) }).ok()
    }

    pub fn select(&self, row: usize) {
        unsafe {
            ui::SendMessageW(self.list, ui::LB_SETCURSEL, row, 0);
        }
    }

    /// A yes/no question. No is the safe default.
    pub fn confirm(&self, question: &str) -> bool {
        self.ask(question, ui::MB_YESNO | ui::MB_DEFBUTTON2) == ui::IDYES
    }

    /// Yes, no, or `None` to stop altogether.
    pub fn confirm_or_cancel(&self, question: &str) -> Option<bool> {
        match self.ask(question, ui::MB_YESNOCANCEL | ui::MB_DEFBUTTON2) {
            ui::IDYES => Some(true),
            ui::IDNO => Some(false),
            _ => None,
        }
    }

    fn ask(&self, question: &str, buttons: u32) -> i32 {
        let question = wide(question);
        let title = wide(&window_text(self.hwnd));
        unsafe {
            ui::MessageBoxW(
                self.hwnd,
                question.as_ptr(),
                title.as_ptr(),
                buttons | ui::MB_ICONQUESTION,
            )
        }
    }

    /// `filter` is pairs of a name and its patterns: `[("Zip", "*.zip")]`.
    pub fn open_files(&self, title: &str, filter: &[(&str, &str)], many: bool) -> Vec<PathBuf> {
        let flags = dialogs::OFN_FILEMUSTEXIST
            | if many {
                dialogs::OFN_ALLOWMULTISELECT
            } else {
                0
            };
        self.file_dialog(title, filter, "", flags, false)
    }

    /// Asks where to save. Windows asks before an existing file is chosen.
    pub fn save_file(&self, title: &str, filter: &[(&str, &str)], name: &str) -> Option<PathBuf> {
        let flags = dialogs::OFN_OVERWRITEPROMPT;
        self.file_dialog(title, filter, name, flags, true).pop()
    }

    fn file_dialog(
        &self,
        title: &str,
        filter: &[(&str, &str)],
        name: &str,
        flags: u32,
        save: bool,
    ) -> Vec<PathBuf> {
        let title = wide(title);
        let mut patterns: Vec<u16> = Vec::new();
        for (name, pattern) in filter {
            patterns.extend(wide(name));
            patterns.extend(wide(pattern));
        }
        patterns.push(0);
        let extension = filter
            .first()
            .and_then(|(_, pattern)| pattern.strip_prefix("*."))
            .unwrap_or_default();
        let extension = wide(extension);
        let mut file = wide(name);
        file.resize(65_536, 0);
        let mut dialog = dialogs::OPENFILENAMEW {
            lStructSize: size_of::<dialogs::OPENFILENAMEW>() as u32,
            hwndOwner: self.hwnd,
            lpstrFilter: patterns.as_ptr(),
            lpstrFile: file.as_mut_ptr(),
            nMaxFile: file.len() as u32,
            lpstrTitle: title.as_ptr(),
            lpstrDefExt: extension.as_ptr(),
            Flags: flags
                | dialogs::OFN_EXPLORER
                | dialogs::OFN_PATHMUSTEXIST
                | dialogs::OFN_NOCHANGEDIR
                | dialogs::OFN_HIDEREADONLY,
            ..Default::default()
        };
        let accepted = unsafe {
            if save {
                dialogs::GetSaveFileNameW(&mut dialog)
            } else {
                dialogs::GetOpenFileNameW(&mut dialog)
            }
        };
        if accepted == 0 {
            if unsafe { dialogs::CommDlgExtendedError() } != 0 {
                self.say("Windows could not use that choice. Pick fewer files at once.");
            }
            return Vec::new();
        }
        // One path, or a folder followed by the names chosen in it.
        let mut parts = file.split(|unit| *unit == 0).map(path_from_wide);
        let first = parts.next().unwrap_or_default();
        let names: Vec<PathBuf> = parts
            .take_while(|part| !part.as_os_str().is_empty())
            .collect();
        if names.is_empty() {
            vec![first]
        } else {
            names.iter().map(|name| first.join(name)).collect()
        }
    }

    pub fn choose_folder(&self, title: &str) -> Option<PathBuf> {
        let title = wide(title);
        let info = shell::BROWSEINFOW {
            hwndOwner: self.hwnd,
            lpszTitle: title.as_ptr(),
            ulFlags: shell::BIF_RETURNONLYFSDIRS | shell::BIF_NEWDIALOGSTYLE,
            ..Default::default()
        };
        let mut path = [0u16; 260];
        unsafe {
            let item = shell::SHBrowseForFolderW(&info);
            if item.is_null() {
                return None;
            }
            let found = shell::SHGetPathFromIDListW(item, path.as_mut_ptr());
            CoTaskMemFree(item as *const c_void);
            if found == 0 {
                self.say("That folder has no path that can be used here.");
                return None;
            }
        }
        path.split(|unit| *unit == 0).next().map(path_from_wide)
    }
}

fn path_from_wide(value: &[u16]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    std::ffi::OsString::from_wide(value).into()
}

struct State {
    view: View,
    panel: RefCell<Box<dyn Panel>>,
    /// Dialogs keep handling messages while an event is still being handled;
    /// a wake that arrives then is kept for afterwards.
    missed_wake: Cell<bool>,
    size: (i32, i32),
    brushes: RefCell<Brushes>,
    font: Cell<gdi::HFONT>,
}

struct Create {
    spec: &'static Spec,
    panel: Option<Box<dyn Panel>>,
}

/// Opens the window and runs it until it is closed.
pub fn run(spec: &'static Spec, panel: Box<dyn Panel>) -> Result<(), String> {
    if spec.single {
        let class = wide(spec.class);
        let existing = unsafe { ui::FindWindowW(class.as_ptr(), null()) };
        if !existing.is_null() {
            unsafe {
                ui::ShowWindow(existing, ui::SW_RESTORE);
                ui::SetForegroundWindow(existing);
            }
            return Ok(());
        }
    }
    // The folder picker needs COM; it lives as long as the process.
    unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    }
    let class = AppClass::register(spec.class, spec.icon, Some(window_proc))?;
    let mut create = Create {
        spec,
        panel: Some(panel),
    };
    let hwnd = class.create(
        spec.title,
        spec.size.0,
        spec.size.1,
        &mut create as *mut Create as *const c_void,
    )?;
    unsafe {
        shell::DragAcceptFiles(hwnd, 1);
        if let Some(state) = state_of(hwnd) {
            state.send(Event::Start);
        }
        // The first thing to type in or press.
        input::SetFocus(ui::GetNextDlgTabItem(hwnd, null_mut(), 0));
    }
    message_loop()
}

unsafe fn state_of<'a>(hwnd: foundation::HWND) -> Option<&'a State> {
    (ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA) as *const State).as_ref()
}

impl State {
    fn new(hwnd: foundation::HWND, spec: &Spec, panel: Box<dyn Panel>) -> Self {
        let label = |text: &str| static_control(hwnd, 0, text, 0, 0, 1, 1);
        let view = View {
            hwnd,
            intro: label(spec.intro),
            fields: (IDC_FIELD..)
                .zip(spec.fields)
                .map(|(id, field)| {
                    // The label comes just before its box, so Narrator reads it.
                    let label = label(field.label);
                    let edit = edit(hwnd, id, "", 0, 0, 1, 1, false, false);
                    if field.secret {
                        unsafe {
                            ui::SendMessageW(edit, controls::EM_SETPASSWORDCHAR, 0x25CF, 0);
                        }
                    }
                    (label, edit)
                })
                .collect(),
            list_label: label(spec.list),
            list: control(
                hwnd,
                IDC_LIST,
                "ListBox",
                "",
                ui::WS_CHILD
                    | ui::WS_VISIBLE
                    | ui::WS_TABSTOP
                    | ui::WS_BORDER
                    | ui::WS_VSCROLL
                    | (ui::LBS_NOTIFY
                        | ui::LBS_NOINTEGRALHEIGHT
                        | ui::LBS_OWNERDRAWFIXED
                        | ui::LBS_HASSTRINGS) as u32,
                0,
                0,
                1,
                1,
            ),
            buttons: (IDC_BUTTON..)
                .zip(spec.buttons)
                .map(|(id, text)| button(hwnd, id, text, 0, 0, 1, 1))
                .collect(),
            status: label(""),
        };
        let state = Self {
            view,
            panel: RefCell::new(panel),
            missed_wake: Cell::new(false),
            size: spec.size,
            brushes: RefCell::new(Brushes::new()),
            font: Cell::new(null_mut()),
        };
        state.set_font();
        state
    }

    fn send(&self, event: Event) {
        let Ok(mut panel) = self.panel.try_borrow_mut() else {
            // The panel is changing its own controls, or a dialog is open.
            if event == Event::Wake {
                self.missed_wake.set(true);
            }
            return;
        };
        panel.event(&self.view, event);
        while self.missed_wake.replace(false) {
            panel.event(&self.view, Event::Wake);
        }
    }

    fn dpi(&self) -> u32 {
        unsafe { hidpi::GetDpiForWindow(self.view.hwnd) }.max(96)
    }

    fn set_font(&self) {
        let dpi = self.dpi();
        let metrics = Metrics::standard();
        let old = self
            .font
            .replace(create_font(dpi, metrics.font_body, false));
        unsafe extern "system" fn child(hwnd: foundation::HWND, font: isize) -> i32 {
            set_font(hwnd, font as gdi::HFONT);
            1
        }
        unsafe {
            ui::EnumChildWindows(self.view.hwnd, Some(child), self.font.get() as isize);
            gdi::DeleteObject(old);
            let row = Metrics::scale(metrics.control_height, dpi);
            ui::SendMessageW(self.view.list, ui::LB_SETITEMHEIGHT, 0, row as isize);
        }
    }

    fn layout(&self) {
        let mut client = foundation::RECT::default();
        unsafe {
            ui::GetClientRect(self.view.hwnd, &mut client);
        }
        let dpi = self.dpi();
        let scale = |value| Metrics::scale(value, dpi);
        let metrics = Metrics::standard();
        let (padding, gap) = (scale(metrics.window_padding), scale(metrics.gap));
        let (line, text) = (scale(metrics.control_height), scale(24));
        let width = client.right - 2 * padding;
        let place = |hwnd, x: i32, y: i32, width: i32, height: i32| unsafe {
            ui::MoveWindow(hwnd, padding + x, y, width.max(1), height.max(1), 1);
        };
        let view = &self.view;
        let mut y = padding / 2;
        place(view.intro, 0, y, width, text);
        y += text + gap;
        for (label, edit) in &view.fields {
            place(*label, 0, y, scale(LABEL_WIDTH), line);
            place(
                *edit,
                scale(LABEL_WIDTH),
                y,
                width - scale(LABEL_WIDTH),
                line,
            );
            y += line + gap;
        }
        place(view.list_label, 0, y, width, text);
        y += text;
        let status = client.bottom - padding / 2 - text;
        let buttons = status - gap - line;
        place(view.list, 0, y, width, buttons - 2 * gap - y);
        let count = view.buttons.len().max(1) as i32;
        let each = (width - (count - 1) * gap) / count;
        for (index, button) in (0..).zip(&view.buttons) {
            place(*button, index * (each + gap), buttons, each, line);
        }
        place(view.status, 0, status, width, text);
    }

    fn command(&self, id: i32, notification: u32) {
        let view = &self.view;
        match id {
            // Enter, from IsDialogMessageW.
            1 => {
                let focus = unsafe { input::GetFocus() };
                let button = view.buttons.iter().position(|button| *button == focus);
                let field = view.fields.iter().position(|(_, edit)| *edit == focus);
                if let Some(index) = button {
                    self.send(Event::Button(index));
                } else if let Some(index) = field {
                    self.send(Event::Submit(index));
                } else if let Some(row) = view.selected().filter(|_| focus == view.list) {
                    self.send(Event::Open(row));
                }
            }
            IDC_LIST if notification == ui::LBN_SELCHANGE => self.send(Event::Selected),
            IDC_LIST if notification == ui::LBN_DBLCLK => {
                if let Some(row) = view.selected() {
                    self.send(Event::Open(row));
                }
            }
            _ => {
                let index = |base: i32, count: usize| {
                    usize::try_from(id - base)
                        .ok()
                        .filter(|index| *index < count)
                };
                if let Some(index) = index(IDC_BUTTON, view.buttons.len()) {
                    if notification == ui::BN_CLICKED {
                        self.send(Event::Button(index));
                    }
                } else if let Some(index) = index(IDC_FIELD, view.fields.len()) {
                    if notification == ui::EN_CHANGE {
                        self.send(Event::Typed(index));
                    }
                }
            }
        }
    }

    fn draw(&self, item: &controls::DRAWITEMSTRUCT) {
        let brushes = self.brushes.borrow();
        if item.CtlID as i32 != IDC_LIST {
            let primary =
                item.CtlID as i32 == IDC_BUTTON && item.itemState & controls::ODS_DISABLED == 0;
            draw_button(item, &brushes, self.dpi(), primary, false);
            return;
        }
        let theme = brushes.theme();
        fill_rect(item.hDC, &item.rcItem, theme.background);
        if item.itemID == u32::MAX {
            return;
        }
        let text = unsafe {
            let row = item.itemID as usize;
            let length = ui::SendMessageW(self.view.list, ui::LB_GETTEXTLEN, row, 0).max(0);
            let mut buffer = vec![0u16; length as usize + 1];
            let copied = ui::SendMessageW(
                self.view.list,
                ui::LB_GETTEXT,
                row,
                buffer.as_mut_ptr() as isize,
            );
            String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
        };
        let (label, value) = text.split_once('\t').unwrap_or((&text, ""));
        let rect = UiRect {
            left: item.rcItem.left,
            top: item.rcItem.top,
            right: item.rcItem.right,
            bottom: item.rcItem.bottom,
        };
        let selected = item.itemState & controls::ODS_SELECTED != 0;
        let dpi = self.dpi();
        draw_table_row(item.hDC, rect, 0, label, value, selected, false, theme, dpi);
        if item.itemState & controls::ODS_FOCUS != 0 {
            let width = Metrics::scale(Metrics::standard().focus_width, dpi) + 1;
            let inner = UiRect {
                left: rect.left + width,
                top: rect.top + width,
                right: rect.right - width,
                bottom: rect.bottom - width,
            };
            draw_focus_ring(item.hDC, inner, theme, dpi, 0);
        }
    }

    fn drop_files(&self, drop: shell::HDROP) {
        let mut files = Vec::new();
        unsafe {
            for index in 0..shell::DragQueryFileW(drop, u32::MAX, null_mut(), 0) {
                let length = shell::DragQueryFileW(drop, index, null_mut(), 0);
                let mut path = vec![0u16; length as usize + 1];
                shell::DragQueryFileW(drop, index, path.as_mut_ptr(), path.len() as u32);
                files.push(path_from_wide(&path[..length as usize]));
            }
            shell::DragFinish(drop);
        }
        self.send(Event::Files(files));
    }
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.font.get());
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == ui::WM_CREATE {
        let create = &*(lparam as *const ui::CREATESTRUCTW);
        let create = &mut *(create.lpCreateParams as *mut Create);
        let Some(panel) = create.panel.take() else {
            return -1;
        };
        let state = Box::new(State::new(hwnd, create.spec, panel));
        ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, Box::into_raw(state) as isize);
        return 0;
    }
    let Some(state) = state_of(hwnd) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_SIZE => state.layout(),
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            info.ptMinTrackSize.x = Metrics::scale(state.size.0, state.dpi());
            info.ptMinTrackSize.y = Metrics::scale(state.size.1, state.dpi());
        }
        ui::WM_DPICHANGED => {
            let suggested = &*(lparam as *const foundation::RECT);
            state.set_font();
            ui::SetWindowPos(
                hwnd,
                null_mut(),
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                ui::SWP_NOZORDER | ui::SWP_NOACTIVATE,
            );
            state.layout();
        }
        ui::WM_COMMAND => state.command((wparam & 0xFFFF) as i32, (wparam >> 16) as u32),
        ui::WM_DROPFILES => state.drop_files(wparam as shell::HDROP),
        WM_WAKE => state.send(Event::Wake),
        ui::WM_DRAWITEM => {
            state.draw(&*(lparam as *const controls::DRAWITEMSTRUCT));
            return 1;
        }
        ui::WM_CTLCOLOREDIT => {
            return static_colors(&state.brushes.borrow(), wparam as gdi::HDC, true, false) as isize
        }
        ui::WM_CTLCOLORSTATIC | ui::WM_CTLCOLORLISTBOX => {
            let muted = lparam as foundation::HWND == state.view.intro;
            return static_colors(&state.brushes.borrow(), wparam as gdi::HDC, false, muted)
                as isize;
        }
        ui::WM_ERASEBKGND => {
            return erase_background(hwnd, wparam as gdi::HDC, &state.brushes.borrow()) as isize
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => {
            state.brushes.borrow_mut().refresh();
            invalidate_tree(hwnd);
        }
        ui::WM_CLOSE => {
            // An open dialog keeps the window alive.
            let close = match state.panel.try_borrow_mut() {
                Ok(mut panel) => panel.closing(&state.view),
                Err(_) => false,
            };
            if close {
                ui::DestroyWindow(hwnd);
            }
        }
        ui::WM_DESTROY => ui::PostQuitMessage(0),
        ui::WM_NCDESTROY => {
            let state = ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, 0);
            drop(Box::from_raw(state as *mut State));
            return ui::DefWindowProcW(hwnd, message, wparam, lparam);
        }
        _ => return ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
    0
}
