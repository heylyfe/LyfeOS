//! The store's window: shelves of apps, and a page for each app or project.
#![allow(unsafe_code)]

mod coding;
mod grid;
mod paint;
mod pictures;

use crate::linux::Linux;
use crate::store::coding::Tool;
use crate::store::github::{self, Release, Repo};
use crate::store::index::{self, App, Catalog};
use crate::store::manifest::{self, Details};
use crate::store::pictures::{self as album, Album};
use crate::store::shelves::{self, KINDS, PICKS, START};
use crate::{install_args, net, read_this_pc, uninstall_args};
use design_tokens::ui::win32::canvas::{self, Canvas, LEFT};
use design_tokens::ui::win32::{self, wide, AppClass, Brushes, IconKind};
use design_tokens::ui::{Metrics, UiTheme};
use grid::{rect, Grid, Spot, MARGIN};
use packages::{CancellationToken, SystemCommandRunner};
use paint::{Font, Fonts};
use pictures::{Key, Orders};
use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Accessibility::NotifyWinEvent;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const CLASS: &str = "LyfeOS.Packages.Store";
const WALL_CLASS: &str = "LyfeOS.Packages.Shelves";
/// `lparam` is a boxed [`News`].
const WM_NEWS: u32 = ui::WM_APP;

const SEARCH: i32 = 100;
const MY_PC: i32 = 101;
const BACK: i32 = 102;
const GET: i32 = 103;
const REMOVE: i32 = 104;
const SITE: i32 = 105;
const OPEN: i32 = 106;
const SHOW: i32 = 107;
/// One for each file of a release.
const FILE: i32 = 110;
const MOST_FILES: usize = 4;
/// Discover, the kinds, and GitHub.
const TAB: i32 = 200;
const GITHUB: usize = KINDS.len() + 1;

const TYPED: usize = 1;

/// In 96-DPI pixels.
const TOP: i32 = 116;
const PAGE_TOP: i32 = 64;
const LEAST: (i32, i32) = (860, 600);
const CREATE_NEW_CONSOLE: u32 = 0x10;
const DAY: Duration = Duration::from_secs(86_400);

/// What threads find out.
pub enum News {
    Catalog(Result<Catalog, String>),
    Album(Album),
    /// The apps that WinGet knows on this PC, in small letters.
    Here(Result<HashSet<String>, String>),
    Picture(Key, Option<Vec<u32>>),
    About(String, Result<Details, String>),
    /// WinGet's window closed.
    Done(String),
    Failed(String),
    Repos(String, Result<Vec<Repo>, String>),
    Release(String, Result<(Repo, Release), String>),
    Progress(u64, Option<u64>),
    Saved(String, Result<PathBuf, String>),
    /// The window that installs the coding tools closed.
    ToolsDone(Result<(), String>),
    /// Windows was asked to remove Linux.
    LinuxGone,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    App(usize),
    Repo(usize),
    /// The panel that leads to the coding tools.
    Coding,
}

pub struct Shelf {
    title: String,
    entries: Vec<Entry>,
}

pub enum What {
    App(Box<App>, Option<Details>),
    Repo(Repo, Option<Release>),
}

pub struct Page {
    what: What,
    /// One line under the name, and whether it is bad news.
    note: Option<(String, bool)>,
}

impl Page {
    fn key(&self) -> &str {
        match &self.what {
            What::App(app, _) => &app.id,
            What::Repo(repo, _) => &repo.full,
        }
    }
}

/// A file from GitHub on its way.
struct Saving {
    repo: String,
    name: String,
    got: u64,
    whole: Option<u64>,
    stop: Arc<AtomicBool>,
}

struct State {
    hwnd: HWND,
    wall_window: HWND,
    search: HWND,
    my_pc: HWND,
    tabs: Vec<HWND>,
    /// The page's buttons with their numbers, in the order Tab follows.
    buttons: Vec<(i32, HWND)>,
    theme: UiTheme,
    brushes: Brushes,
    dpi: u32,
    fonts: Fonts,
    catalog: Catalog,
    album: Album,
    /// When the list was last looked for.
    looked: Option<SystemTime>,
    loading: bool,
    problem: Option<String>,
    here: Option<HashSet<String>>,
    query: String,
    tab: usize,
    /// What GitHub was asked, and its answer.
    asked: Option<String>,
    answered: bool,
    repos: Vec<Repo>,
    repos_problem: Option<String>,
    shelves: Vec<Shelf>,
    grid: Grid,
    scroll: i32,
    wheel: i32,
    hot: Option<Spot>,
    pressed: Option<Spot>,
    current: Option<Spot>,
    page: Option<Page>,
    /// The app that WinGet's window is about, and whether it comes or goes.
    work: Option<(String, bool)>,
    /// Whether the wall shows the coding tools, and which are ticked.
    coding: bool,
    ticked: HashSet<&'static str>,
    coding_note: Option<(String, bool)>,
    linux: Linux,
    /// The tools on their way, and whether their window has closed.
    installing: Option<(Vec<&'static Tool>, bool)>,
    saving: Option<Saving>,
    saved: HashMap<String, PathBuf>,
    orders: Orders,
    /// `None` when there is no such picture.
    pictures: HashMap<Key, Option<Vec<u32>>>,
    focus: HWND,
    stop: CancellationToken,
}

/// Opens the window, or brings the open one to the front.
pub fn run() -> Result<(), String> {
    let existing = unsafe { ui::FindWindowW(wide(CLASS).as_ptr(), null()) };
    if !existing.is_null() {
        unsafe {
            if ui::IsIconic(existing) != 0 {
                ui::ShowWindow(existing, ui::SW_RESTORE);
            }
            ui::SetForegroundWindow(existing);
        }
        return Ok(());
    }
    let class = AppClass::register(CLASS, IconKind::Packages, Some(window_proc))?;
    let name = wide(WALL_CLASS);
    let wall = ui::WNDCLASSEXW {
        cbSize: size_of::<ui::WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wall_proc),
        hCursor: unsafe { ui::LoadCursorW(null_mut(), ui::IDC_ARROW) },
        lpszClassName: name.as_ptr(),
        ..Default::default()
    };
    unsafe { ui::RegisterClassExW(&wall) };
    let hwnd = class.create("Packages", 1104, 780, null())?;
    if let Some(state) = unsafe { state_of(hwnd) } {
        win32::focus(state.search);
    }
    win32::message_loop()
}

/// The list on this PC first, then a new one if that is a day old.
fn load(window: isize) {
    let Some(folder) = net::folder() else {
        let error = "Windows has no folder for app data.".to_string();
        post(window, News::Catalog(Err(error)));
        return;
    };
    let read = |file: &str, address: &str, give: &dyn Fn(&[u8]) -> bool| {
        let file = folder.join(file);
        let old = std::fs::read(&file).is_ok_and(|bytes| give(&bytes));
        if old && net::age(&file).is_some_and(|age| age < DAY) {
            return Ok(());
        }
        match net::get(address) {
            Ok(bytes) => {
                if give(&bytes) {
                    net::keep(&file, &bytes);
                }
                Ok(())
            }
            Err(_) if old => Ok(()),
            Err(error) => Err(error),
        }
    };
    let icons = read("icons.json", album::ADDRESS, &|bytes| {
        Album::parse(bytes).is_ok_and(|album| post(window, News::Album(album)))
    });
    // Without icons there is still a list.
    drop(icons);
    let list = read("winget.msix", index::ADDRESS, &|bytes| {
        let list = Catalog::from_msix(bytes);
        let fine = list.is_ok();
        post(window, News::Catalog(list));
        fine
    });
    if let Err(error) = list {
        post(window, News::Catalog(Err(error)));
    }
}

