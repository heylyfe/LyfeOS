#![allow(unsafe_code)]

use crate::draw::{redraw, start_smooth_lines, Fonts, Icon, Painter};
use crate::input::{self, Job, News, Recording};
use crate::pill::Pill;
use crate::Asked;
use automation_app::{outcomes, Prepared, Routine, Task};
use automation_macros::{
    clean_name, clock, cut_at_hotkey, find, folder, free_name, load, save, Macro, Named, Saved,
    MAX_NAME, MAX_REPEAT, SPEEDS,
};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::{colorref, Metrics};
use hotkeys::{Keys, Shortcut};
use std::fs;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Dwm as dwm;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::Com;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::Controls::Dialogs as dialogs;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as keys;
use windows_sys::Win32::UI::Shell;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const CLASS: &str = "LyfeOS.Automation.Window";
const WIDTH: i32 = 960;
const HEIGHT: i32 = 660;
const SMALLEST: (i32, i32) = (820, 520);
const RAIL: i32 = 272;

/// A thread has something for the window.
const WM_NEWS: u32 = ui::WM_APP + 1;
/// Do what was asked for by name.
const WM_PLAY: u32 = ui::WM_APP + 2;
/// Marks the name that a second `automation --play` hands over.
const PLAY_NAME: usize = 0x504C_4159;
const RECORD_NAME: usize = 0x5245_434F;

// From winuser.h; windows-sys leaves these out.
const SS_NOPREFIX: u32 = 0x80;
const SS_CENTERIMAGE: u32 = 0x200;
const SS_ENDELLIPSIS: u32 = 0x4000;
const EM_SETSEL: u32 = 0xB1;
const EM_SETLIMITTEXT: u32 = 0xC5;

const HOTKEY_RECORD: i32 = 1;
const HOTKEY_PLAY: i32 = 2;
const TIMER: usize = 1;

const IDC_STATIC: i32 = 100;
const IDC_RECORD: i32 = 101;
const IDC_NEW: i32 = 102;
const IDC_LIST: i32 = 103;
const IDC_NAME: i32 = 104;
const IDC_SAVE: i32 = 105;
const IDC_REPEAT: i32 = 106;
const IDC_PLAY: i32 = 107;
const IDC_DELETE: i32 = 108;
const IDC_TASKS: i32 = 109;
const IDC_OPEN: i32 = 110;
const IDC_COPY: i32 = 111;
const IDC_MOVE: i32 = 112;
const IDC_REMOVE: i32 = 113;
const IDC_STOP: i32 = 114;
const IDC_SPEED: i32 = 120;

/// `{keys}` are the ones that record.
const HOW: &str = "1.  Press Record. This window gets out of the way.\n\
     2.  Do the clicks and the typing once.\n\
     3.  Press {keys}, or click the box at the top of the screen.\n\n\
     Then give it a name, and play it whenever you like. Esc stops a macro that is playing.\n\n\
     Keys typed in password fields are left out. Games are left alone.";

fn how_to() -> String {
    let keys = hotkeys::Saved::load().keys(Shortcut::RecordMacro);
    HOW.replace("{keys}", &keys.to_string())
}

fn take_shortcuts(hwnd: HWND) -> [Option<Keys>; 2] {
    [
        (HOTKEY_RECORD, Shortcut::RecordMacro),
        (HOTKEY_PLAY, Shortcut::PlayMacro),
    ]
    .map(|(id, shortcut)| hotkeys::windows::take(hwnd, id, shortcut).ok())
}

enum Event {
    Input(News),
    /// How each step of a routine went, and whether all of them did.
    Ran(Vec<Option<Result<(), String>>>),
}

#[derive(Clone, PartialEq)]
enum Chosen {
    Nothing,
    /// The new recording, not saved yet.
    Draft,
    Macro(PathBuf),
    Routine(PathBuf),
}

#[derive(Clone, Copy, PartialEq)]
enum Doing {
    Nothing,
    Recording,
    Playing,
}

struct State {
    hwnd: HWND,
    home: PathBuf,
    macros: Vec<Saved<Macro>>,
    routines: Vec<Saved<Routine>>,
    draft: Option<Macro>,
    chosen: Chosen,
    /// How the steps of the chosen routine went the last time.
    went: Vec<Option<Result<(), String>>>,
    running: Option<Prepared>,

    doing: Doing,
    job: Option<Job>,
    pill: Option<Pill>,
    /// What the pill calls the playing macro.
    playing: (String, u32),
    /// Put the window back after playing.
    come_back: bool,
    asked: Option<Asked>,
    /// The name for what is being recorded, if JARVIS was told one.
    learn_as: String,
    /// Started only to play one macro.
    quit_after: bool,
    close_after: bool,
    /// To record and to play, if Windows gave them to us.
    hotkeys: [Option<Keys>; 2],

    events: Receiver<Event>,
    tell: Sender<Event>,
    /// The window changes its own fields, so nobody typed.
    filling: bool,

    record: HWND,
    new_routine: HWND,
    list: HWND,
    title: HWND,
    how: HWND,
    name_label: HWND,
    name: HWND,
    save: HWND,
    speed_label: HWND,
    speeds: Vec<HWND>,
    repeat_label: HWND,
    repeat: HWND,
    times: HWND,
    tasks: HWND,
    no_tasks: HWND,
    adders: [HWND; 3],
    remove: HWND,
    play: HWND,
    about: HWND,
    delete: HWND,
    status: HWND,

    card: RECT,
    map: RECT,
    tape: RECT,
    fields: Vec<(HWND, RECT)>,
    brushes: Brushes,
    fonts: Fonts,
}

pub fn run(asked: Option<Asked>) -> Result<(), String> {
    let class_name = win32::wide(CLASS);
    let existing = unsafe { ui::FindWindowW(class_name.as_ptr(), null()) };
    if !existing.is_null() {
        return hand_over(existing, asked);
    }
    start_smooth_lines();
    unsafe {
        // The folder picker needs COM; it lives as long as the process.
        Com::CoInitializeEx(null(), Com::COINIT_APARTMENTTHREADED as u32);
    }
    let class = AppClass::register(CLASS, IconKind::Automation, Some(window_proc))?;
    let hwnd = class.create("Automation", WIDTH, HEIGHT, null())?;
    if let (Some(asked), Some(state)) = (asked, unsafe { state(hwnd) }) {
        // What it learned stays in view; what it played does not.
        state.quit_after = matches!(asked, Asked::Play(_));
        state.asked = Some(asked);
        unsafe {
            ui::PostMessageW(hwnd, WM_PLAY, 0, 0);
        }
    }
    win32::message_loop()
}

