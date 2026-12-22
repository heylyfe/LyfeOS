//! The window: the changed files on the left, one file's changes on the right.
//!
//! Both are Windows list boxes, so the keyboard and Narrator work as in any
//! list; only their rows are drawn here. Git runs on another thread.
#![allow(unsafe_code)]

use design_tokens::ui::win32::canvas::{self, button_face, Canvas, Look, CENTER, LEFT, RIGHT};
use design_tokens::ui::win32::smooth::{inset, mix};
use design_tokens::ui::win32::{self, panel, wide, AppClass, Brushes, IconKind};
use design_tokens::ui::{fonts, Metrics, UiTheme};
use design_tokens::{Rgb, TokenSet};
use review::diff::{Kind, Row};
use review::git::{find_git, Changes, File, Repo, Scope, State as FileState};
use review::notes::{Comment, Notes, Store};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{channel, Receiver, Sender};
use syntax_highlight::{highlight, Language};
use windows_sys::Win32::Foundation::{GlobalFree, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::{
    DataExchange as clipboard, Memory as memory, Ole::CF_UNICODETEXT,
};
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const CLASS: &str = "LyfeOS.Review";
const SIZE: (i32, i32) = (1180, 760);
const SMALLEST: (i32, i32) = (820, 480);
const EDGE: i32 = 24;
const KEY: i32 = 40;
/// Where the lists start.
const TOP: i32 = 128;
const FILES: i32 = 300;
const FILE: i32 = 54;
const LINE: i32 = 21;
/// Room for a line's number and its plus or minus.
const GUTTER: i32 = 76;

const IDC_FILES: i32 = 10;
const IDC_LINES: i32 = 11;
const IDC_WORDS: i32 = 12;
const IDC_COMMENT: i32 = 13;
const IDC_COPY: i32 = 14;
const IDC_TICK: i32 = 15;
const IDC_FOLDER: i32 = 16;
const IDC_CLEAR: i32 = 17;
const IDC_TAB: i32 = 20;
const IDC_LAST_TAB: i32 = IDC_TAB + 1;
const TABS: [(&str, Scope); 2] = [
    ("Not committed", Scope::Open),
    ("Whole branch", Scope::Branch),
];

/// Something came back from the other thread.
const WM_NEWS: u32 = ui::WM_APP + 1;
/// The circle of a file was clicked (`wparam`).
const WM_TICK: u32 = ui::WM_APP + 2;

/// The folder, and what changed there or why that can't be said.
type Reading = Result<(Repo, Result<Changes, String>), String>;

enum News {
    Changes(u32, Box<Reading>),
    Rows(u32, String, Result<Vec<Row>, String>),
}

struct Fonts {
    title: gdi::HFONT,
    strong: gdi::HFONT,
    body: gdi::HFONT,
    small: gdi::HFONT,
    code: gdi::HFONT,
}

impl Fonts {
    fn new(dpi: u32) -> Self {
        let metrics = Metrics::standard();
        let face = wide(fonts::MONO);
        let height = -Metrics::scale(13, dpi);
        let (kind, clear) = (
            u32::from(gdi::DEFAULT_CHARSET),
            u32::from(gdi::CLEARTYPE_QUALITY),
        );
        Self {
            title: win32::create_font(dpi, 22, true),
            strong: win32::create_font(dpi, metrics.font_body, true),
            body: win32::create_font(dpi, metrics.font_body, false),
            small: win32::create_font(dpi, metrics.font_small, false),
            code: unsafe {
                gdi::CreateFontW(
                    height,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    kind,
                    0,
                    0,
                    clear,
                    0,
                    face.as_ptr(),
                )
            },
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [self.title, self.strong, self.body, self.small, self.code] {
            unsafe { gdi::DeleteObject(font) };
        }
    }
}

struct State {
    hwnd: HWND,
    store: Store,
    /// The folders of before, shown while none is open.
    recent: Vec<String>,
    repo: Option<Repo>,
    scope: Scope,
    changes: Option<Changes>,
    /// Why there are no changes to show.
    problem: String,
    notes: Notes,
    /// The file on the right, its rows, and the same with comments.
    path: String,
    plain: Vec<Row>,
    rows: Vec<Row>,
    /// Count the questions to the other thread, so late answers are dropped.
    asked: u32,
    asked_rows: u32,
    busy: bool,
    news: Receiver<News>,
    teller: Sender<News>,
    notice: String,
    tabs: [HWND; 2],
    files: HWND,
    lines: HWND,
    words: HWND,
    comment: HWND,
    copy: HWND,
    clear: HWND,
    tick: HWND,
    folder: HWND,
    brushes: Brushes,
    fonts: Fonts,
    dpi: u32,
}

pub fn run(folder: Option<PathBuf>) -> Result<(), String> {
    let class = AppClass::register(CLASS, IconKind::Review, Some(window_proc))?;
    let hwnd = class.create("Review", SIZE.0, SIZE.1, null())?;
    if let (Some(state), Some(folder)) = (unsafe { state_of(hwnd) }, folder) {
        state.open(folder);
    }
    win32::message_loop()
}

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { ui::SendMessageW(hwnd, message, wparam, lparam) }
}

fn chosen(list: HWND) -> Option<usize> {
    usize::try_from(send(list, ui::LB_GETCURSEL, 0, 0)).ok()
}

/// Puts names in a list for screen readers. The rows are painted by us.
fn fill(list: HWND, names: &[String], choose: Option<usize>, top: usize) {
    send(list, ui::WM_SETREDRAW, 0, 0);
    send(list, ui::LB_RESETCONTENT, 0, 0);
    let bytes: usize = names.iter().map(|name| 2 * name.len() + 2).sum();
    send(list, ui::LB_INITSTORAGE, names.len(), bytes as isize);
    for name in names {
        send(list, ui::LB_ADDSTRING, 0, wide(name).as_ptr() as isize);
    }
    if let Some(index) = choose {
        send(list, ui::LB_SETCURSEL, index, 0);
    }
    send(list, ui::LB_SETTOPINDEX, top, 0);
    send(list, ui::WM_SETREDRAW, 1, 0);
    win32::invalidate_tree(list);
}

fn state_word(state: FileState) -> &'static str {
    match state {
        FileState::New => "new",
        FileState::Changed => "",
        FileState::Deleted => "deleted",
        FileState::Moved => "moved",
        FileState::Conflict => "conflict",
    }
}