fn look_here(window: isize, stop: &CancellationToken) {
    let temp = std::env::temp_dir().join(format!("lyfeos-store-{}.json", std::process::id()));
    let here = read_this_pc(&mut SystemCommandRunner, &temp, stop);
    let here = here.map(|(file, _)| file.ids().iter().map(|id| id.to_lowercase()).collect());
    post(window, News::Here(here));
}

fn read_about(app: &App) -> Result<Details, String> {
    let list = manifest::versions_address(&app.id, &app.hash).ok_or("Not found")?;
    let text = manifest::text_address(&net::get(&list)?, &app.version).ok_or("Not found")?;
    let text = net::get(&text)?;
    Ok(Details::parse(&String::from_utf8_lossy(&text)))
}

fn read_release(mut repo: Repo) -> Result<(Repo, Release), String> {
    let odd = || "GitHub's answer is unreadable".to_string();
    if repo.about.is_empty() && repo.stars == 0 {
        // It came from a pasted link.
        repo = Repo::parse(&net::get(&repo.answer())?).ok_or_else(odd)?;
    }
    let release = Release::parse(&net::get(&repo.releases())?).ok_or_else(odd)?;
    Ok((repo, release))
}

fn github_words(error: &str) -> String {
    match error {
        "Too many questions for now" => {
            "GitHub answers only so many questions an hour. Try again in a while.".into()
        }
        "Not found" => "GitHub has no such project.".into(),
        error => format!("GitHub did not answer: {error}."),
    }
}

impl State {
    fn create(hwnd: HWND) -> Box<Self> {
        let button = |id: i32, text: &str| {
            let button = win32::button(hwnd, id, text, 0, 0, 1, 1);
            canvas::watch_mouse(button);
            unsafe { ui::ShowWindow(button, ui::SW_HIDE) };
            button
        };
        // In the order that Tab and a screen reader follow.
        let label = win32::static_control(hwnd, 0, "Find an app", 0, 0, 0, 0);
        unsafe { ui::ShowWindow(label, ui::SW_HIDE) };
        let search = win32::edit(hwnd, SEARCH, "", 0, 0, 1, 1, false, false);
        unsafe { SetWindowSubclass(search, Some(search_proc), 8, 0) };
        let my_pc = button(MY_PC, "My PC");
        let tabs = (0..=GITHUB).map(|tab| button(TAB + tab as i32, tab_name(tab)));
        let tabs = tabs.collect();
        let wall_window = unsafe {
            ui::CreateWindowExW(
                0,
                wide(WALL_CLASS).as_ptr(),
                null(),
                ui::WS_CHILD | ui::WS_VISIBLE | ui::WS_TABSTOP | ui::WS_VSCROLL,
                0,
                0,
                1,
                1,
                hwnd,
                null_mut(),
                null_mut(),
                null(),
            )
        };
        let files = (FILE..).take(MOST_FILES);
        let buttons = [BACK, GET, REMOVE, SITE, OPEN, SHOW].into_iter();
        let buttons = buttons.chain(files).map(|id| (id, button(id, "")));
        let mut state = Box::new(Self {
            hwnd,
            wall_window,
            search,
            my_pc,
            tabs,
            buttons: buttons.collect(),
            theme: win32::system_theme(),
            brushes: Brushes::new(),
            dpi: 96,
            fonts: Fonts::new(96),
            catalog: Catalog::default(),
            album: Album::default(),
            looked: None,
            loading: false,
            problem: None,
            here: None,
            query: String::new(),
            tab: 0,
            asked: None,
            answered: false,
            repos: Vec::new(),
            repos_problem: None,
            shelves: Vec::new(),
            grid: Grid::default(),
            scroll: 0,
            wheel: 0,
            hot: None,
            pressed: None,
            current: None,
            page: None,
            work: None,
            coding: false,
            ticked: crate::store::coding::usual(),
            coding_note: None,
            linux: Linux::read(),
            installing: None,
            saving: None,
            saved: HashMap::new(),
            orders: Orders::start(hwnd),
            pictures: HashMap::new(),
            focus: null_mut(),
            stop: CancellationToken::new(),
        });
        state.refresh_fonts();
        state.fit_screen();
        state.refresh_theme();
        state.look_for_list();
        let (window, stop) = (hwnd as isize, state.stop.clone());
        std::thread::spawn(move || look_here(window, &stop));
        // The ring shows from the first key on, not after a click.
        const HIDE_RINGS: usize = (ui::UISF_HIDEFOCUS << 16 | ui::UIS_SET) as usize;
        unsafe { ui::SendMessageW(hwnd, ui::WM_CHANGEUISTATE, HIDE_RINGS, 0) };
        state
    }

    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    fn client(&self) -> RECT {
        client_of(self.hwnd)
    }

    fn work_area(&self) -> RECT {
        let mut screen = gdi::MONITORINFO {
            cbSize: size_of::<gdi::MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            let monitor = gdi::MonitorFromWindow(self.hwnd, gdi::MONITOR_DEFAULTTONEAREST);
            gdi::GetMonitorInfoW(monitor, &mut screen);
        }
        screen.rcWork
    }

    /// A window that is larger than its screen gets as large as that.
    fn fit_screen(&self) {
        let (work, mut frame) = (self.work_area(), RECT::default());
        unsafe { ui::GetWindowRect(self.hwnd, &mut frame) };
        let (across, down) = (frame.right - frame.left, frame.bottom - frame.top);
        let most = (work.right - work.left, work.bottom - work.top);
        let (width, height) = (across.min(most.0), down.min(most.1));
        let left = frame.left.min(work.right - width).max(work.left);
        let top = frame.top.min(work.bottom - height).max(work.top);
        let flags = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
        unsafe { ui::SetWindowPos(self.hwnd, null_mut(), left, top, width, height, flags) };
    }

    fn refresh_fonts(&mut self) {
        let work = self.work_area();
        // On a small screen with a large scale, everything gets smaller
        // together, so that a whole page still fits. 40 is the title bar.
        let room = |space: i32, needed: i32| (space.max(1) * 96 / needed) as u32;
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        self.dpi = dpi
            .min(room(work.right - work.left, LEAST.0 + 16))
            .min(room(work.bottom - work.top, LEAST.1 + 40));
        self.fonts = Fonts::new(self.dpi);
        win32::set_font(self.search, self.fonts.get(Font::Body));
        // Room for the magnifier.
        let margin = self.px(24) as isize;
        unsafe { ui::SendMessageW(self.search, EM_SETMARGINS, EC_LEFTMARGIN, margin) };
        // All pictures have another size now.
        self.pictures.clear();
    }

    fn refresh_theme(&mut self) {
        self.theme = win32::system_theme();
        self.brushes.refresh();
        canvas::blend_title_bar(self.hwnd, &self.theme);
        canvas::theme_scroll_bars(self.wall_window, &self.theme);
        win32::invalidate_tree(self.hwnd);
    }