/// Lets the window that is already open do it.
fn hand_over(existing: HWND, asked: Option<Asked>) -> Result<(), String> {
    unsafe {
        let Some(asked) = asked else {
            if ui::IsIconic(existing) != 0 {
                ui::ShowWindow(existing, ui::SW_RESTORE);
            }
            ui::SetForegroundWindow(existing);
            return Ok(());
        };
        let (what, name) = match asked {
            Asked::Play(name) => (PLAY_NAME, name),
            Asked::Record(name) => (RECORD_NAME, name),
        };
        let name: Vec<u16> = name.encode_utf16().collect();
        let data = COPYDATASTRUCT {
            dwData: what,
            cbData: (name.len() * 2) as u32,
            lpData: name.as_ptr() as *mut _,
        };
        let flags = ui::SMTO_ABORTIFHUNG;
        let (message, data) = (ui::WM_COPYDATA, &raw const data as isize);
        let mut answer = 0;
        let sent =
            ui::SendMessageTimeoutW(existing, message, 0, data, flags, 3000, &mut answer) != 0;
        (sent && answer == 1)
            .then_some(())
            .ok_or("Automation is open but did not answer".into())
    }
}

impl State {
    fn create(hwnd: HWND) -> Result<Box<Self>, String> {
        let roaming = std::env::var_os("APPDATA").ok_or("APPDATA is not set")?;
        let home = PathBuf::from(&roaming).join("LyfeOS").join("Automation");
        let child = |id, class: &str, text: &str, style| {
            win32::control(
                hwnd,
                id,
                class,
                text,
                ui::WS_CHILD | ui::WS_VISIBLE | style,
                0,
                0,
                1,
                1,
            )
        };
        let label = |text: &str| child(IDC_STATIC, "Static", text, SS_NOPREFIX);
        let line = |text: &str| {
            let style = SS_NOPREFIX | SS_ENDELLIPSIS | SS_CENTERIMAGE;
            child(IDC_STATIC, "Static", text, style)
        };
        let button = |id, text: &str| win32::button(hwnd, id, text, 0, 0, 1, 1);
        let edit = |id, style: i32, most: usize| {
            let style = ui::WS_TABSTOP | (ui::ES_AUTOHSCROLL | style) as u32;
            let edit = child(id, "Edit", "", style);
            unsafe {
                ui::SendMessageW(edit, EM_SETLIMITTEXT, most, 0);
            }
            edit
        };
        let listbox = |id, name: &str| {
            let style = ui::LBS_OWNERDRAWFIXED
                | ui::LBS_HASSTRINGS
                | ui::LBS_NOTIFY
                | ui::LBS_NOINTEGRALHEIGHT;
            let style = style as u32 | ui::WS_TABSTOP | ui::WS_VSCROLL;
            child(id, "ListBox", name, style)
        };
        // Made in the order that Tab visits them. A label comes just before
        // its field, which is how Narrator names the field.
        let record = button(IDC_RECORD, "Record");
        let new_routine = button(IDC_NEW, "New routine");
        show(line("Macros and routines"), false);
        let list = listbox(IDC_LIST, "Macros and routines");
        let title = line("Do it once, then let Automation repeat it");
        let how = label(&how_to());
        let name_label = line("Name");
        let name = edit(IDC_NAME, 0, MAX_NAME);
        let save = button(IDC_SAVE, "Save");
        let speed_label = line("Speed");
        let speeds = (0..SPEEDS.len() as i32)
            .map(|index| button(IDC_SPEED + index, ""))
            .collect();
        let repeat_label = line("Repeat");
        let repeat = edit(IDC_REPEAT, ui::ES_NUMBER, 3);
        let times = line("times");
        show(line("Steps"), false);
        let tasks = listbox(IDC_TASKS, "Steps");
        let no_tasks = label(
            "Add steps with the buttons below. They run in this order, \
             and you see all of them before anything happens.",
        );
        let adders = [
            button(IDC_OPEN, "Open a file"),
            button(IDC_COPY, "Copy a file"),
            button(IDC_MOVE, "Move a file"),
        ];
        let remove = button(IDC_REMOVE, "Remove step");
        let play = button(IDC_PLAY, "Play");
        let about = line("");
        let delete = button(IDC_DELETE, "Delete");
        let status = line("");

        let hotkeys = take_shortcuts(hwnd);
        let (tell, events) = channel();
        let mut state = Box::new(Self {
            hwnd,
            macros: Vec::new(),
            routines: Vec::new(),
            draft: None,
            chosen: Chosen::Nothing,
            went: Vec::new(),
            running: None,
            doing: Doing::Nothing,
            job: None,
            pill: None,
            playing: Default::default(),
            come_back: false,
            asked: None,
            learn_as: String::new(),
            quit_after: false,
            close_after: false,
            hotkeys,
            events,
            tell,
            filling: false,
            record,
            new_routine,
            list,
            title,
            how,
            name_label,
            name,
            save,
            speed_label,
            speeds,
            repeat_label,
            repeat,
            times,
            tasks,
            no_tasks,
            adders,
            remove,
            play,
            about,
            delete,
            status,
            card: RECT::default(),
            map: RECT::default(),
            tape: RECT::default(),
            fields: Vec::new(),
            brushes: Brushes::new(),
            fonts: Fonts::new(unsafe { GetDpiForWindow(hwnd) }.max(96)),
            home,
        });
        let (macros, mut problems) = load(&folder(roaming.as_ref()));
        let (routines, more) = load(&state.home.join("routines"));
        problems.extend(more);
        (state.macros, state.routines) = (macros, routines);
        state.chosen = match (state.macros.first(), state.routines.first()) {
            (Some(first), _) => Chosen::Macro(first.path.clone()),
            (_, Some(first)) => Chosen::Routine(first.path.clone()),
            _ => Chosen::Nothing,
        };
        state.set_fonts();
        state.refresh_theme();
        state.show_chosen();
        state.say(&problems.join("  "));
        if hotkeys[0].is_none() {
            state.say("Another app uses the keys that record. Stop a recording with the box at the top, or pick other keys in Settings.");
        }
        Ok(state)
    }