fn plural(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

impl State {
    fn create(hwnd: HWND) -> Result<Box<Self>, String> {
        let store = Store::for_user()?;
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        let list = |id, sideways| {
            let how = ui::LBS_OWNERDRAWFIXED | ui::LBS_HASSTRINGS | ui::LBS_NOTIFY;
            let style = (how | ui::LBS_NOINTEGRALHEIGHT) as u32
                | ui::WS_CHILD
                | ui::WS_VISIBLE
                | ui::WS_TABSTOP
                | ui::WS_VSCROLL
                | sideways;
            win32::control(hwnd, id, "ListBox", "", style, 0, 0, 1, 1)
        };
        let button = |id, text| {
            let button = win32::button(hwnd, id, text, 0, 0, 1, 1);
            canvas::watch_mouse(button);
            button
        };
        let (teller, news) = channel();
        // Made in the order of the Tab key.
        let state = Box::new(Self {
            hwnd,
            recent: store.recent(),
            store,
            repo: None,
            scope: Scope::Open,
            changes: None,
            problem: String::new(),
            notes: Notes::default(),
            path: String::new(),
            plain: Vec::new(),
            rows: Vec::new(),
            asked: 0,
            asked_rows: 0,
            busy: false,
            news,
            teller,
            notice: String::new(),
            tabs: [0, 1].map(|index| button(IDC_TAB + index as i32, TABS[index].0)),
            files: list(IDC_FILES, 0),
            lines: list(IDC_LINES, ui::WS_HSCROLL),
            words: win32::edit(hwnd, IDC_WORDS, "", 0, 0, 1, 1, false, false),
            comment: button(IDC_COMMENT, "Add comment"),
            tick: button(IDC_TICK, "Tick off"),
            copy: button(IDC_COPY, "Copy comments"),
            clear: button(IDC_CLEAR, "Clear"),
            folder: button(IDC_FOLDER, "Other folder"),
            brushes: Brushes::new(),
            fonts: Fonts::new(dpi),
            dpi,
        });
        unsafe { SetWindowSubclass(state.files, Some(files_proc), 0, 0) };
        Ok(state)
    }

    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    fn set_look(&mut self) {
        self.brushes.refresh();
        let theme = self.brushes.theme();
        canvas::blend_title_bar(self.hwnd, &theme);
        for (list, height) in [(self.files, FILE), (self.lines, LINE)] {
            canvas::theme_scroll_bars(list, &theme);
            send(list, ui::LB_SETITEMHEIGHT, 0, self.px(height) as isize);
            win32::set_font(list, self.fonts.body);
        }
        let keys = [
            self.words,
            self.comment,
            self.tick,
            self.copy,
            self.clear,
            self.folder,
        ];
        for control in keys.into_iter().chain(self.tabs) {
            win32::set_font(control, self.fonts.body);
        }
        win32::invalidate_tree(self.hwnd);
    }

    fn say(&mut self, notice: impl Into<String>) {
        self.notice = notice.into();
        unsafe { gdi::InvalidateRect(self.hwnd, null(), 0) };
    }

    // Reading the folder.

    fn open(&mut self, folder: PathBuf) {
        self.changes = None;
        self.repo = None;
        self.asked_rows += 1;
        self.path.clear();
        self.ask_changes(folder);
        self.show();
    }

    fn ask_changes(&mut self, folder: PathBuf) {
        self.asked += 1;
        self.busy = true;
        let (asked, scope) = (self.asked, self.scope);
        self.work(move || {
            let read = || {
                let repo = Repo::open(&find_git()?, &folder)?;
                let changes = repo.changes(scope);
                Ok((repo, changes))
            };
            News::Changes(asked, Box::new(read()))
        });
    }

    fn ask_rows(&mut self, file: &File) {
        let (Some(repo), Some(changes)) = (self.repo.clone(), &self.changes) else {
            return;
        };
        self.asked_rows += 1;
        let (asked, base, file) = (self.asked_rows, changes.base.clone(), file.clone());
        self.work(move || {
            let rows = repo.read(&base, &file);
            News::Rows(asked, file.path, rows)
        });
    }

    fn work(&self, job: impl FnOnce() -> News + Send + 'static) {
        let (hwnd, teller) = (self.hwnd as isize, self.teller.clone());
        std::thread::spawn(move || {
            if teller.send(job()).is_ok() {
                unsafe { ui::PostMessageW(hwnd as HWND, WM_NEWS, 0, 0) };
            }
        });
    }

    fn hear(&mut self) {
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Changes(asked, read) if asked == self.asked => {
                    self.busy = false;
                    self.take_changes(*read);
                }
                News::Rows(asked, path, rows) if asked == self.asked_rows => {
                    self.take_rows(path, rows);
                }
                _ => {}
            }
        }
    }

    fn take_changes(&mut self, read: Reading) {
        let (repo, changes) = match read {
            Ok(read) => read,
            Err(error) => {
                self.repo = None;
                self.changes = None;
                self.notice = format!("Not opened: {error}.");
                return self.show();
            }
        };
        let first = self.repo.is_none();
        if first {
            self.notice.clear();
            match self.store.load(repo.root()) {
                Ok(notes) => self.notes = notes,
                Err(error) => {
                    // An empty list would be saved over the comments.
                    self.changes = None;
                    self.notice = format!("Not opened: {error}.");
                    return self.show();
                }
            }
            self.keep();
        }
        self.repo = Some(repo);
        match changes {
            Ok(changes) => {
                if !first && self.changes.as_ref() == Some(&changes) {
                    return;
                }
                self.problem.clear();
                self.changes = Some(changes);
            }
            Err(error) => {
                self.problem = error;
                self.changes = None;
            }
        }
        self.show();
        // The same file as before, or else the first one without a tick.
        let files = self.changed();
        let same = files.iter().position(|file| file.path == self.path);
        let fresh = files.iter().position(|file| !self.notes.is_ticked(file));
        if let Some(index) = same.or(fresh).or((!files.is_empty()).then_some(0)) {
            send(self.files, ui::LB_SETCURSEL, index, 0);
            self.choose_file();
            if first {
                win32::focus(self.files);
            }
        }
    }

    fn take_rows(&mut self, path: String, rows: Result<Vec<Row>, String>) {
        let same = path == self.path;
        self.path = path;
        self.plain = rows.unwrap_or_else(|error| {
            let text = format!("It could not be read: {error}.");
            vec![Row::new(Kind::Remark, 0, &text)]
        });
        self.fill_lines(same);
        self.enable();
        win32::invalidate_tree(self.hwnd);
    }

    fn changed(&self) -> &[File] {
        self.changes.as_ref().map_or(&[], |changes| &changes.files)
    }

    fn file(&self) -> Option<&File> {
        self.changed().get(chosen(self.files)?)
    }

    fn keep(&mut self) {
        if let Err(error) = self.store.save(&mut self.notes) {
            self.say(format!("Not done: {error}."));
        }
    }

    // What the lists show.

    /// Fits everything to what there is now.
    fn show(&mut self) {
        let names: Vec<String> = if self.repo.is_some() {
            self.changed()
                .iter()
                .map(|file| self.file_name(file))
                .collect()
        } else {
            self.recent.clone()
        };
        let old = chosen(self.files).filter(|index| *index < names.len());
        fill(self.files, &names, old, 0);
        if self.changed().is_empty() {
            self.path.clear();
            self.plain.clear();
            self.rows.clear();
            fill(self.lines, &[], None, 0);
        }
        let open = self.repo.is_some();
        let some = !self.changed().is_empty();
        let see = |control, seen: bool| unsafe {
            ui::ShowWindow(control, if seen { ui::SW_SHOWNA } else { ui::SW_HIDE });
        };
        for tab in self.tabs {
            see(tab, open);
            unsafe { gdi::InvalidateRect(tab, null(), 0) };
        }
        see(self.files, !names.is_empty() && !self.busy);
        for control in [
            self.lines,
            self.words,
            self.comment,
            self.tick,
            self.copy,
            self.clear,
        ] {
            see(control, some);
        }
        let text = if open {
            "Other folder"
        } else {
            "Choose folder"
        };
        win32::set_text(self.folder, text);
        self.enable();
        self.arrange();
        win32::invalidate_tree(self.hwnd);
    }

    fn file_name(&self, file: &File) -> String {
        let count = file
            .count
            .map(|(added, removed)| format!(", {added} added, {removed} removed"));
        let ticked = if self.notes.is_ticked(file) {
            ", ticked"
        } else {
            ""
        };
        let word = state_word(file.state);
        let word = if word.is_empty() {
            word.into()
        } else {
            format!(", {word}")
        };
        format!("{}{word}{}{ticked}", file.path, count.unwrap_or_default())
    }

    fn enable(&self) {
        let set = |control, on: bool| unsafe {
            if (input::IsWindowEnabled(control) != 0) != on {
                if !on && input::GetFocus() == control {
                    win32::focus(self.files);
                }
                input::EnableWindow(control, i32::from(on));
                gdi::InvalidateRect(control, null(), 0);
            }
        };
        let text = |control, text: &str| {
            if win32::window_text(control) != text {
                win32::set_text(control, text);
                unsafe { gdi::InvalidateRect(control, null(), 0) };
            }
        };
        let ticked = self.file().is_some_and(|file| self.notes.is_ticked(file));
        text(self.tick, if ticked { "Untick" } else { "Tick off" });
        set(self.tick, self.file().is_some());
        let count = self.notes.comments.len();
        let words = match count {
            0 => "Copy comments".into(),
            count => format!("Copy {}", plural(count, "comment")),
        };
        text(self.copy, &words);
        set(self.copy, count > 0);
        set(self.clear, count > 0);
        let row = self.row();
        let on_comment = row.is_some_and(|row| matches!(row.kind, Kind::Comment(_)));
        let words = if on_comment {
            "Remove comment"
        } else {
            "Add comment"
        };
        text(self.comment, words);
        set(self.comment, on_comment || row.is_some_and(Row::is_line));
    }

    fn row(&self) -> Option<&Row> {
        self.rows.get(chosen(self.lines)?)
    }

    fn fill_lines(&mut self, stay: bool) {
        let old = chosen(self.lines).filter(|_| stay);
        let top = send(self.lines, ui::LB_GETTOPINDEX, 0, 0).max(0) as usize;
        self.rows = self.notes.among(&self.path, &self.plain);
        let names: Vec<String> = self
            .rows
            .iter()
            .map(|row| match row.kind {
                Kind::Added => format!("Added {}: {}", row.line, row.text),
                Kind::Removed => format!("Removed {}: {}", row.line, row.text),
                Kind::Same => format!("{}: {}", row.line, row.text),
                Kind::Part => format!("From line {}, {}", row.line, row.text),
                Kind::Comment(_) => format!("Your comment: {}", row.text),
                Kind::Remark => row.text.clone(),
            })
            .collect();
        let choose = old.map(|index| index.min(names.len().saturating_sub(1)));
        fill(self.lines, &names, choose, if stay { top } else { 0 });
        let longest = self.rows.iter().max_by_key(|row| row.text.chars().count());
        let width = longest.map_or(0, |row| {
            Canvas::new(1, 1, self.brushes.theme(), self.dpi)
                .map_or(0, |canvas| canvas.text_width(&row.text, self.fonts.code))
        });
        let width = width + self.px(GUTTER + 16);
        send(self.lines, ui::LB_SETHORIZONTALEXTENT, width as usize, 0);
    }

    // What you do.

    fn choose_file(&mut self) {
        if self.repo.is_none() {
            return;
        }
        let Some(file) = self.file().cloned() else {
            return;
        };
        self.ask_rows(&file);
        self.enable();
        unsafe { gdi::InvalidateRect(self.hwnd, null(), 0) };
    }

    /// Enter on a file, or a click on a folder of before.
    fn open_chosen(&mut self) {
        if self.repo.is_some() {
            return win32::focus(self.lines);
        }
        let folder = chosen(self.files).and_then(|index| self.recent.get(index));
        if let Some(folder) = folder.map(PathBuf::from) {
            self.open(folder);
        }
    }

    fn other_folder(&mut self) {
        // First the folders of before; the button there asks for another one.
        if self.repo.is_some() {
            self.repo = None;
            self.changes = None;
            self.busy = false;
            self.asked += 1;
            self.asked_rows += 1;
            self.notice.clear();
            self.recent = self.store.recent();
            return self.show();
        }
        match panel::ask_folder(self.hwnd, "Choose a folder that uses Git") {
            Ok(Some(folder)) => self.open(folder),
            Ok(None) => {}
            Err(error) => self.say(error),
        }
    }

    fn open_tab(&mut self, index: usize) {
        let Some(root) = self.repo.as_ref().map(|repo| repo.root().to_owned()) else {
            return;
        };
        self.scope = TABS[index].1;
        self.notice.clear();
        self.ask_changes(root);
        for tab in self.tabs {
            unsafe { gdi::InvalidateRect(tab, null(), 0) };
        }
    }

    /// Looks again, for example when the agent went on.
    fn refresh(&mut self) {
        if let Some(root) = self.repo.as_ref().map(|repo| repo.root().to_owned()) {
            if !self.busy {
                self.ask_changes(root);
            }
        }
    }

    fn tick(&mut self, index: usize, go_on: bool) {
        let Some(file) = self.changed().get(index).cloned() else {
            return;
        };
        let on = !self.notes.is_ticked(&file);
        self.notes.tick(&file, on);
        self.keep();
        let count = self.changed().len();
        let next = (index + 1..count)
            .chain(0..index)
            .find(|index| !self.notes.is_ticked(&self.changed()[*index]));
        let top = send(self.files, ui::LB_GETTOPINDEX, 0, 0).max(0) as usize;
        let names: Vec<String> = self
            .changed()
            .iter()
            .map(|file| self.file_name(file))
            .collect();
        let to = if on && go_on {
            next.unwrap_or(index)
        } else {
            index
        };
        fill(self.files, &names, Some(to), top);
        // Brings it in sight when it is below.
        send(self.files, ui::LB_SETCURSEL, to, 0);
        self.choose_file();
        self.enable();
        win32::invalidate_tree(self.hwnd);
    }

    fn comment(&mut self) {
        let Some(row) = self.row().cloned() else {
            return self.say("Choose a line first.");
        };
        if let Kind::Comment(index) = row.kind {
            if index < self.notes.comments.len() {
                self.notes.comments.remove(index);
            }
        } else if row.is_line() {
            let words = win32::window_text(self.words);
            let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
            if words.is_empty() {
                win32::focus(self.words);
                return self.say("Type your comment first.");
            }
            self.notes.comments.push(Comment {
                path: self.path.clone(),
                line: row.line,
                removed: row.kind == Kind::Removed,
                text: row.text,
                words,
            });
            win32::set_text(self.words, "");
        } else {
            return self.say("Choose a line first.");
        }
        self.notice.clear();
        self.keep();
        self.fill_lines(true);
        self.enable();
        win32::focus(self.lines);
        win32::invalidate_tree(self.hwnd);
    }

    fn copy(&mut self) {
        let Some(repo) = &self.repo else {
            return;
        };
        let text = self.notes.text(&repo.name(), repo.branch.as_deref());
        match unsafe { copy_text(self.hwnd, &text) } {
            Ok(()) => self.say("Copied. Paste it to your agent."),
            Err(error) => self.say(error),
        }
    }

    fn clear(&mut self) {
        let ask = format!(
            "Remove {} for this folder?",
            plural(self.notes.comments.len(), "comment")
        );
        let how = ui::MB_OKCANCEL | ui::MB_ICONQUESTION | ui::MB_DEFBUTTON2;
        let (ask, title) = (wide(&ask), wide("Review"));
        let answer = unsafe { ui::MessageBoxW(self.hwnd, ask.as_ptr(), title.as_ptr(), how) };
        if answer == ui::IDOK {
            self.notes.comments.clear();
            self.notice.clear();
            self.keep();
            self.fill_lines(true);
            self.enable();
            win32::invalidate_tree(self.hwnd);
        }
    }

    fn command(&mut self, id: i32, notice: u32) {
        match id {
            IDC_TAB..=IDC_LAST_TAB => self.open_tab((id - IDC_TAB) as usize),
            IDC_FOLDER => self.other_folder(),
            IDC_COMMENT => self.comment(),
            IDC_COPY => self.copy(),
            IDC_CLEAR => self.clear(),
            IDC_TICK => {
                if let Some(index) = chosen(self.files) {
                    self.tick(index, true);
                }
            }
            IDC_FILES if notice == ui::LBN_SELCHANGE => {
                self.notice.clear();
                self.choose_file();
            }
            IDC_FILES if notice == ui::LBN_DBLCLK => self.open_chosen(),
            IDC_LINES if notice == ui::LBN_SELCHANGE => self.enable(),
            // Enter goes from the file to its lines, to the words, and back.
            ui::IDOK => {
                let on = unsafe { input::GetFocus() };
                if on == self.files {
                    self.open_chosen();
                } else if on == self.lines {
                    win32::focus(self.words);
                } else if on == self.words {
                    self.comment();
                }
            }
            ui::IDCANCEL if unsafe { input::GetFocus() } == self.words => {
                win32::focus(self.lines);
            }
            ui::IDCANCEL if self.repo.is_some() => win32::focus(self.files),
            _ => {}
        }
    }

    // Places and paint.

    fn client(&self) -> RECT {
        let mut rect = RECT::default();
        unsafe { ui::GetClientRect(self.hwnd, &mut rect) };
        rect
    }

    /// The two halves of the page.
    fn halves(&self) -> (RECT, RECT) {
        let (client, edge) = (self.client(), self.px(EDGE));
        let left = RECT {
            left: edge - self.px(6),
            top: self.px(if self.repo.is_some() { TOP } else { 88 }),
            right: edge + self.px(FILES),
            bottom: client.bottom - self.px(2 * EDGE + KEY - 8),
        };
        let right = RECT {
            left: left.right + self.px(16),
            right: client.right - edge,
            ..left
        };
        (left, right)
    }

    fn arrange(&self) {
        let place = |control, rect: RECT| unsafe {
            let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
            ui::MoveWindow(control, rect.left, rect.top, width.max(1), height.max(1), 1);
        };
        let px = |value| self.px(value);
        let (left, right) = self.halves();
        place(self.files, left);
        place(self.lines, inset(right, px(10)));
        let mut from = px(EDGE);
        for (tab, width) in self.tabs.into_iter().zip([124, 122]) {
            let rect = RECT {
                left: from,
                top: px(82),
                right: from + px(width),
                bottom: px(82 + 36),
            };
            place(tab, rect);
            from = rect.right + px(4);
        }
        let client = self.client();
        let bottom = client.bottom - px(EDGE - 4);
        let row = |left: i32, right: i32| RECT {
            left,
            top: bottom - px(KEY),
            right,
            bottom,
        };
        let edge = px(EDGE);
        if self.changed().is_empty() {
            return place(self.folder, row(edge, edge + px(136)));
        }
        place(self.tick, row(edge, edge + px(104)));
        place(self.folder, row(edge + px(112), edge + px(112 + 124)));
        let clear = row(client.right - edge - px(72), client.right - edge);
        let copy = row(clear.left - px(4 + 156), clear.left - px(4));
        place(self.clear, clear);
        let comment = row(copy.left - px(8 + 144), copy.left - px(8));
        place(self.copy, copy);
        place(self.comment, comment);
        place(self.words, row(right.left, comment.left - px(8)));
    }

    fn paint(&self, canvas: &mut Canvas) {
        let theme = canvas.theme;
        let px = |value| self.px(value);
        canvas.fill(canvas.all, theme.background);
        let line = |top: i32, height: i32| RECT {
            left: px(EDGE),
            top: px(top),
            right: canvas.all.right - px(EDGE),
            bottom: px(top + height),
        };
        let (title, below) = (line(18, 34), line(52, 22));
        let (left, right) = self.halves();
        let name = self.repo.as_ref().map(Repo::name);
        let name = name.unwrap_or_else(|| "Review".into());
        canvas.text(&name, title, self.fonts.title, theme.text, LEFT);
        let about = self.about();
        canvas.text(&about, below, self.fonts.small, theme.text_muted, LEFT);
        let (title, hint) = if self.busy && self.changes.is_none() {
            ("Reading the folder", "")
        } else if self.repo.is_none() {
            let hint = "It shows what an agent changed there. It never changes anything itself.";
            ("Choose a folder that uses Git", hint)
        } else if !self.problem.is_empty() {
            ("There is nothing to compare", self.problem.as_str())
        } else if self.changed().is_empty() {
            (
                "Nothing changed",
                "New changes show up here when you come back.",
            )
        } else {
            canvas.boxed(right, px(20), px(1), theme.surface, theme.border);
            return;
        };
        let beside = self.repo.is_none() && !self.recent.is_empty() && !self.busy;
        let area = RECT {
            left: if beside { right.left } else { left.left },
            ..right
        };
        canvas.empty_state(area, (title, hint), self.fonts.title, self.fonts.body);
    }

    /// The line under the title.
    fn about(&self) -> String {
        if !self.notice.is_empty() {
            return self.notice.clone();
        }
        let Some(repo) = &self.repo else {
            return String::new();
        };
        let mut about = match &repo.branch {
            Some(branch) => format!("Branch {branch}"),
            None => "No branch".into(),
        };
        if let Some(changes) = &self.changes {
            about.push_str(&format!(", compared with {}", changes.since));
            let ticked = changes
                .files
                .iter()
                .filter(|file| self.notes.is_ticked(file));
            let (ticked, all) = (ticked.count(), changes.files.len());
            match all {
                0 => {}
                all if ticked == all => about.push_str(". You ticked everything."),
                all => about.push_str(&format!(". {ticked} of {} ticked.", plural(all, "file"))),
            }
        }
        about
    }

    fn paint_file(&self, item: &controls::DRAWITEMSTRUCT, canvas: &mut Canvas) {
        let theme = canvas.theme;
        let px = |value| self.px(value);
        let is = |state| item.itemState & state != 0;
        let face = inset(canvas.all, px(2));
        if is(controls::ODS_SELECTED) {
            let focused = is(controls::ODS_FOCUS) && !is(controls::ODS_NOFOCUSRECT);
            let edge = if focused {
                theme.focus_ring
            } else {
                theme.border
            };
            canvas.boxed(face, px(12), px(1), theme.surface_raised, edge);
        }
        let index = item.itemID as usize;
        let middle = (face.top + face.bottom) / 2;
        let half = |rect: RECT| {
            let above = RECT {
                bottom: middle + px(1),
                top: middle - px(20),
                ..rect
            };
            let below = RECT {
                top: middle,
                bottom: middle + px(19),
                ..rect
            };
            (above, below)
        };
        let mut room = RECT {
            left: face.left + px(12),
            right: face.right - px(12),
            ..face
        };
        if self.repo.is_none() {
            let Some(folder) = self.recent.get(index) else {
                return;
            };
            let name = Path::new(folder)
                .file_name()
                .map(|name| name.to_string_lossy());
            let (above, below) = half(room);
            canvas.text(
                &name.unwrap_or_default(),
                above,
                self.fonts.strong,
                theme.text,
                LEFT,
            );
            return canvas.text(folder, below, self.fonts.small, theme.text_muted, LEFT);
        }
        let Some(file) = self.changed().get(index) else {
            return;
        };
        let ticked = self.notes.is_ticked(file);
        let center = ((room.left + px(10)) as f32, middle as f32);
        let ring = if ticked {
            theme.accent_fill
        } else {
            theme.text_muted
        };
        canvas.dot(center, px(10) as f32, ring);
        if ticked {
            let at = |x: f32, y: f32| (center.0 + x * px(1) as f32, center.1 + y * px(1) as f32);
            let thick = px(2) as f32;
            canvas.stroke(at(-4.0, 0.5), at(-1.0, 3.5), thick, theme.accent_text);
            canvas.stroke(at(-1.0, 3.5), at(4.5, -3.0), thick, theme.accent_text);
        } else {
            let behind = if is(controls::ODS_SELECTED) {
                theme.surface_raised
            } else {
                theme.background
            };
            canvas.dot(center, px(10) as f32 - px(2) as f32 * 0.8, behind);
        }
        room.left += px(30);
        let (above, below) = half(room);
        let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        let count = match file.count {
            Some((added, removed)) => format!("+{added} \u{2212}{removed}"),
            None => String::new(),
        };
        let word = state_word(file.state);
        canvas.text(&count, above, self.fonts.small, theme.text_muted, RIGHT);
        let place = if count.is_empty() { room } else { below };
        canvas.text(word, place, self.fonts.small, theme.text_muted, RIGHT);
        let beside = |canvas: &Canvas, rect: RECT, text: &str| RECT {
            right: rect.right - canvas.text_width(text, self.fonts.small) - px(8),
            ..rect
        };
        let color = if ticked { theme.text_muted } else { theme.text };
        let above = beside(canvas, above, &count);
        // Without a folder the name stands in the middle.
        let above = if folder.is_empty() {
            RECT {
                right: above.right.min(beside(canvas, below, word).right),
                ..room
            }
        } else {
            above
        };
        canvas.text(name, above, self.fonts.strong, color, LEFT);
        let below = beside(canvas, below, word);
        canvas.text(folder, below, self.fonts.small, theme.text_muted, LEFT);
    }

    /// `shift` is how far the list is scrolled to the side.
    fn paint_line(&self, item: &controls::DRAWITEMSTRUCT, canvas: &mut Canvas, shift: i32) {
        let theme = canvas.theme;
        let px = |value| self.px(value);
        let Some(row) = self.rows.get(item.itemID as usize) else {
            return;
        };
        let all = canvas.all;
        let is_chosen = item.itemState & controls::ODS_SELECTED != 0;
        // The ground stays in place, the words move.
        let words = RECT {
            left: px(GUTTER) - shift,
            right: all.right.max(px(GUTTER) + 1),
            ..all
        };
        match row.kind {
            Kind::Comment(_) => {
                let face = RECT {
                    left: px(GUTTER - 10),
                    top: px(1),
                    bottom: all.bottom - px(1),
                    ..all
                };
                let ink = canvas.pastel(face, 8, "butter");
                let inner = RECT {
                    left: face.left + px(10),
                    right: face.right - px(8),
                    ..all
                };
                canvas.text(&row.text, inner, self.fonts.small, ink, LEFT);
            }
            Kind::Part | Kind::Remark => {
                canvas.fill(all, theme.background);
                let text = match (row.kind, row.text.as_str()) {
                    (Kind::Remark, text) => text.to_owned(),
                    (_, "") => format!("Line {}", row.line),
                    (_, context) => format!("Line {}, in {context}", row.line),
                };
                let inner = RECT {
                    left: px(12),
                    ..all
                };
                canvas.text(&text, inner, self.fonts.small, theme.text_muted, LEFT);
            }
            Kind::Same | Kind::Added | Kind::Removed => {
                let (sign, ground) = match row.kind {
                    Kind::Added => ("+", tint(&theme, "mint")),
                    Kind::Removed => ("\u{2212}", tint(&theme, "rose")),
                    _ => ("", theme.surface),
                };
                canvas.fill(all, ground);
                self.paint_code(canvas, &row.text, words);
                // Over the words that went to the side.
                canvas.fill(
                    RECT {
                        right: px(GUTTER - 6),
                        ..all
                    },
                    ground,
                );
                let number = RECT {
                    right: px(46),
                    ..all
                };
                let small = self.fonts.small;
                canvas.text(
                    &row.line.to_string(),
                    number,
                    small,
                    theme.text_muted,
                    RIGHT,
                );
                let place = RECT {
                    left: px(54),
                    right: px(70),
                    ..all
                };
                canvas.text(sign, place, self.fonts.code, theme.text, LEFT);
            }
        }
        if is_chosen {
            let focused = item.itemState & controls::ODS_FOCUS != 0;
            let color = if focused {
                theme.focus_ring
            } else {
                theme.text_muted
            };
            canvas.fill(
                RECT {
                    right: px(4),
                    ..all
                },
                color,
            );
            canvas.fill(
                RECT {
                    bottom: px(1),
                    ..all
                },
                color,
            );
            canvas.fill(
                RECT {
                    top: all.bottom - px(1),
                    ..all
                },
                color,
            );
        }
    }

    // shortcut: each line by itself, so a comment over many lines is coloured
    // as code; colour the whole part at once if that disturbs.
    fn paint_code(&self, canvas: &mut Canvas, text: &str, mut rect: RECT) {
        let theme = canvas.theme;
        let end = rect.right;
        let language = Language::from_path(Path::new(&self.path));
        let spans = language.map(|language| highlight(language, text));
        let mut pieces: Vec<(&str, Rgb)> = Vec::new();
        for span in spans.iter().flatten() {
            let color = TokenSet::embedded().syntax_color(theme.name, span.scope.token());
            pieces.push((&text[span.start..span.end], color.unwrap_or(theme.text)));
        }
        if spans.is_none() {
            pieces.push((text, theme.text));
        }
        for (piece, color) in pieces {
            let width = canvas.text_width(piece, self.fonts.code);
            if rect.left < end && rect.left + width > 0 {
                rect.right = rect.left + width + self.px(2);
                canvas.text(piece, rect, self.fonts.code, color, LEFT);
            }
            rect.left += width;
        }
    }

    fn draw_item(&self, item: &controls::DRAWITEMSTRUCT) {
        let theme = self.brushes.theme();
        let rect = item.rcItem;
        let id = item.CtlID as i32;
        if item.CtlType == controls::ODT_BUTTON {
            let look = match id {
                IDC_TAB..=IDC_LAST_TAB if TABS[(id - IDC_TAB) as usize].1 == self.scope => {
                    Look::Primary
                }
                IDC_TAB..=IDC_LAST_TAB => Look::Quiet,
                IDC_TICK => Look::Primary,
                IDC_FOLDER if self.repo.is_none() => Look::Primary,
                IDC_FOLDER | IDC_CLEAR => Look::Quiet,
                _ => Look::Soft,
            };
            let radius = if id >= IDC_TAB { 18 } else { 20 };
            let face = button_face(item, look, radius, theme.background, theme, self.dpi);
            if let Some((mut canvas, color)) = face {
                let text = win32::window_text(item.hwndItem);
                canvas.text(&text, canvas.all, self.fonts.body, color, CENTER);
                canvas.present(item.hDC, rect.left, rect.top);
            }
            return;
        }
        // An empty list asks to paint its focus, as row -1.
        if item.itemID == u32::MAX {
            return;
        }
        let mut client = RECT::default();
        unsafe { ui::GetClientRect(item.hwndItem, &mut client) };
        let height = rect.bottom - rect.top;
        let Some(mut canvas) = Canvas::new(client.right, height, theme, self.dpi) else {
            return;
        };
        if id == IDC_FILES {
            canvas.fill(canvas.all, theme.background);
            self.paint_file(item, &mut canvas);
        } else {
            canvas.fill(canvas.all, theme.surface);
            self.paint_line(item, &mut canvas, -rect.left);
        }
        canvas.present(item.hDC, 0, rect.top);
    }
}