    // What there is.

    /// Once a day while the window is open, and again after a failure.
    fn look_for_list(&mut self) {
        let recent = self.looked.is_some_and(|time| {
            let wait = if self.catalog.apps.is_empty() {
                Duration::from_secs(5)
            } else {
                DAY
            };
            time.elapsed().is_ok_and(|elapsed| elapsed < wait)
        });
        if self.loading || recent {
            return;
        }
        self.loading = true;
        let window = self.hwnd as isize;
        std::thread::spawn(move || load(window));
    }

    fn is_here(&self, id: &str) -> bool {
        let here = self.here.as_ref();
        here.is_some_and(|here| here.contains(&id.to_lowercase()))
    }

    /// Whether nothing is being installed or removed.
    fn is_idle(&self) -> bool {
        self.work.is_none() && self.installing.is_none()
    }

    /// The large one at the top: the kind's own, or another one each day.
    fn hero(&self) -> Option<(&'static shelves::Pick, &App)> {
        if self.tab == GITHUB || !self.query.is_empty() || self.coding || self.leads_to_coding() {
            return None;
        }
        let days = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |time| time.as_secs() / DAY.as_secs());
        let pick = match self.tab.checked_sub(1) {
            Some(kind) => &KINDS[kind].pick,
            None => &PICKS[days as usize % PICKS.len()],
        };
        Some((pick, &self.catalog.apps[self.catalog.find(pick.id)?]))
    }

    /// What the tab and the search box ask for.
    fn refresh_shelves(&mut self) {
        let keep = self.current;
        let (catalog, album) = (&self.catalog, &self.album);
        let shelf = |title: &str, apps: Vec<usize>| Shelf {
            title: title.into(),
            entries: apps.into_iter().map(Entry::App).collect(),
        };
        let counted = |title: String, apps: Vec<usize>| {
            let count = apps.len();
            let words = if count == 1 { "app" } else { "apps" };
            shelf(&format!("{title}, {} {words}", grouped(count)), apps)
        };
        self.shelves = if self.coding {
            self.coding_shelves()
        } else if self.tab == GITHUB {
            let shelf = |title: String, entries: Vec<usize>| Shelf {
                title,
                entries: entries.into_iter().map(Entry::Repo).collect(),
            };
            match &self.asked {
                Some(words) if !words.is_empty() => {
                    let title = format!("GitHub projects for “{words}”");
                    vec![shelf(title, (0..self.repos.len()).collect())]
                }
                _ => github::SHELVES
                    .iter()
                    .map(|(title, picks)| {
                        let place = |full: &str| self.repos.iter().position(|one| one.full == full);
                        let found = picks.iter().filter_map(|(full, ..)| place(full));
                        shelf((*title).into(), found.collect())
                    })
                    .collect(),
            }
        } else if !self.query.is_empty() {
            let found = shelves::search(catalog, album, &self.query);
            vec![counted(format!("“{}”", self.query), found)]
        } else if self.tab > 0 {
            let kind = &KINDS[self.tab - 1];
            let mut all = counted(kind.name.into(), shelves::of_kind(catalog, album, kind));
            if self.hero().is_some() {
                let pick = catalog.find(kind.pick.id).map(Entry::App);
                all.entries.retain(|one| Some(*one) != pick);
            }
            vec![all]
        } else {
            let mut all = vec![
                shelf("Good to start with", shelves::known(catalog, START)),
                shelf("New in the list", shelves::newest(catalog, album, 6)),
            ];
            for kind in KINDS {
                let apps = shelves::of_kind(catalog, album, kind);
                all.push(shelf(kind.title, apps.into_iter().take(12).collect()));
            }
            all
        };
        self.shelves.retain(|shelf| !shelf.entries.is_empty());
        self.hot = None;
        self.pressed = None;
        self.layout();
        let there = |spot: &Spot| match spot {
            Spot::Hero => self.grid.hero.is_some(),
            Spot::Card(index) => *index < self.grid.cards.len(),
        };
        self.current = keep.filter(there).or(self.grid.first());
        self.announce();
    }

    /// Shows something else from its top.
    fn start_over(&mut self) {
        self.scroll = 0;
        self.current = None;
        self.refresh_shelves();
    }

    fn entry_at(&self, spot: Spot) -> Option<Entry> {
        let Spot::Card(index) = spot else {
            if self.leads_to_coding() {
                return Some(Entry::Coding);
            }
            let (pick, _) = self.hero()?;
            return self.catalog.find(pick.id).map(Entry::App);
        };
        let (_, shelf, place) = self.grid.cards.get(index)?;
        self.shelves.get(*shelf)?.entries.get(*place).copied()
    }

    /// Asks GitHub, unless this is what it answered last.
    fn ask_github(&mut self) {
        unsafe { ui::KillTimer(self.hwnd, TYPED) };
        if self.tab != GITHUB || github::linked(&self.query).is_some() {
            return;
        }
        if self.asked.as_ref() == Some(&self.query) && self.repos_problem.is_none() {
            return;
        }
        let words = self.query.clone();
        self.asked = Some(words.clone());
        self.answered = false;
        self.repos.clear();
        self.repos_problem = None;
        self.start_over();
        let window = self.hwnd as isize;
        std::thread::spawn(move || {
            let odd = || "its answer is unreadable".to_string();
            let answer = net::get(&github::search(&words))
                .and_then(|json| Repo::parse_list(&json).ok_or_else(odd));
            post(window, News::Repos(words, answer));
        });
    }

    fn news(&mut self, news: News) {
        match news {
            News::Album(album) => {
                self.album = album;
                if !self.catalog.apps.is_empty() {
                    self.refresh_shelves();
                }
            }
            News::Catalog(result) => {
                self.loading = false;
                self.looked = Some(SystemTime::now());
                match result {
                    Ok(catalog) => {
                        self.catalog = catalog;
                        self.problem = None;
                    }
                    Err(error) => self.problem = Some(error),
                }
                self.refresh_shelves();
            }
            News::Here(result) => self.found_here(result),
            News::Picture(key, pixels) => {
                self.pictures.insert(key, pixels);
                self.redraw_wall();
                if self.page.is_some() {
                    // The next screenshot takes the place of a missing one.
                    self.order_pictures();
                    self.redraw_page();
                }
            }
            News::About(id, result) => {
                if let Some(page) = self.page.as_mut().filter(|page| page.key() == id) {
                    match (result, &mut page.what) {
                        (Ok(details), What::App(_, about)) => *about = Some(details),
                        (Err(error), _) => {
                            let words = format!("WinGet's text about it did not arrive: {error}.");
                            page.note.get_or_insert((words, true));
                        }
                        _ => {}
                    }
                }
                self.show_page();
            }
            News::Done(_) => {
                let (window, stop) = (self.hwnd as isize, self.stop.clone());
                self.note("Looking at what is on this PC now…", false);
                std::thread::spawn(move || look_here(window, &stop));
            }
            News::Failed(error) => {
                self.work = None;
                self.note(&error, true);
            }
            News::ToolsDone(result) => self.tools_done(result),
            News::LinuxGone => self.linux_gone(),
            News::Repos(words, result) => {
                if self.asked.as_ref() != Some(&words) {
                    return;
                }
                self.answered = true;
                match result {
                    Ok(repos) => self.repos = repos,
                    Err(error) => self.repos_problem = Some(github_words(&error)),
                }
                if self.tab == GITHUB {
                    self.refresh_shelves();
                }
            }
            News::Release(full, result) => {
                if let Some(page) = self.page.as_mut().filter(|page| page.key() == full) {
                    match result {
                        Ok((repo, release)) => page.what = What::Repo(repo, Some(release)),
                        Err(error) => page.note = Some((github_words(&error), true)),
                    }
                }
                self.show_page();
                self.order_pictures();
            }
            News::Progress(got, whole) => {
                if let Some(saving) = &mut self.saving {
                    (saving.got, saving.whole) = (got, whole.or(saving.whole));
                    self.redraw_page();
                }
            }
            News::Saved(repo, result) => {
                self.saving = None;
                match result {
                    Ok(file) => {
                        let name = file.file_name().unwrap_or_default().to_string_lossy();
                        let words = format!("{name} is in your Downloads.");
                        self.saved.insert(repo.clone(), file);
                        self.note_on(&repo, &words, false);
                    }
                    Err(error) => {
                        let bad = error != net::STOPPED;
                        self.note_on(&repo, &format!("Nothing was downloaded. {error}."), bad);
                    }
                }
                self.show_page();
            }
        }
    }

    fn found_here(&mut self, result: Result<HashSet<String>, String>) {
        let work = self.work.take();
        let error = result.as_ref().err().cloned();
        match result {
            Ok(here) => {
                self.here = Some(here);
                if let Some((id, comes)) = work {
                    let words = match (comes, self.is_here(&id)) {
                        (true, true) => "It is on this PC now.",
                        (true, false) => "It is not on this PC. WinGet's window said why.",
                        (false, true) => "It is still on this PC. WinGet's window said why.",
                        (false, false) => "It is gone from this PC.",
                    };
                    self.note_on(&id, words, comes != self.is_here(&id));
                }
            }
            Err(error) => {
                if let Some((id, _)) = work {
                    self.note_on(&id, &error, true);
                }
            }
        }
        self.tools_found(error.as_deref());
        self.redraw_wall();
        self.show_page();
    }

    fn note(&mut self, words: &str, bad: bool) {
        if let Some(page) = &mut self.page {
            page.note = Some((words.into(), bad));
        }
        self.show_page();
    }

    /// Only if that page is still open.
    fn note_on(&mut self, key: &str, words: &str, bad: bool) {
        if self.page.as_ref().is_some_and(|page| page.key() == key) {
            self.note(words, bad);
        }
    }

    // Where everything is.

    fn layout(&mut self) {
        let client = self.client();
        if client.right == 0 {
            return;
        }
        let on_wall = self.page.is_none();
        // What goes away does so first, or it shows through for a moment.
        if on_wall {
            self.show_page();
        }
        let (side, high) = (self.px(MARGIN), self.px(40));
        let mine = self.px(108);
        let area = rect(client.right - side - mine, self.px(14), mine, high);
        self.put_top(self.my_pc, area);
        let room = area.left - self.px(12) - side;
        let area = rect(side, self.px(14), room.min(self.px(520)), high);
        self.put_top(self.search, area);
        let mut left = self.px(MARGIN - 10);
        let font = self.fonts.get(Font::Bold);
        if let Some(measure) = Canvas::new(1, 1, self.theme, self.dpi) {
            for (tab, hwnd) in self.tabs.iter().enumerate() {
                let width = measure.text_width(tab_name(tab), font) + self.px(28);
                self.put_top(*hwnd, rect(left, self.px(66), width, self.px(36)));
                left += width + self.px(2);
            }
        }
        let top = self.px(TOP);
        put(
            self.wall_window,
            rect(0, top, client.right, client.bottom - top),
            on_wall,
        );
        self.measure();
        self.show_page();
        win32::invalidate_tree(self.hwnd);
    }

    /// Fits the shelves and their scroll bar to the window.
    fn measure(&mut self) {
        let front = self.tab == 0 && self.query.is_empty();
        let hero = self.hero().is_some() || self.leads_to_coding();
        let counts: Vec<usize> = self.shelves.iter().map(|one| one.entries.len()).collect();
        // The bar takes room when it comes, so what fits is known only then.
        for _ in 0..2 {
            let view = client_of(self.wall_window);
            self.grid = Grid::new(view.right, self.dpi, hero, &counts, front);
            let height = self.grid.height;
            self.scroll = self.scroll.clamp(0, (height - view.bottom).max(0));
            let info = ui::SCROLLINFO {
                cbSize: size_of::<ui::SCROLLINFO>() as u32,
                fMask: ui::SIF_ALL,
                nMin: 0,
                nMax: height.max(1) - 1,
                nPage: view.bottom.max(0) as u32,
                nPos: self.scroll,
                nTrackPos: 0,
            };
            unsafe { controls::SetScrollInfo(self.wall_window, ui::SB_VERT, &info, 1) };
            if client_of(self.wall_window).right == view.right {
                break;
            }
        }
        self.order_pictures();
    }

    fn scroll_to(&mut self, to: i32) {
        self.scroll = to;
        self.hot = None;
        self.measure();
        self.redraw_wall();
    }

    fn redraw_wall(&self) {
        unsafe { gdi::InvalidateRect(self.wall_window, null(), 0) };
    }

    fn redraw_page(&self) {
        unsafe { gdi::InvalidateRect(self.hwnd, null(), 0) };
    }

    fn icon_address(&self, entry: Entry) -> Option<String> {
        match entry {
            Entry::App(index) => self.app_icon(&self.catalog.apps.get(index)?.id),
            Entry::Repo(index) => Some(self.repos.get(index)?.icon(&self.album)),
            Entry::Coding => None,
        }
    }

    fn app_icon(&self, id: &str) -> Option<String> {
        self.album.icon(id)
    }

    /// Asks for the pictures on and near what shows, and lets go of others
    /// when there are many.
    fn order_pictures(&mut self) {
        let mut wanted = Vec::new();
        if let Some(page) = &self.page {
            let side = self.px(paint::PAGE_ICON);
            let icon = match &page.what {
                What::App(app, _) => self.app_icon(&app.id),
                What::Repo(repo, _) => Some(repo.icon(&self.album)),
            };
            wanted.extend(icon.map(|icon| Key::icon(icon, side)));
            if let What::App(app, _) = &page.what {
                let screens = self.page_screens(&app.id, self.client());
                wanted.extend(screens.into_iter().map(|(key, _)| key));
            }
        }
        if self.grid.hero.is_some() {
            if let Some((_, app)) = self.hero() {
                let side = self.px(paint::HERO_ICON);
                wanted.extend(self.app_icon(&app.id).map(|icon| Key::icon(icon, side)));
                wanted.extend(self.hero_screen());
            }
            if self.leads_to_coding() {
                let icons = crate::store::coding::FACES;
                let icons = icons.into_iter().filter_map(|id| self.app_icon(id));
                wanted.extend(icons.map(|icon| Key::icon(icon, self.px(paint::CARD_ICON))));
            }
        }
        let height = client_of(self.wall_window).bottom;
        let side = self.px(paint::CARD_ICON);
        // What shows first, then what is just below and above.
        for (from, to) in [(0, height), (height, 2 * height), (-height / 2, 0)] {
            for (index, (area, ..)) in self.grid.cards.iter().enumerate() {
                let top = area.top - self.scroll;
                if top + self.px(84) > from && top < to {
                    let entry = self.entry_at(Spot::Card(index));
                    let icon = entry.and_then(|entry| self.icon_address(entry));
                    wanted.extend(icon.map(|icon| Key::icon(icon, side)));
                }
            }
        }
        if self.pictures.len() > 500 {
            self.pictures.retain(|key, _| wanted.contains(key));
        }
        wanted.retain(|key| !key.address.is_empty() && !self.pictures.contains_key(key));
        self.orders.want(wanted);
    }

    // The shelves.

    fn ring_shows(&self) -> bool {
        unsafe {
            let hidden = ui::SendMessageW(self.wall_window, ui::WM_QUERYUISTATE, 0, 0);
            input::GetFocus() == self.wall_window && hidden & ui::UISF_HIDEFOCUS as isize == 0
        }
    }

    /// Tells a screen reader what the arrow keys are on.
    fn announce(&self) {
        let entry = self.current.and_then(|spot| self.entry_at(spot));
        let words = match entry {
            Some(Entry::Coding) => "Set up coding in one go".into(),
            Some(Entry::App(index)) if self.coding => {
                let id = &self.catalog.apps[index].id;
                let name = crate::store::coding::find(id).map_or("", |tool| tool.name);
                let about = self.tool_words(id);
                format!("{name}, {}. {about}", self.tick_words(id))
            }
            Some(Entry::App(index)) => {
                let app = &self.catalog.apps[index];
                let here = if self.is_here(&app.id) {
                    ", on this PC"
                } else {
                    ""
                };
                format!("{} by {}{here}", app.name, maker(&app.id))
            }
            Some(Entry::Repo(index)) => {
                let repo = &self.repos[index];
                format!("{} by {}, {} stars", repo.name(), repo.owner(), repo.stars)
            }
            None => self.empty_words().0,
        };
        if win32::window_text(self.wall_window) != words {
            win32::set_text(self.wall_window, &words);
            let (what, whole) = (ui::EVENT_OBJECT_NAMECHANGE, ui::OBJID_CLIENT);
            unsafe { NotifyWinEvent(what, self.wall_window, whole, 0) };
        }
    }

    fn step(&mut self, to: Option<Spot>) {
        let Some(to) = to else {
            return;
        };
        self.current = Some(to);
        const SHOW_RINGS: usize = (ui::UISF_HIDEFOCUS << 16 | ui::UIS_CLEAR) as usize;
        unsafe { ui::SendMessageW(self.hwnd, ui::WM_CHANGEUISTATE, SHOW_RINGS, 0) };
        self.announce();
        let view = client_of(self.wall_window).bottom;
        let area = self.grid.area(to);
        let gap = self.px(12);
        // With the shelf's name above it.
        let top = (area.top - self.px(52)).max(0);
        let scroll = self.scroll.max(area.bottom + gap - view).min(top);
        self.scroll_to(scroll);
    }

    fn key(&mut self, key: u16) -> bool {
        let Some(at) = self.current else {
            return false;
        };
        let rows = client_of(self.wall_window).bottom / self.px(96);
        let far = |down| (0..rows.max(1)).fold(at, |at, _| self.grid.next(at, 0, down));
        let to = match key {
            input::VK_LEFT => Some(self.grid.next(at, -1, 0)),
            input::VK_RIGHT => Some(self.grid.next(at, 1, 0)),
            input::VK_UP => Some(self.grid.next(at, 0, -1)),
            input::VK_DOWN => Some(self.grid.next(at, 0, 1)),
            input::VK_PRIOR => Some(far(-1)),
            input::VK_NEXT => Some(far(1)),
            input::VK_HOME => self.grid.first(),
            input::VK_END => self.grid.last(),
            input::VK_SPACE => {
                self.activate(at);
                return true;
            }
            _ => return false,
        };
        self.step(to);
        true
    }

    fn activate(&mut self, spot: Spot) {
        let Some(entry) = self.entry_at(spot) else {
            return;
        };
        self.current = Some(spot);
        match entry {
            Entry::Coding => self.show_coding(true),
            Entry::App(index) if self.coding => {
                self.tick(&self.catalog.apps[index].id.clone());
            }
            Entry::App(index) => self.open_app(self.catalog.apps[index].clone()),
            Entry::Repo(index) => self.open_repo(self.repos[index].clone()),
        }
    }

    // The pages.

    fn open_app(&mut self, app: App) {
        let window = self.hwnd as isize;
        let wanted = app.clone();
        std::thread::spawn(move || {
            let about = read_about(&wanted);
            post(window, News::About(wanted.id, about));
        });
        let busy = self.work.as_ref().is_some_and(|(id, _)| *id == app.id);
        self.open(Page {
            what: What::App(Box::new(app), None),
            note: busy.then(|| (IN_WINGET.into(), false)),
        });
    }

    fn open_repo(&mut self, repo: Repo) {
        let window = self.hwnd as isize;
        let wanted = repo.clone();
        std::thread::spawn(move || {
            let full = wanted.full.clone();
            post(window, News::Release(full, read_release(wanted)));
        });
        self.open(Page {
            what: What::Repo(repo, None),
            note: None,
        });
    }

    fn open(&mut self, page: Page) {
        self.page = Some(page);
        self.layout();
        let first = self.buttons.iter().find(|(id, hwnd)| {
            let shown = unsafe { ui::IsWindowVisible(*hwnd) != 0 };
            [GET, BACK].contains(id) && shown
        });
        if let Some((_, hwnd)) = first {
            win32::focus(*hwnd);
        }
    }

    fn close(&mut self) {
        if self.page.take().is_some() {
            self.layout();
            win32::focus(self.wall_window);
        }
    }

    /// The page's buttons that show now, with their places in the window.
    fn page_places(&self) -> Vec<(i32, RECT)> {
        let Some(page) = &self.page else {
            return if self.coding {
                self.coding_places()
            } else {
                Vec::new()
            };
        };
        let client = self.client();
        let mut places = vec![(
            BACK,
            rect(self.px(18), self.px(14), self.px(92), self.px(40)),
        )];
        let mut right = client.right - self.px(MARGIN);
        let mut row = |id: i32, width: i32| {
            let area = rect(
                right - self.px(width),
                self.px(PAGE_TOP + 26),
                self.px(width),
                self.px(44),
            );
            right = area.left - self.px(10);
            places.push((id, area));
        };
        match &page.what {
            What::App(app, details) => {
                row(GET, 132);
                if self.is_here(&app.id) {
                    row(REMOVE, 108);
                }
                if details
                    .as_ref()
                    .is_some_and(|about| !about.website.is_empty())
                {
                    row(SITE, 96);
                }
            }
            What::Repo(repo, release) => {
                row(SITE, 156);
                if self.saved.contains_key(&repo.full) {
                    row(SHOW, 136);
                    row(OPEN, 92);
                }
                let files = release.iter().flat_map(|release| &release.files);
                for (index, _) in (0..).zip(files.take(MOST_FILES)) {
                    let area = self.file_row(client, index);
                    let wide = self.px(116);
                    let left = area.right - self.px(14) - wide;
                    let top = area.top + self.px(12);
                    places.push((FILE + index, rect(left, top, wide, self.px(36))));
                }
            }
        }
        places
    }

    fn words_on(&self, id: i32) -> String {
        if id == GET && self.page.is_none() {
            return self.install_words();
        }
        let working = !self.is_idle();
        match (id, self.page.as_ref().map(|page| &page.what)) {
            (MY_PC, _) => "My PC",
            (BACK, _) => "Back",
            (GET, Some(What::App(app, _))) => match &self.work {
                Some((id, true)) if *id == app.id => "Installing…",
                _ if self.is_here(&app.id) => "On this PC",
                _ => "Get",
            },
            (REMOVE, _) if working => "Working…",
            (REMOVE, _) => "Uninstall",
            (SITE, Some(What::App(..))) => "Website",
            (SITE, _) => "Look on GitHub",
            (OPEN, _) => "Open it",
            (SHOW, _) => "Show in folder",
            (_, Some(What::Repo(_, Some(release)))) => {
                let file = release.files.get((id - FILE) as usize);
                let mine = |saving: &Saving| file.is_some_and(|file| file.name == saving.name);
                if self.saving.as_ref().is_some_and(mine) {
                    "Stop"
                } else {
                    "Download"
                }
            }
            _ => "",
        }
        .into()
    }

    fn is_on(&self, id: i32) -> bool {
        match (id, self.page.as_ref().map(|page| &page.what)) {
            (GET, None) => self.can_install(),
            (GET, Some(What::App(app, _))) => self.is_idle() && !self.is_here(&app.id),
            (REMOVE, _) => self.is_idle(),
            _ if (FILE..TAB).contains(&id) => self.saving.is_none() || self.words_on(id) == "Stop",
            _ => true,
        }
    }

    /// Puts the page's buttons in their places, with words for a screen reader.
    fn show_page(&mut self) {
        let places = self.page_places();
        for (id, hwnd) in &self.buttons {
            match places.iter().find(|(other, _)| other == id) {
                Some((_, area)) => {
                    let mut words = self.words_on(*id);
                    if let Some(What::Repo(_, Some(release))) =
                        self.page.as_ref().map(|page| &page.what)
                    {
                        let file = release.files.get((*id - FILE).max(0) as usize);
                        if let Some(file) = file.filter(|_| *id >= FILE) {
                            words = format!("{words} {}", file.name);
                        }
                    }
                    if win32::window_text(*hwnd) != words {
                        win32::set_text(*hwnd, &words);
                    }
                    unsafe { input::EnableWindow(*hwnd, self.is_on(*id).into()) };
                    put(*hwnd, *area, true);
                }
                None => unsafe {
                    ui::ShowWindow(*hwnd, ui::SW_HIDE);
                },
            }
        }
        if self.page.is_some() || self.coding {
            // A button that had the keyboard may be gone or off.
            unsafe {
                let focus = input::GetFocus();
                let lost = ui::IsWindowVisible(focus) == 0 || input::IsWindowEnabled(focus) == 0;
                if focus != self.hwnd && !focus.is_null() && lost {
                    win32::focus(self.buttons[0].1);
                }
            }
            win32::invalidate_tree(self.hwnd);
        }
    }

    fn command(&mut self, id: i32) {
        if id >= TAB {
            self.tab = (id - TAB) as usize;
            if self.tab != GITHUB && !self.query.is_empty() {
                // A kind and a search at once would hide one of them.
                win32::set_text(self.search, "");
            }
            self.start_over();
            self.ask_github();
            unsafe { gdi::InvalidateRect(self.search, null(), 0) };
            return;
        }
        if id == MY_PC {
            let own = std::env::current_exe();
            let started = own.and_then(|exe| Command::new(exe).arg("my-pc").spawn());
            if let Err(error) = started {
                win32::show_error(self.hwnd, &format!("My PC did not open: {error}"));
            }
            return;
        }
        let Some(page) = &self.page else {
            match id {
                BACK => self.show_coding(false),
                GET => self.install_tools(),
                _ => {}
            }
            return;
        };
        match (id, &page.what) {
            (BACK, _) => self.close(),
            (GET, What::App(app, _)) if self.is_on(GET) => {
                let id = app.id.clone();
                self.run_winget(id, true);
            }
            (REMOVE, What::App(app, _)) if self.is_on(REMOVE) => {
                let question = format!("Uninstall {}?", app.name);
                let id = app.id.clone();
                if self.confirm(&question) {
                    self.run_winget(id, false);
                }
            }
            (SITE, What::App(_, Some(about))) => self.start(&about.website.clone(), "The page"),
            (SITE, What::Repo(repo, _)) => self.start(&repo.page(), "The page"),
            (OPEN, What::Repo(repo, _)) => {
                let Some(file) = self.saved.get(&repo.full).cloned() else {
                    return;
                };
                let question = format!(
                    "Open {}?\n\nIt comes from {} on GitHub, and nobody has checked it for you. \
                     Open it only if you trust them.",
                    file.file_name().unwrap_or_default().to_string_lossy(),
                    repo.owner()
                );
                if self.confirm(&question) {
                    self.start(&file.to_string_lossy(), "The file");
                }
            }
            (SHOW, What::Repo(repo, _)) => {
                let file = self.saved.get(&repo.full).cloned();
                let shown = file.map(|file| {
                    let mut explorer = Command::new("explorer.exe");
                    // Explorer wants the quotes around the path only.
                    explorer.raw_arg(format!("/select,\"{}\"", file.display()));
                    explorer.spawn()
                });
                if let Some(Err(error)) = shown {
                    self.note(&format!("The folder did not open: {error}."), true);
                }
            }
            (id, What::Repo(_, Some(_))) if id >= FILE => self.download((id - FILE) as usize),
            _ => {}
        }
    }

    fn confirm(&self, question: &str) -> bool {
        let (question, title) = (wide(question), wide("Packages"));
        let how = ui::MB_YESNO | ui::MB_DEFBUTTON2 | ui::MB_ICONQUESTION;
        unsafe { ui::MessageBoxW(self.hwnd, question.as_ptr(), title.as_ptr(), how) == ui::IDYES }
    }

    /// Opens a web page or a file the way a double click does.
    fn start(&mut self, what: &str, named: &str) {
        let (open, file) = (wide("open"), wide(what));
        let how = ui::SW_SHOWNORMAL;
        let none = null();
        let code = unsafe {
            ShellExecuteW(self.hwnd, open.as_ptr(), file.as_ptr(), none, none, how) as usize
        };
        // 1223: the user said no to Windows' own question.
        let refused = std::io::Error::last_os_error().raw_os_error() == Some(1223);
        if code <= 32 && !refused {
            self.note(&format!("{named} did not open (code {code})."), true);
        }
    }

    /// WinGet does the work in its own window: its questions about licence
    /// terms are for the user, and nothing is accepted ahead.
    fn run_winget(&mut self, id: String, install: bool) {
        self.work = Some((id.clone(), install));
        self.note(IN_WINGET, false);
        let args = if install {
            install_args(&id)
        } else {
            uninstall_args(&id)
        };
        let window = self.hwnd as isize;
        std::thread::spawn(move || {
            let run = Command::new("winget")
                .args(args)
                .creation_flags(CREATE_NEW_CONSOLE)
                .status();
            // What is on this PC then says more than the exit code.
            post(
                window,
                match run {
                    Ok(_) => News::Done(id),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => News::Failed(
                        "WinGet is not on this PC. Install App Installer from the Microsoft Store."
                            .into(),
                    ),
                    Err(error) => News::Failed(format!("WinGet could not start: {error}.")),
                },
            );
        });
    }

    fn download(&mut self, index: usize) {
        if let Some(saving) = &self.saving {
            saving.stop.store(true, Ordering::Relaxed);
            return;
        }
        let Some(What::Repo(repo, Some(release))) = self.page.as_ref().map(|page| &page.what)
        else {
            return;
        };
        let Some(file) = release.files.get(index).cloned() else {
            return;
        };
        let (window, repo) = (self.hwnd as isize, repo.full.clone());
        let stop = Arc::new(AtomicBool::new(false));
        self.saving = Some(Saving {
            repo: repo.clone(),
            name: file.name.clone(),
            got: 0,
            whole: Some(file.size),
            stop: stop.clone(),
        });
        self.note(&format!("Downloading {}…", file.name), false);
        std::thread::spawn(move || {
            let mut told = std::time::Instant::now();
            let name = github::safe_name(&file.name);
            let sum = file.sha256.as_deref();
            let saved = net::download(&file.address, &name, sum, &mut |got, whole| {
                if told.elapsed() > Duration::from_millis(200) {
                    told = std::time::Instant::now();
                    post(window, News::Progress(got, whole));
                }
                !stop.load(Ordering::Relaxed)
            });
            post(window, News::Saved(repo, saved));
        });
    }

    /// Enter, wherever the keyboard is.
    fn enter(&mut self) {
        let focus = unsafe { input::GetFocus() };
        if focus == self.search {
            if self.tab != GITHUB {
                if !self.query.is_empty() {
                    self.activate(Spot::Card(0));
                }
            } else if let Some(full) = github::linked(&self.query) {
                self.open_repo(Repo {
                    full,
                    ..Repo::default()
                });
            } else {
                self.ask_github();
            }
        } else if focus == self.wall_window {
            if let Some(spot) = self.current.filter(|_| self.page.is_none()) {
                self.activate(spot);
            }
        } else {
            self.command(unsafe { ui::GetDlgCtrlID(focus) });
        }
    }

    fn escape(&mut self) {
        if self.page.is_some() {
            self.close();
        } else if self.coding {
            self.show_coding(false);
        } else if !self.query.is_empty() {
            win32::set_text(self.search, "");
        }
    }

    fn typed(&mut self) {
        let query = win32::window_text(self.search).trim().to_owned();
        if query == self.query {
            return;
        }
        self.query = query;
        if github::linked(&self.query).is_some() && self.tab != GITHUB {
            // A link to a project works everywhere.
            self.tab = GITHUB;
        }
        if self.tab == GITHUB {
            // GitHub is asked when the typing stops.
            unsafe { ui::SetTimer(self.hwnd, TYPED, 700, None) };
            for tab in &self.tabs {
                unsafe { gdi::InvalidateRect(*tab, null(), 0) };
            }
            self.redraw_wall();
        } else {
            self.start_over();
        }
    }

    fn draw(&self, hdc: gdi::HDC) {
        let client = self.client();
        if let Some(mut paint) = Canvas::new(client.right, client.bottom, self.theme, self.dpi) {
            paint.fill(paint.all, self.theme.background);
            if self.page.is_some() {
                self.draw_page(&mut paint);
            } else if self.coding {
                self.draw_coding_head(&mut paint);
            }
            paint.present(hdc, 0, 0);
        }
    }
}