    fn painter(&self) -> Painter<'_> {
        Painter {
            theme: self.brushes.theme(),
            dpi: unsafe { GetDpiForWindow(self.hwnd) }.max(96),
            fonts: &self.fonts,
        }
    }

    fn set_fonts(&mut self) {
        self.fonts = Fonts::new(unsafe { GetDpiForWindow(self.hwnd) }.max(96));
        let paint = self.painter();
        let (entry, task) = (paint.px(56), paint.px(44));
        unsafe {
            ui::EnumChildWindows(self.hwnd, Some(set_child_font), self.fonts.body as isize);
            ui::SendMessageW(self.list, ui::LB_SETITEMHEIGHT, 0, entry as isize);
            ui::SendMessageW(self.tasks, ui::LB_SETITEMHEIGHT, 0, task as isize);
        }
        win32::set_font(self.title, self.fonts.title);
    }

    fn refresh_theme(&mut self) {
        self.brushes.refresh();
        let theme = self.brushes.theme();
        let dark = i32::from(theme.name != "light");
        let round = dwm::DWMWCP_ROUND;
        let style = if theme.name == "dark" {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        };
        let style = win32::wide(style);
        unsafe {
            let set = |what: i32, value: *const i32| {
                dwm::DwmSetWindowAttribute(self.hwnd, what as u32, value.cast(), 4);
            };
            set(dwm::DWMWA_USE_IMMERSIVE_DARK_MODE, &dark);
            set(dwm::DWMWA_WINDOW_CORNER_PREFERENCE, &round);
            for scrolls in [self.list, self.tasks] {
                controls::SetWindowTheme(scrolls, style.as_ptr(), null());
            }
        }
        win32::invalidate_tree(self.hwnd);
    }

    fn say(&self, text: &str) {
        let idle = match self.hotkeys {
            [Some(record), Some(play)] => format!("{record} records. {play} plays. Esc stops."),
            _ => String::new(),
        };
        change_text(self.status, if text.is_empty() { &idle } else { text });
    }

    // What is chosen

    fn entries(&self) -> Vec<Chosen> {
        let draft = self.draft.iter().map(|_| Chosen::Draft);
        let macros = self.macros.iter().map(|it| Chosen::Macro(it.path.clone()));
        let routines = self
            .routines
            .iter()
            .map(|it| Chosen::Routine(it.path.clone()));
        draft.chain(macros).chain(routines).collect()
    }

    fn chosen_macro(&self) -> Option<&Macro> {
        match &self.chosen {
            Chosen::Draft => self.draft.as_ref(),
            Chosen::Macro(path) => self
                .macros
                .iter()
                .find(|it| it.path == *path)
                .map(|it| &it.item),
            _ => None,
        }
    }

    fn chosen_routine(&self) -> Option<&Routine> {
        let Chosen::Routine(path) = &self.chosen else {
            return None;
        };
        let found = self.routines.iter().find(|it| it.path == *path);
        found.map(|it| &it.item)
    }

    /// Name, second line and icon of a row at the left.
    fn row(&self, entry: &Chosen) -> (String, String, Icon) {
        match entry {
            Chosen::Draft => {
                let name = self.draft.as_ref().map(|it| it.name.clone());
                (name.unwrap_or_default(), "Not saved yet".into(), Icon::Tape)
            }
            Chosen::Macro(path) => {
                let found = self.macros.iter().find(|it| it.path == *path);
                let (name, about) = found
                    .map(|it| (it.item.name.clone(), it.item.summary()))
                    .unwrap_or_default();
                (name, about, Icon::Tape)
            }
            Chosen::Routine(path) => {
                let found = self.routines.iter().find(|it| it.path == *path);
                let (name, about) = found
                    .map(|it| {
                        let about = match it.item.tasks.len() {
                            1 => "1 step".into(),
                            count => format!("{count} steps"),
                        };
                        (it.item.name.clone(), about)
                    })
                    .unwrap_or_default();
                (name, about, Icon::Steps)
            }
            Chosen::Nothing => (String::new(), String::new(), Icon::Tape),
        }
    }

    fn fill_list(&mut self) {
        let entries = self.entries();
        let names: Vec<String> = entries
            .iter()
            .map(|entry| {
                let (name, about, icon) = self.row(entry);
                let kind = if icon == Icon::Tape {
                    "macro"
                } else {
                    "routine"
                };
                format!("{name}, {kind}, {about}")
            })
            .collect();
        self.filling = true;
        fill(self.list, &names);
        let at = entries.iter().position(|entry| *entry == self.chosen);
        select(self.list, at);
        self.filling = false;
    }

    fn choose(&mut self, chosen: Chosen) {
        self.chosen = chosen;
        self.went.clear();
        self.say("");
        self.show_chosen();
    }

    /// Everything on the card, after another thing was chosen or it changed.
    fn show_chosen(&mut self) {
        self.fill_list();
        self.filling = true;
        let name = self
            .chosen_macro()
            .map(|it| it.name.clone())
            .or(self.chosen_routine().map(|it| it.name.clone()));
        win32::set_text(self.name, &name.unwrap_or_default());
        if let Some(repeat) = self.chosen_macro().map(|it| it.repeat) {
            win32::set_text(self.repeat, &repeat.to_string());
        }
        self.filling = false;
        self.fill_tasks();
        self.update_buttons();
        self.layout();
    }

    fn fill_tasks(&mut self) {
        let rows: Vec<String> = self
            .chosen_routine()
            .into_iter()
            .flat_map(|it| &it.tasks)
            .enumerate()
            .map(|(index, task)| format!("{}. {} {}", index + 1, task.text(), self.went(index)))
            .collect();
        let last = selected(self.tasks);
        self.filling = true;
        fill(self.tasks, &rows);
        select(self.tasks, last.filter(|at| *at < rows.len()));
        self.filling = false;
    }

    fn went(&self, index: usize) -> &'static str {
        match self.went.get(index) {
            Some(Some(Ok(()))) => "Done",
            Some(Some(Err(_))) => "Failed",
            Some(None) => "Did not run",
            None => "",
        }
    }

    fn update_buttons(&self) {
        let what = self.chosen_macro();
        for (hwnd, speed) in self.speeds.iter().zip(SPEEDS) {
            let on = what.is_some_and(|it| it.speed == speed);
            let name = match speed {
                50 => "Half speed",
                100 => "Normal speed",
                200 => "2 times faster",
                _ => "4 times faster",
            };
            let name = if on {
                format!("{name}, chosen")
            } else {
                name.to_owned()
            };
            change_text(*hwnd, &name);
            redraw(*hwnd);
        }
        let routine = self.chosen_routine();
        let running = self.running.is_some();
        let label = match (routine, running) {
            (_, true) => "Stop",
            (Some(_), _) => "Run",
            _ => "Play",
        };
        change_text(self.play, label);
        let draft = self.chosen == Chosen::Draft;
        change_text(self.save, if draft { "Save" } else { "Rename" });
        change_text(self.delete, if draft { "Discard" } else { "Delete" });
        let typed = win32::window_text(self.name);
        let named = what.map(Named::name).or(routine.map(Named::name));
        enable(self.save, draft || named.is_some_and(|name| name != typed));
        let ready = routine.is_none_or(|it| !it.tasks.is_empty());
        enable(self.play, running || ready);
        for adder in self.adders {
            enable(adder, !running && routine.is_some_and(Routine::has_room));
        }
        enable(self.remove, !running && selected(self.tasks).is_some());
        enable(self.delete, !running);
        enable(self.record, !running);
        redraw(self.play);
        let about = match what {
            Some(_) if draft => "Save it to let JARVIS play it too.".to_owned(),
            Some(it) => format!("Or tell JARVIS: play macro {}", it.name),
            None => String::new(),
        };
        change_text(self.about, &about);
    }

    // Saving

    fn macro_folder(&self) -> PathBuf {
        self.home.join("macros")
    }

    fn new_path(folder: PathBuf) -> PathBuf {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        folder.join(format!("{}.json", now.unwrap_or_default().as_millis()))
    }

    /// The typed name, if nothing else has it.
    fn typed_name(&self) -> Result<String, String> {
        let name = clean_name(&win32::window_text(self.name))?;
        let is_macro = self.chosen_macro().is_some();
        let same = |path: &PathBuf| {
            self.chosen == Chosen::Macro(path.clone())
                || self.chosen == Chosen::Routine(path.clone())
        };
        let taken = if is_macro {
            find(&self.macros, &name).is_some_and(|it| !same(&it.path))
        } else {
            find(&self.routines, &name).is_some_and(|it| !same(&it.path))
        };
        if taken {
            Err(format!(
                "There is already one called {name}. Pick another name."
            ))
        } else {
            Ok(name)
        }
    }

    /// Saves the new recording, or gives something saved its new name.
    fn save_name(&mut self) -> bool {
        let saved = self.typed_name().and_then(|name| {
            match self.chosen.clone() {
                Chosen::Draft => {
                    let Some(mut draft) = self.draft.clone() else {
                        return Ok(name);
                    };
                    draft.name = name.clone();
                    let path = Self::new_path(self.macro_folder());
                    save(&path, &draft)?;
                    self.draft = None;
                    self.chosen = Chosen::Macro(path.clone());
                    self.macros.push(Saved { path, item: draft });
                }
                Chosen::Macro(_) => self.change_macro(|it| it.name = name.clone())?,
                Chosen::Routine(_) => self.change_routine(|it| it.name = name.clone())?,
                Chosen::Nothing => {}
            }
            Ok(name)
        });
        self.macros.sort_by_key(|it| it.item.name.to_lowercase());
        self.routines.sort_by_key(|it| it.item.name.to_lowercase());
        match saved {
            Ok(name) => {
                self.show_chosen();
                self.say(&format!("{name} is saved."));
                win32::focus(self.play);
                true
            }
            Err(error) => {
                self.say(&error);
                win32::focus(self.name);
                false
            }
        }
    }

    /// Changes the chosen macro, and its file if it has one.
    fn change_macro(&mut self, change: impl FnOnce(&mut Macro)) -> Result<(), String> {
        let Some(mut new) = self.chosen_macro().cloned() else {
            return Ok(());
        };
        change(&mut new);
        if let Chosen::Macro(path) = &self.chosen {
            save(path, &new)?;
            if let Some(old) = self.macros.iter_mut().find(|it| it.path == *path) {
                old.item = new;
            }
        } else {
            self.draft = Some(new);
        }
        Ok(())
    }

    fn change_routine(&mut self, change: impl FnOnce(&mut Routine)) -> Result<(), String> {
        let Some(mut new) = self.chosen_routine().cloned() else {
            return Ok(());
        };
        change(&mut new);
        let Chosen::Routine(path) = &self.chosen else {
            return Ok(());
        };
        save(path, &new)?;
        if let Some(old) = self.routines.iter_mut().find(|it| it.path == *path) {
            old.item = new;
        }
        self.went.clear();
        Ok(())
    }

    fn delete(&mut self) {
        let (path, name) = match &self.chosen {
            Chosen::Nothing => return,
            Chosen::Draft => {
                if self.ask("Discard this recording? It is not saved.", ui::MB_YESNO) != ui::IDYES {
                    return;
                }
                self.draft = None;
                return self.choose_first();
            }
            Chosen::Macro(path) | Chosen::Routine(path) => (path.clone(), self.row(&self.chosen).0),
        };
        let question = format!("Delete {name}?\n\nThis cannot be undone.");
        if self.ask(&question, ui::MB_YESNO) != ui::IDYES {
            return;
        }
        if let Err(error) = fs::remove_file(&path) {
            return self.say(&format!("Could not delete {name}: {error}"));
        }
        self.macros.retain(|it| it.path != path);
        self.routines.retain(|it| it.path != path);
        self.choose_first();
        self.say(&format!("{name} is deleted."));
    }

    fn choose_first(&mut self) {
        let first = self.entries().into_iter().next();
        self.choose(first.unwrap_or(Chosen::Nothing));
        win32::focus(self.first_focus());
    }

    /// Save, throw away or keep looking at a recording that has no file yet.
    /// `false` when the user wants to stay.
    fn settle_draft(&mut self) -> bool {
        if self.draft.is_none() {
            return true;
        }
        if self.chosen != Chosen::Draft {
            self.choose(Chosen::Draft);
        }
        match self.ask("Save the new recording first?", ui::MB_YESNOCANCEL) {
            ui::IDYES => self.save_name(),
            ui::IDNO => {
                self.draft = None;
                self.choose_first();
                true
            }
            _ => false,
        }
    }

    fn ask(&self, question: &str, buttons: u32) -> i32 {
        let (question, title) = (win32::wide(question), win32::wide("Automation"));
        let flags = buttons | ui::MB_ICONQUESTION;
        let flags = if buttons == ui::MB_YESNO {
            flags | ui::MB_DEFBUTTON2
        } else {
            flags
        };
        unsafe { ui::MessageBoxW(self.hwnd, question.as_ptr(), title.as_ptr(), flags) }
    }

    // Recording and playing

    fn teller(&self) -> impl FnOnce(News) + Send + 'static {
        let (tell, window) = (self.tell.clone(), self.hwnd as isize);
        move |news| send(&tell, window, Event::Input(news))
    }

    fn start_recording(&mut self) {
        if self.doing != Doing::Nothing || self.running.is_some() || !self.settle_draft() {
            return;
        }
        let how = match self.hotkeys[0] {
            Some(keys) => format!("Click here or press {keys} to stop"),
            None => "Click here to stop".into(),
        };
        if !self.begin(Doing::Recording, &format!("Recording 0:00\n{how}")) {
            return;
        }
        self.job = Some(input::record(self.teller()));
    }

    fn play_chosen(&mut self) {
        if self.doing != Doing::Nothing || self.running.is_some() {
            return;
        }
        let repeat = win32::window_text(self.repeat).trim().parse::<u32>();
        if !repeat.is_ok_and(|repeat| (1..=MAX_REPEAT).contains(&repeat)) {
            self.say(&format!("Repeat needs a number from 1 to {MAX_REPEAT}."));
            return win32::focus(self.repeat);
        }
        let Some(what) = self.chosen_macro().cloned() else {
            return self.say("Choose a macro to play.");
        };
        if what.screen != input::screen() {
            let question = "The screens are not the same as when this was recorded, \
                so clicks can land in the wrong place.\n\nPlay it anyway?";
            if self.quit_after || self.asked.is_some() {
                return self
                    .refuse("Not played: the screens are not the same as when this was recorded.");
            }
            if self.ask(question, ui::MB_YESNO) != ui::IDYES {
                return;
            }
        }
        self.playing = (what.name.clone(), what.repeat);
        if self.begin(Doing::Playing, "Starting\nPress Esc or click here to stop") {
            self.job = Some(input::play(what, self.teller()));
        }
    }

    /// Shows the pill, without which nothing starts, and gets out of the way.
    fn begin(&mut self, doing: Doing, text: &str) -> bool {
        let pill = Pill::show(self.hwnd, IDC_STOP, text);
        if !pill.exists() {
            self.say("Windows could not show the stop button, so nothing was started.");
            return false;
        }
        self.pill = Some(pill);
        self.doing = doing;
        self.say("");
        unsafe {
            self.come_back = ui::GetForegroundWindow() == self.hwnd;
            if ui::IsIconic(self.hwnd) == 0 {
                ui::ShowWindow(self.hwnd, ui::SW_MINIMIZE);
            }
            ui::SetTimer(self.hwnd, TIMER, 250, None);
        }
        true
    }

    fn tick(&self) {
        let (Some(pill), Some(job)) = (&self.pill, &self.job) else {
            return;
        };
        let text = win32::window_text(pill.hwnd());
        let how = text.split_once('\n').map_or("", |(_, how)| how).to_owned();
        let going = match self.doing {
            Doing::Recording => {
                let time = clock(job.began.elapsed().as_millis() as u32);
                match job.count.load(Ordering::Relaxed) {
                    1 => format!("Recording {time}, 1 click"),
                    clicks => format!("Recording {time}, {clicks} clicks"),
                }
            }
            _ => match (job.count.load(Ordering::Relaxed), &self.playing) {
                (0, _) => return,
                (_, (name, 1)) => format!("Playing {name}"),
                (round, (name, all)) => format!("{round} of {all}: {name}"),
            },
        };
        pill.say(&format!("{going}\n{how}"));
    }

    fn stop(&self) {
        if let Some(job) = &self.job {
            job.stop();
        }
    }

    fn hear(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Input(news) => {
                    unsafe {
                        ui::KillTimer(self.hwnd, TIMER);
                    }
                    self.pill = None;
                    self.job = None;
                    self.doing = Doing::Nothing;
                    self.asked = None;
                    match news {
                        News::Recorded(recording) => self.recorded(recording),
                        News::Played(how) => self.played(how),
                    }
                }
                Event::Ran(went) => self.ran(went),
            }
        }
    }

    fn recorded(&mut self, mut recording: Recording) {
        let ours = self.hotkeys.into_iter().flatten();
        let ours: Vec<(u32, u32)> = ours.map(|keys| (keys.modifiers, keys.key)).collect();
        cut_at_hotkey(&mut recording.events, &ours);
        let mut words: Vec<String> = recording.trouble.into_iter().collect();
        match recording.dropped {
            0 => {}
            1 => words.push("1 key was left out: it may have been part of a password.".into()),
            some => words.push(format!(
                "{some} keys were left out: they may have been part of a password."
            )),
        }
        let learn_as = std::mem::take(&mut self.learn_as);
        let taken = self.macros.iter().map(|it| it.item.name.as_str());
        let name = match learn_as.as_str() {
            "" => free_name("Macro", taken),
            name if find(&self.macros, name).is_none() => name.to_string(),
            name => free_name(name, taken),
        };
        self.draft = Macro::from_recording(name.clone(), input::screen(), recording.events);
        self.come_to_front();
        if self.draft.is_none() {
            words.insert(0, "Nothing was recorded.".into());
            return self.say(&words.join(" "));
        }
        self.choose(Chosen::Draft);
        if !learn_as.is_empty() && self.save_name() {
            words.insert(
                0,
                format!("Saved. Say \"play macro {name}\" and JARVIS plays it."),
            );
            return self.say(&words.join(" "));
        }
        words.insert(0, "Give it a name and press Enter.".into());
        self.say(&words.join(" "));
        win32::focus(self.name);
        select_all(self.name);
    }

    fn played(&mut self, how: Result<bool, String>) {
        if self.close_after || (self.quit_after && how.is_ok()) {
            unsafe {
                ui::PostMessageW(self.hwnd, ui::WM_CLOSE, 0, 0);
            }
            return;
        }
        // A reason is always shown; a normal end only where it was started.
        if how.is_err() || self.come_back {
            self.come_to_front();
        }
        self.quit_after = false;
        let name = &self.playing.0;
        self.say(&match how {
            Ok(true) => format!("{name} is done."),
            Ok(false) => format!("{name} was stopped."),
            Err(reason) => reason,
        });
    }

    fn come_to_front(&self) {
        unsafe {
            ui::ShowWindow(self.hwnd, ui::SW_RESTORE);
            ui::SetForegroundWindow(self.hwnd);
        }
    }

    /// JARVIS or a shortcut asked for a macro by its name, or for a new one.
    fn play_asked(&mut self) {
        let name = match self.asked.clone() {
            Some(Asked::Play(name)) => name,
            Some(Asked::Record(name)) => {
                self.asked = None;
                self.start_recording();
                if self.doing == Doing::Recording {
                    self.learn_as = clean_name(&name).unwrap_or_default();
                }
                return;
            }
            None => return,
        };
        if self.doing != Doing::Nothing || self.running.is_some() {
            return self.say(&format!(
                "{name} was not played: something else is running."
            ));
        }
        match find(&self.macros, &name).map(|it| it.path.clone()) {
            Some(path) => {
                self.choose(Chosen::Macro(path));
                self.play_chosen();
                self.asked = None;
            }
            None => self.refuse(&format!("There is no macro called {name}.")),
        }
    }

    fn refuse(&mut self, why: &str) {
        self.asked = None;
        self.quit_after = false;
        self.come_to_front();
        self.say(why);
    }

    // Routines

    fn add_routine(&mut self) {
        let taken = self.routines.iter().map(|it| it.item.name.as_str());
        let item = Routine::new(free_name("Routine", taken));
        let path = Self::new_path(self.home.join("routines"));
        if let Err(error) = save(&path, &item) {
            return self.say(&error);
        }
        let chosen = Chosen::Routine(path.clone());
        self.routines.push(Saved { path, item });
        self.choose(chosen);
        self.say("Give it a name, then add its steps.");
        win32::focus(self.name);
        select_all(self.name);
    }

    fn add_task(&mut self, id: i32) {
        let Some(file) = pick_file(self.hwnd) else {
            return;
        };
        let task = if id == IDC_OPEN {
            Task::Open { file }
        } else {
            let Some(folder) = pick_folder(self.hwnd, "Choose the folder to put it in") else {
                return;
            };
            match id {
                IDC_COPY => Task::Copy { file, folder },
                _ => Task::Move { file, folder },
            }
        };
        let changed = self.change_routine(|it| it.tasks.push(task));
        self.show_chosen();
        self.say(&changed.err().unwrap_or_default());
    }

    fn remove_task(&mut self) {
        let Some(at) = selected(self.tasks) else {
            return;
        };
        let changed = self.change_routine(|it| {
            if at < it.tasks.len() {
                it.tasks.remove(at);
            }
        });
        self.show_chosen();
        self.say(&changed.err().unwrap_or_default());
        win32::focus(self.tasks);
    }

    fn run_routine(&mut self) {
        if let Some(running) = &self.running {
            running.stop();
            return self.say("Stopping.");
        }
        let Some(routine) = self.chosen_routine().cloned() else {
            return;
        };
        let worker = std::env::current_exe()
            .map(|exe| exe.with_file_name("automation-worker.exe"))
            .unwrap_or_default();
        let prepared = match routine.prepare(&worker, &self.home.join("history.txt")) {
            Ok(prepared) => prepared,
            Err(error) => return self.say(&error),
        };
        let question = format!("Run {}?\n\n{}", routine.name, prepared.lines.join("\n\n"));
        if self.ask(&question, ui::MB_YESNO) != ui::IDYES {
            return self.say("Nothing was run.");
        }
        let handle = match prepared.approve_and_run() {
            Ok(handle) => handle,
            Err(error) => return self.say(&error.to_string()),
        };
        self.running = Some(prepared);
        self.went.clear();
        self.fill_tasks();
        self.update_buttons();
        self.say("Running.");
        let (tell, window) = (self.tell.clone(), self.hwnd as isize);
        std::thread::spawn(move || {
            send(&tell, window, Event::Ran(outcomes(&handle.wait())));
        });
    }

    fn ran(&mut self, went: Vec<Option<Result<(), String>>>) {
        self.running = None;
        let failed = went.iter().enumerate().find_map(|(index, step)| {
            let error = step.as_ref()?.as_ref().err()?;
            Some(format!("Step {} failed: {error}", index + 1))
        });
        let text = if let Some(failed) = failed {
            failed
        } else if went.iter().all(|step| matches!(step, Some(Ok(())))) {
            "All steps are done.".into()
        } else {
            "Stopped before the end.".into()
        };
        self.went = went;
        self.fill_tasks();
        self.update_buttons();
        self.say(&text);
        if self.close_after {
            unsafe {
                ui::PostMessageW(self.hwnd, ui::WM_CLOSE, 0, 0);
            }
        }
    }

    // Commands

    fn command(&mut self, id: i32, code: u32) {
        if self.filling {
            return;
        }
        match (id, code) {
            (IDC_STOP, _) => self.stop(),
            // Enter and Esc, from IsDialogMessageW.
            (1, _) => self.enter(),
            (2, _) => {}
            (IDC_LIST, ui::LBN_SELCHANGE) => {
                let entry = selected(self.list).and_then(|at| self.entries().get(at).cloned());
                if let Some(entry) = entry.filter(|_| self.running.is_none()) {
                    self.choose(entry);
                } else {
                    self.fill_list();
                }
            }
            (IDC_LIST, ui::LBN_DBLCLK) => self.play_or_run(),
            (IDC_TASKS, ui::LBN_SELCHANGE) => {
                self.update_buttons();
                let at = selected(self.tasks).and_then(|at| self.went.get(at));
                if let Some(Some(Err(error))) = at {
                    self.say(error);
                }
            }
            (IDC_NAME, ui::EN_CHANGE) => self.update_buttons(),
            (IDC_REPEAT, ui::EN_CHANGE) => {
                let typed = win32::window_text(self.repeat).trim().parse::<u32>();
                if let Some(repeat) = typed.ok().filter(|it| (1..=MAX_REPEAT).contains(it)) {
                    let changed = self.change_macro(|it| it.repeat = repeat);
                    self.say(&changed.err().unwrap_or_default());
                }
            }
            (IDC_NAME | IDC_REPEAT, ui::EN_SETFOCUS | ui::EN_KILLFOCUS) => unsafe {
                gdi::InvalidateRect(self.hwnd, &self.card, 1);
            },
            (_, ui::BN_CLICKED) => match id {
                IDC_RECORD => self.start_recording(),
                IDC_NEW => self.add_routine(),
                IDC_SAVE => drop(self.save_name()),
                IDC_PLAY => self.play_or_run(),
                IDC_DELETE => self.delete(),
                IDC_OPEN | IDC_COPY | IDC_MOVE => self.add_task(id),
                IDC_REMOVE => self.remove_task(),
                _ => {
                    let speed = usize::try_from(id - IDC_SPEED)
                        .ok()
                        .and_then(|at| SPEEDS.get(at));
                    if let Some(speed) = speed {
                        let changed = self.change_macro(|it| it.speed = *speed);
                        self.update_buttons();
                        self.say(&changed.err().unwrap_or_default());
                    }
                }
            },
            _ => {}
        }
    }

    fn play_or_run(&mut self) {
        if self.chosen_routine().is_some() {
            self.run_routine();
        } else {
            self.play_chosen();
        }
    }

    fn enter(&mut self) {
        let focus = unsafe { keys::GetFocus() };
        if focus == self.name {
            self.save_name();
        } else if focus == self.repeat || focus == self.list {
            self.play_or_run();
        } else {
            let id = unsafe { ui::GetDlgCtrlID(focus) };
            if unsafe { keys::IsWindowEnabled(focus) } != 0 {
                self.command(id, ui::BN_CLICKED);
            }
        }
    }

    fn hotkey(&mut self, id: i32) {
        match (self.doing, id) {
            (Doing::Recording | Doing::Playing, _) => self.stop(),
            // Not while a question of ours is open.
            _ if unsafe { keys::IsWindowEnabled(self.hwnd) } == 0 => {}
            (_, HOTKEY_RECORD) => self.start_recording(),
            _ => self.play_chosen(),
        }
    }

    /// `true` when the window may go now.
    fn close(&mut self) -> bool {
        match self.doing {
            Doing::Recording => {
                self.stop();
                false
            }
            Doing::Playing => {
                // Only the playing thread knows which keys to let go of.
                self.close_after = true;
                self.stop();
                false
            }
            Doing::Nothing if self.running.is_some() => {
                self.close_after = true;
                self.run_routine();
                false
            }
            Doing::Nothing => self.settle_draft(),
        }
    }

    fn first_focus(&self) -> HWND {
        if self.entries().is_empty() {
            self.record
        } else {
            self.list
        }
    }

    // Layout and painting

    fn layout(&mut self) {
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        if client.right == 0 {
            return; // Minimised.
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let px = |value| Metrics::scale(value, dpi);
        let (edge, gap) = (px(16), px(8));
        let (bar, button) = (px(40), px(36));
        let rail = px(RAIL);
        let status = client.bottom - edge / 2 - px(24);
        let card = RECT {
            left: edge + rail + edge,
            top: edge,
            right: client.right - edge,
            bottom: status - gap / 2,
        };
        let half = (rail - gap) / 2;
        place(self.record, edge, edge, half, bar);
        place(self.new_routine, edge + half + gap, edge, half, bar);
        let top = edge + bar + px(12);
        place(self.list, edge, top, rail, card.bottom - top);
        let left = card.left + gap;
        place(self.status, left, status, card.right - left, px(24));

        let is_macro = self.chosen_macro().is_some();
        let is_routine = self.chosen_routine().is_some();
        let any = is_macro || is_routine;
        let (x, right) = (card.left + px(24), card.right - px(24));
        let width = right - x;
        let mut fields = Vec::new();
        let mut field = |hwnd, rect: RECT| {
            let (inner, tall) = (rect.right - rect.left - px(28), px(22));
            place(hwnd, rect.left + px(14), rect.top + px(10), inner, tall);
            fields.push((hwnd, rect));
        };

        place(self.title, x, card.top + px(24), width, px(32));
        place(self.how, x, card.top + px(72), width, px(240));
        show(self.title, !any);
        show(self.how, !any);

        // The name, with its button.
        let mut y = card.top + px(20);
        let save = px(96);
        place(self.name_label, x, y, px(48), bar);
        if any {
            field(
                self.name,
                RECT {
                    left: x + px(56),
                    top: y,
                    right: right - save - gap,
                    bottom: y + bar,
                },
            );
        }
        place(self.save, right - save, y + px(2), save, button);
        for part in [
            self.name_label,
            self.name,
            self.save,
            self.play,
            self.delete,
        ] {
            show(part, any);
        }
        show(self.about, is_macro);
        y += bar + px(16);

        // The last line of the card.
        let bottom = card.bottom - px(20) - bar;
        place(self.play, x, bottom, px(132), bar);
        place(self.delete, right - px(72), bottom + px(4), px(72), px(32));
        let after = x + px(132) + px(16);
        let room = right - px(72) - gap - after;
        place(self.about, after, bottom, room, bar);

        // A macro: its map, its tape, speed and repeat.
        let row = bottom - px(16) - bar;
        let tape = row - px(12) - px(28);
        (self.map, self.tape) = if is_macro {
            let sheet = RECT {
                left: x,
                top: y,
                right,
                bottom: tape - gap,
            };
            let strip = RECT {
                top: tape,
                bottom: tape + px(28),
                ..sheet
            };
            (sheet, strip)
        } else {
            Default::default()
        };
        let mut at = x;
        place(self.speed_label, at, row, px(48), bar);
        at += px(56);
        for speed in &self.speeds {
            place(*speed, at, row + px(2), px(52), button);
            at += px(52) + px(4);
        }
        at += px(24);
        place(self.repeat_label, at, row, px(48), bar);
        at += px(56);
        if is_macro {
            field(
                self.repeat,
                RECT {
                    left: at,
                    top: row,
                    right: at + px(68),
                    bottom: row + bar,
                },
            );
        }
        place(self.times, at + px(76), row, px(48), bar);
        for part in [self.speed_label, self.repeat_label, self.repeat, self.times]
            .iter()
            .chain(&self.speeds)
        {
            show(*part, is_macro);
        }

        // A routine: its steps and the buttons that change them.
        let empty = self.chosen_routine().is_some_and(|it| it.tasks.is_empty());
        place(self.tasks, x, y, width, row - px(12) - y);
        place(self.no_tasks, x, y + px(16), width, px(64));
        show(self.tasks, is_routine && !empty);
        show(self.no_tasks, empty);
        let mut at = x;
        for hwnd in self.adders {
            place(hwnd, at, row, px(116), button);
            show(hwnd, is_routine);
            at += px(116) + gap;
        }
        place(self.remove, right - px(116), row, px(116), button);
        show(self.remove, is_routine && !empty);

        self.card = card;
        self.fields = fields;
        win32::invalidate_tree(self.hwnd);
    }

    fn draw_background(&self, hdc: gdi::HDC) {
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        let paint = self.painter();
        Painter::buffered(hdc, client, |hdc| {
            win32::fill_rect(hdc, &client, paint.theme.background);
            paint.card(hdc, self.card);
            let focus = unsafe { keys::GetFocus() };
            for (hwnd, rect) in &self.fields {
                paint.field(hdc, *rect, focus == *hwnd);
            }
            if let Some(what) = self.chosen_macro() {
                paint.map(hdc, self.map, what);
                paint.tape(hdc, self.tape, what);
            }
        });
    }

    fn draw_item(&self, item: &controls::DRAWITEMSTRUCT) {
        Painter::buffered(item.hDC, item.rcItem, |hdc| {
            self.draw_item_on(&controls::DRAWITEMSTRUCT { hDC: hdc, ..*item });
        });
    }

    fn draw_item_on(&self, item: &controls::DRAWITEMSTRUCT) {
        let paint = self.painter();
        let (surface, background) = (paint.theme.surface, paint.theme.background);
        let hwnd = item.hwndItem;
        let at = item.itemID as usize;
        let label = || win32::window_text(hwnd);
        if hwnd == self.list {
            if let Some(entry) = self.entries().get(at) {
                let (name, about, icon) = self.row(entry);
                paint.entry(item, icon, &name, &about);
            }
        } else if hwnd == self.tasks {
            if let Some(task) = self.chosen_routine().and_then(|it| it.tasks.get(at)) {
                paint.task(item, at + 1, &task.text(), self.went(at));
            }
        } else if let Some(index) = self.speeds.iter().position(|speed| *speed == hwnd) {
            let label = ["½×", "1×", "2×", "4×"][index];
            let chosen = self
                .chosen_macro()
                .is_some_and(|it| it.speed == SPEEDS[index]);
            paint.button(item, label, None, false, chosen, surface);
        } else if hwnd == self.record {
            // One main button at a time: here only until there is something to play.
            let main = self.entries().is_empty();
            paint.button(item, "Record", Some(Icon::Record), main, false, background);
        } else if hwnd == self.new_routine {
            paint.button(
                item,
                "New routine",
                Some(Icon::Plus),
                false,
                false,
                background,
            );
        } else if hwnd == self.play {
            let icon = if self.running.is_some() {
                Icon::Stop
            } else {
                Icon::Play
            };
            let main = self.chosen != Chosen::Draft;
            paint.button(item, &label(), Some(icon), main, false, surface);
        } else if hwnd == self.save {
            let main = self.chosen == Chosen::Draft;
            paint.button(item, &label(), None, main, false, surface);
        } else if hwnd == self.delete {
            paint.link(item, &label(), surface);
        } else {
            paint.button(item, &label(), None, false, false, surface);
        }
    }

    /// Colours for the labels, fields and lists that Windows paints.
    fn colors(&self, hdc: gdi::HDC, hwnd: HWND, message: u32) -> isize {
        let theme = self.brushes.theme();
        let (text, behind) = if message == ui::WM_CTLCOLOREDIT {
            (theme.text, theme.surface_raised)
        } else if hwnd == self.status {
            (theme.text_muted, theme.background)
        } else if hwnd == self.list {
            (theme.text, theme.background)
        } else if [self.title, self.how].contains(&hwnd) {
            (theme.text, theme.surface)
        } else {
            (theme.text_muted, theme.surface)
        };
        unsafe {
            gdi::SetTextColor(hdc, colorref(text));
            gdi::SetBkColor(hdc, colorref(behind));
            gdi::SetDCBrushColor(hdc, colorref(behind));
            gdi::GetStockObject(gdi::DC_BRUSH) as isize
        }
    }
}