/// A colour behind words that stays easy to read on.
fn tint(theme: &UiTheme, name: &str) -> Rgb {
    // Rose is the stronger of the two.
    let part = match (theme.name, name) {
        ("high-contrast", _) => 0.0,
        ("light", "mint") => 0.5,
        _ => 0.2,
    };
    mix(theme.surface, canvas::palette(name), part)
}

unsafe fn copy_text(hwnd: HWND, text: &str) -> Result<(), String> {
    let text = wide(&text.replace('\n', "\r\n"));
    let size = text.len() * 2;
    let handle = memory::GlobalAlloc(memory::GMEM_MOVEABLE, size);
    let place = memory::GlobalLock(handle).cast::<u16>();
    if place.is_null() {
        GlobalFree(handle);
        return Err("There is not enough memory to copy that.".into());
    }
    place.copy_from_nonoverlapping(text.as_ptr(), text.len());
    memory::GlobalUnlock(handle);
    if clipboard::OpenClipboard(hwnd) == 0 {
        GlobalFree(handle);
        return Err("Another app is using the clipboard. Try again.".into());
    }
    clipboard::EmptyClipboard();
    // From here on Windows owns the memory, unless it refuses.
    let taken = clipboard::SetClipboardData(u32::from(CF_UNICODETEXT), handle);
    clipboard::CloseClipboard();
    if taken.is_null() {
        GlobalFree(handle);
        return Err("Windows did not take the text. Try again.".into());
    }
    Ok(())
}