const IN_WINGET: &str = "WinGet's own window shows the progress and asks about licence terms.";

fn tab_name(tab: usize) -> &'static str {
    match tab {
        0 => "Discover",
        GITHUB => "GitHub",
        kind => KINDS[kind - 1].name,
    }
}

/// `Mozilla.Firefox` is by Mozilla.
fn maker(id: &str) -> &str {
    id.split('.').next().unwrap_or(id)
}

/// `17,532`.
fn grouped(count: usize) -> String {
    if count < 1000 {
        return count.to_string();
    }
    format!("{},{:03}", grouped(count / 1000), count % 1000)
}

fn client_of(hwnd: HWND) -> RECT {
    let mut client = RECT::default();
    unsafe { ui::GetClientRect(hwnd, &mut client) };
    client
}

fn put(hwnd: HWND, area: RECT, shown: bool) {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let show = if shown {
        ui::SWP_SHOWWINDOW
    } else {
        ui::SWP_HIDEWINDOW
    };
    let how = show | ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
    unsafe { ui::SetWindowPos(hwnd, null_mut(), area.left, area.top, width, height, how) };
}

/// Hands something from a thread to the window. `false` when it is gone.
fn post(window: isize, news: News) -> bool {
    let news = Box::into_raw(Box::new(news));
    unsafe {
        let sent = ui::PostMessageW(window as HWND, WM_NEWS, 0, news as isize) != 0;
        if !sent {
            drop(Box::from_raw(news));
        }
        sent
    }
}