fn send(tell: &Sender<Event>, window: isize, event: Event) {
    if tell.send(event).is_ok() {
        unsafe {
            ui::PostMessageW(window as HWND, WM_NEWS, 0, 0);
        }
    }
}

fn pick_file(window: HWND) -> Option<String> {
    let title = win32::wide("Choose a file");
    let mut file = vec![0u16; 32_768];
    let mut dialog = dialogs::OPENFILENAMEW {
        lStructSize: size_of::<dialogs::OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrTitle: title.as_ptr(),
        // A shortcut stays the shortcut that was picked.
        Flags: dialogs::OFN_EXPLORER
            | dialogs::OFN_FILEMUSTEXIST
            | dialogs::OFN_PATHMUSTEXIST
            | dialogs::OFN_NOCHANGEDIR
            | dialogs::OFN_NODEREFERENCELINKS
            | dialogs::OFN_HIDEREADONLY,
        ..Default::default()
    };
    let chosen = unsafe { dialogs::GetOpenFileNameW(&mut dialog) } != 0;
    chosen.then(|| until_zero(&file))
}

fn pick_folder(window: HWND, title: &str) -> Option<String> {
    let title = win32::wide(title);
    let info = Shell::BROWSEINFOW {
        hwndOwner: window,
        lpszTitle: title.as_ptr(),
        ulFlags: Shell::BIF_RETURNONLYFSDIRS | Shell::BIF_NEWDIALOGSTYLE,
        ..Default::default()
    };
    let mut path = [0u16; 260];
    unsafe {
        let item = Shell::SHBrowseForFolderW(&info);
        if item.is_null() {
            return None;
        }
        let found = Shell::SHGetPathFromIDListW(item, path.as_mut_ptr());
        Com::CoTaskMemFree(item.cast());
        (found != 0).then(|| until_zero(&path))
    }
}