unsafe fn state_of<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA) as *mut State).as_mut()
}

/// A click on a file's circle, or the space bar, ticks it.
unsafe extern "system" fn files_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    let result = DefSubclassProc(hwnd, message, wparam, lparam);
    let parent = ui::GetParent(hwnd);
    if message == ui::WM_KEYDOWN && wparam == usize::from(input::VK_SPACE) {
        if let Some(index) = chosen(hwnd) {
            ui::PostMessageW(parent, WM_TICK, index, 0);
        }
    }
    if message == ui::WM_LBUTTONUP {
        let at = send(hwnd, ui::LB_ITEMFROMPOINT, 0, lparam);
        let index = (at & 0xffff) as usize;
        let x = i32::from((lparam & 0xffff) as i16);
        let circle = x < Metrics::scale(38, GetDpiForWindow(hwnd).max(96));
        if at >> 16 == 0 && chosen(hwnd) == Some(index) {
            ui::PostMessageW(parent, WM_TICK, index, 1 + isize::from(circle));
        }
    }
    result
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == ui::WM_NCCREATE {
        return match State::create(hwnd) {
            Ok(state) => {
                ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, Box::into_raw(state) as isize);
                1
            }
            Err(error) => {
                win32::show_error(hwnd, &error);
                0
            }
        };
    }
    // Asked while the lists are made, before there is a state.
    if message == ui::WM_MEASUREITEM {
        let item = &mut *(lparam as *mut controls::MEASUREITEMSTRUCT);
        let height = if item.CtlID as i32 == IDC_FILES {
            FILE
        } else {
            LINE
        };
        item.itemHeight = Metrics::scale(height, GetDpiForWindow(hwnd).max(96)) as u32;
        return 1;
    }
    let Some(state) = state_of(hwnd) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_CREATE => {
            state.set_look();
            state.show();
        }
        ui::WM_SIZE => state.arrange(),
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            info.ptMinTrackSize.x = state.px(SMALLEST.0);
            info.ptMinTrackSize.y = state.px(SMALLEST.1);
        }
        ui::WM_ACTIVATE => {
            if wparam & 0xffff != 0 {
                state.refresh();
            }
            return ui::DefWindowProcW(hwnd, message, wparam, lparam);
        }
        ui::WM_COMMAND => state.command((wparam & 0xffff) as i32, (wparam >> 16) as u32),
        WM_NEWS => state.hear(),
        // A key, a click beside the circle, or a click on it.
        WM_TICK if state.repo.is_some() && lparam != 1 => state.tick(wparam, false),
        WM_TICK if state.repo.is_none() => state.open_chosen(),
        ui::WM_DRAWITEM => {
            state.draw_item(&*(lparam as *const controls::DRAWITEMSTRUCT));
            return 1;
        }
        ui::WM_CTLCOLOREDIT => {
            return win32::static_colors(&state.brushes, wparam as gdi::HDC, true, false) as isize;
        }
        ui::WM_CTLCOLORLISTBOX => {
            if lparam as HWND == state.files {
                return state.brushes.background() as isize;
            }
            let Rgb { r, g, b } = state.brushes.theme().surface;
            let color = u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16;
            gdi::SetDCBrushColor(wparam as gdi::HDC, color);
            return gdi::GetStockObject(gdi::DC_BRUSH) as isize;
        }
        ui::WM_PAINT => {
            let mut paint = std::mem::zeroed();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            let (client, theme) = (state.client(), state.brushes.theme());
            if let Some(mut canvas) = Canvas::new(client.right, client.bottom, theme, state.dpi) {
                state.paint(&mut canvas);
                canvas.present(hdc, 0, 0);
            }
            gdi::EndPaint(hwnd, &paint);
        }
        ui::WM_ERASEBKGND => return 1,
        ui::WM_DPICHANGED => {
            state.dpi = (wparam & 0xffff) as u32;
            state.fonts = Fonts::new(state.dpi);
            state.set_look();
            state.fill_lines(true);
            let to = &*(lparam as *const RECT);
            let (width, height) = (to.right - to.left, to.bottom - to.top);
            let how = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
            ui::SetWindowPos(hwnd, null_mut(), to.left, to.top, width, height, how);
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => state.set_look(),
        ui::WM_NCDESTROY => {
            let pointer = ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, 0) as *mut State;
            drop(Box::from_raw(pointer));
            ui::PostQuitMessage(0);
        }
        _ => return ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
    0
}