const EM_SETSEL: u32 = 0xB1;
const EM_SETMARGINS: u32 = 0xD3;
const EC_LEFTMARGIN: usize = 1;

/// The magnifier in the search box, and its words while it is empty.
unsafe extern "system" fn search_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    if message == ui::WM_CHAR && wparam == 1 {
        // Ctrl+A.
        ui::SendMessageW(hwnd, EM_SETSEL, 0, -1);
        return 0;
    }
    let result = DefSubclassProc(hwnd, message, wparam, lparam);
    let redraw = [
        ui::WM_PAINT,
        ui::WM_SETFOCUS,
        ui::WM_KILLFOCUS,
        ui::WM_CHAR,
        ui::WM_KEYDOWN,
        ui::WM_SETTEXT,
    ];
    if !redraw.contains(&message) {
        return result;
    }
    let Some(state) = state_of(ui::GetParent(hwnd)) else {
        return result;
    };
    let client = client_of(hwnd);
    let empty = ui::GetWindowTextLengthW(hwnd) == 0;
    let width = if empty { client.right } else { state.px(22) };
    let theme = state.theme;
    if let Some(mut paint) = Canvas::new(width, client.bottom, theme, state.dpi) {
        paint.fill(paint.all, theme.surface_raised);
        paint.magnifier((state.px(9), client.bottom / 2), theme.text_muted);
        if empty {
            let area = RECT {
                left: state.px(26),
                ..client
            };
            let words = if state.tab == GITHUB {
                "Find a project, or paste its GitHub link"
            } else {
                "Find an app"
            };
            let font = state.fonts.get(Font::Body);
            paint.text(words, area, font, theme.text_muted, LEFT);
        }
        let hdc = gdi::GetDC(hwnd);
        ui::HideCaret(hwnd);
        paint.present(hdc, 0, 0);
        ui::ShowCaret(hwnd);
        gdi::ReleaseDC(hwnd, hdc);
    }
    result
}