fn until_zero(text: &[u16]) -> String {
    let end = text.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&text[..end.unwrap_or(text.len())])
}

fn place(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) {
    unsafe {
        ui::MoveWindow(hwnd, x, y, width.max(1), height.max(1), 1);
    }
}

fn show(hwnd: HWND, visible: bool) {
    unsafe {
        ui::ShowWindow(hwnd, if visible { ui::SW_SHOWNA } else { ui::SW_HIDE });
    }
}

fn enable(hwnd: HWND, enabled: bool) {
    unsafe {
        // A disabled control keeps the keyboard and swallows keys.
        if !enabled && keys::GetFocus() == hwnd {
            let next = ui::GetNextDlgTabItem(ui::GetParent(hwnd), hwnd, 0);
            win32::focus(next);
        }
        if (keys::IsWindowEnabled(hwnd) != 0) != enabled {
            keys::EnableWindow(hwnd, i32::from(enabled));
        }
    }
}

fn select_all(field: HWND) {
    unsafe {
        ui::SendMessageW(field, EM_SETSEL, 0, -1);
    }
}

fn selected(list: HWND) -> Option<usize> {
    usize::try_from(unsafe { ui::SendMessageW(list, ui::LB_GETCURSEL, 0, 0) }).ok()
}

fn select(list: HWND, at: Option<usize>) {
    unsafe {
        ui::SendMessageW(list, ui::LB_SETCURSEL, at.unwrap_or(usize::MAX), 0);
    }
}

/// Only when it is new, so nothing flickers and Narrator stays quiet.
fn change_text(hwnd: HWND, text: &str) {
    if win32::window_text(hwnd) != text {
        win32::set_text(hwnd, text);
    }
}

/// Puts these rows in a list, without moving it.
fn fill(list: HWND, names: &[String]) {
    unsafe {
        let top = ui::SendMessageW(list, ui::LB_GETTOPINDEX, 0, 0);
        ui::SendMessageW(list, ui::WM_SETREDRAW, 0, 0);
        ui::SendMessageW(list, ui::LB_RESETCONTENT, 0, 0);
        for name in names {
            let name = win32::wide(name);
            ui::SendMessageW(list, ui::LB_ADDSTRING, 0, name.as_ptr() as isize);
        }
        ui::SendMessageW(list, ui::LB_SETTOPINDEX, top as usize, 0);
        ui::SendMessageW(list, ui::WM_SETREDRAW, 1, 0);
        gdi::InvalidateRect(list, null(), 1);
    }
}

unsafe extern "system" fn set_child_font(hwnd: HWND, font: isize) -> i32 {
    win32::set_font(hwnd, font as gdi::HFONT);
    1
}

unsafe fn state<'a>(window: HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(window, ui::GWLP_USERDATA) as *mut State).as_mut()
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == ui::WM_CREATE {
        return match State::create(hwnd) {
            Ok(new) => {
                ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, Box::into_raw(new) as isize);
                0
            }
            Err(error) => {
                win32::show_error(hwnd, &error);
                -1
            }
        };
    }
    let Some(state) = state(hwnd) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_SIZE => {
            if wparam as u32 == ui::SIZE_RESTORED && state.doing != Doing::Nothing {
                // Someone opened the window while its macro plays.
                state.quit_after = false;
            }
            state.layout();
        }
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd).max(96);
            info.ptMinTrackSize.x = Metrics::scale(SMALLEST.0, dpi);
            info.ptMinTrackSize.y = Metrics::scale(SMALLEST.1, dpi);
        }
        ui::WM_DPICHANGED => {
            let suggested = &*(lparam as *const RECT);
            state.set_fonts();
            ui::SetWindowPos(
                hwnd,
                null_mut(),
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                ui::SWP_NOZORDER | ui::SWP_NOACTIVATE,
            );
        }
        ui::WM_SETFOCUS => win32::focus(state.first_focus()),
        WM_NEWS => state.hear(),
        WM_PLAY => state.play_asked(),
        ui::WM_COPYDATA => {
            let data = &*(lparam as *const COPYDATASTRUCT);
            let length = data.cbData as usize / 2;
            let known = matches!(data.dwData, PLAY_NAME | RECORD_NAME);
            if !known || length > 4 * MAX_NAME || (length > 0 && data.lpData.is_null()) {
                return 0;
            }
            let text = match length {
                0 => &[],
                _ => std::slice::from_raw_parts(data.lpData as *const u8, length * 2),
            };
            let text: Vec<u16> = text
                .chunks_exact(2)
                .map(|two| u16::from_le_bytes([two[0], two[1]]))
                .collect();
            // Not while a question is open or something runs.
            if state.doing != Doing::Nothing || keys::IsWindowEnabled(hwnd) == 0 {
                return 0;
            }
            let name = String::from_utf16_lossy(&text);
            state.asked = Some(match data.dwData {
                PLAY_NAME => Asked::Play(name),
                _ => Asked::Record(name),
            });
            ui::PostMessageW(hwnd, WM_PLAY, 0, 0);
            return 1;
        }
        changed if changed == hotkeys::windows::changed() => {
            state.hotkeys = take_shortcuts(hwnd);
            change_text(state.how, &how_to());
            state.say("");
        }
        ui::WM_HOTKEY => state.hotkey(wparam as i32),
        ui::WM_TIMER => state.tick(),
        ui::WM_COMMAND => state.command((wparam & 0xFFFF) as i32, (wparam >> 16) as u32),
        ui::WM_DRAWITEM => {
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            // An empty list asks to paint its focus, as row -1.
            if item.itemID != u32::MAX || item.CtlType == controls::ODT_BUTTON {
                state.draw_item(item);
            }
            return 1;
        }
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORSTATIC | ui::WM_CTLCOLORLISTBOX => {
            return state.colors(wparam as gdi::HDC, lparam as HWND, message);
        }
        ui::WM_ERASEBKGND => {
            state.draw_background(wparam as gdi::HDC);
            return 1;
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => state.refresh_theme(),
        ui::WM_CLOSE => {
            if state.close() {
                ui::DestroyWindow(hwnd);
            }
        }
        ui::WM_DESTROY => ui::PostQuitMessage(0),
        ui::WM_NCDESTROY => {
            ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, 0);
            drop(Box::from_raw(state as *mut State));
            return ui::DefWindowProcW(hwnd, message, wparam, lparam);
        }
        _ => return ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
    0
}