unsafe fn state_of<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA) as *mut State).as_mut()
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == ui::WM_CREATE {
        let state = Box::into_raw(State::create(hwnd));
        ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, state as isize);
        return 0;
    }
    let Some(state) = state_of(hwnd) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        WM_NEWS => {
            state.news(*Box::from_raw(lparam as *mut News));
            0
        }
        ui::WM_TIMER => {
            if wparam == TYPED {
                state.ask_github();
            }
            0
        }
        ui::WM_SIZE => {
            if wparam as u32 != ui::SIZE_MINIMIZED {
                state.layout();
            }
            0
        }
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            info.ptMinTrackSize.x = state.px(LEAST.0 + 16);
            info.ptMinTrackSize.y = state.px(LEAST.1 + 40);
            0
        }
        ui::WM_DPICHANGED => {
            let to = &*(lparam as *const RECT);
            state.refresh_fonts();
            let flags = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
            let (width, height) = (to.right - to.left, to.bottom - to.top);
            ui::SetWindowPos(hwnd, null_mut(), to.left, to.top, width, height, flags);
            state.layout();
            0
        }
        ui::WM_ACTIVATE => {
            if wparam & 0xFFFF == ui::WA_INACTIVE as usize {
                state.focus = input::GetFocus();
            } else if ui::IsIconic(hwnd) == 0 {
                state.look_for_list();
            }
            0
        }
        ui::WM_SETFOCUS => {
            let last = state.focus;
            let there = !last.is_null()
                && ui::IsWindowVisible(last) != 0
                && input::IsWindowEnabled(last) != 0;
            win32::focus(if there {
                last
            } else if state.page.is_some() {
                state.buttons[0].1
            } else {
                state.wall_window
            });
            0
        }
        ui::WM_MOUSEWHEEL => {
            if state.page.is_none() {
                ui::SendMessageW(state.wall_window, message, wparam, lparam);
            }
            0
        }
        // The back button of a mouse or a keyboard.
        ui::WM_APPCOMMAND
            if (lparam >> 16) & 0xFFF == 1 && (state.page.is_some() || state.coding) =>
        {
            state.escape();
            1
        }
        ui::WM_COMMAND => {
            let (id, code) = ((wparam & 0xFFFF) as i32, (wparam >> 16) as u32);
            match id {
                1 => state.enter(),
                2 => state.escape(),
                SEARCH if code == ui::EN_CHANGE => state.typed(),
                SEARCH => {}
                _ if [ui::BN_CLICKED, ui::BN_DOUBLECLICKED].contains(&code) => state.command(id),
                _ => {}
            }
            0
        }
        ui::WM_DRAWITEM => {
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            if let Some(paint) = state.face(item) {
                paint.present(item.hDC, 0, 0);
            }
            1
        }
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORSTATIC => {
            win32::static_colors(&state.brushes, wparam as gdi::HDC, true, false) as isize
        }
        // Painting covers everything, so there is nothing to erase.
        ui::WM_ERASEBKGND => 1,
        ui::WM_PAINT => {
            let mut paint = gdi::PAINTSTRUCT::default();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            state.draw(hdc);
            gdi::EndPaint(hwnd, &paint);
            0
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => {
            if win32::system_theme() != state.theme {
                state.refresh_theme();
            }
            0
        }
        ui::WM_DESTROY => {
            // Stops reading. An installation goes on in WinGet's own window.
            state.stop.cancel();
            if let Some(saving) = &state.saving {
                saving.stop.store(true, Ordering::Relaxed);
                // Long enough for the half file to be deleted.
                std::thread::sleep(Duration::from_millis(300));
            }
            ui::PostQuitMessage(0);
            0
        }
        ui::WM_NCDESTROY => {
            ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, 0);
            drop(Box::from_raw(state as *mut State));
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

unsafe extern "system" fn wall_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let Some(state) = state_of(ui::GetParent(hwnd)) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    let spot = || {
        let (x, y) = (lparam as i16, (lparam >> 16) as i16);
        state.grid.at(x.into(), i32::from(y) + state.scroll)
    };
    match message {
        ui::WM_MOUSEMOVE => {
            let hot = spot();
            if hot != state.hot {
                if state.hot.is_none() {
                    let mut track = input::TRACKMOUSEEVENT {
                        cbSize: size_of::<input::TRACKMOUSEEVENT>() as u32,
                        dwFlags: input::TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    input::TrackMouseEvent(&mut track);
                }
                state.hot = hot;
                state.redraw_wall();
            }
            0
        }
        controls::WM_MOUSELEAVE => {
            state.hot = None;
            state.redraw_wall();
            0
        }
        ui::WM_LBUTTONDOWN => {
            state.pressed = spot();
            win32::focus(hwnd);
            0
        }
        ui::WM_LBUTTONUP => {
            let spot = spot();
            let pressed = state.pressed.take();
            if let Some(spot) = spot.filter(|_| spot == pressed) {
                state.activate(spot);
            }
            0
        }
        ui::WM_MOUSEWHEEL => {
            state.wheel -= i32::from((wparam >> 16) as i16);
            // What is left of a notch counts next time.
            let step = state.px(120);
            let by = state.wheel * step / ui::WHEEL_DELTA as i32;
            state.wheel -= by * ui::WHEEL_DELTA as i32 / step;
            state.scroll_to(state.scroll + by);
            0
        }
        ui::WM_VSCROLL => {
            let mut info = ui::SCROLLINFO {
                cbSize: size_of::<ui::SCROLLINFO>() as u32,
                fMask: ui::SIF_ALL,
                ..Default::default()
            };
            ui::GetScrollInfo(hwnd, ui::SB_VERT, &mut info);
            let (line, page) = (state.px(60), info.nPage as i32 * 9 / 10);
            let to = match (wparam & 0xFFFF) as i32 {
                ui::SB_LINEUP => state.scroll - line,
                ui::SB_LINEDOWN => state.scroll + line,
                ui::SB_PAGEUP => state.scroll - page,
                ui::SB_PAGEDOWN => state.scroll + page,
                ui::SB_THUMBTRACK | ui::SB_THUMBPOSITION => info.nTrackPos,
                ui::SB_TOP => 0,
                ui::SB_BOTTOM => info.nMax,
                _ => return 0,
            };
            state.scroll_to(to);
            0
        }
        ui::WM_GETDLGCODE => (ui::DLGC_WANTARROWS | ui::DLGC_WANTCHARS) as isize,
        ui::WM_KEYDOWN if state.key(wparam as u16) => 0,
        ui::WM_CHAR => {
            // Typing looks for an app right away.
            let letter = char::from_u32(wparam as u32);
            if letter.is_some_and(char::is_alphanumeric) && !state.coding {
                win32::focus(state.search);
                ui::SendMessageW(state.search, EM_SETSEL, 0, -1);
                ui::SendMessageW(state.search, message, wparam, lparam);
            }
            0
        }
        ui::WM_SETFOCUS | ui::WM_KILLFOCUS | ui::WM_UPDATEUISTATE => {
            state.redraw_wall();
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        ui::WM_ERASEBKGND => 1,
        ui::WM_PAINT => {
            let mut paint = gdi::PAINTSTRUCT::default();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            if let Some(paint) = state.draw_wall(client_of(hwnd)) {
                paint.present(hdc, 0, 0);
            }
            gdi::EndPaint(hwnd, &paint);
            0
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
