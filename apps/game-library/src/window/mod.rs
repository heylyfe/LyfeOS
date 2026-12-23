//! Game Library's window: a wall of covers with the last game on top, and a page
//! for each game with Play and its settings.
#![allow(unsafe_code)]

mod covers;
mod paint;
mod wall;

use covers::{Made, Order, Picture, Size};
use design_tokens::ui::motion;
use design_tokens::ui::win32::canvas::{self, Canvas, LEFT};
use design_tokens::ui::win32::panel::ask_open;
use design_tokens::ui::win32::{self, wide, AppClass, Brushes, IconKind};
use design_tokens::ui::{Metrics, UiTheme};
use game_library_core::library::{self, Filter};
use game_library_core::saved::{own_key, Own, Saved};
use game_library_core::{find, system, Game, Source};
use paint::{Flight, Font, Fonts, ROW, ROWS, ROW_GAP};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use wall::{rect, Spot, Wall, MARGIN};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Accessibility::NotifyWinEvent;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const CLASS: &str = "LyfeOS.GameLibrary.Window";
const WALL_CLASS: &str = "LyfeOS.GameLibrary.Wall";
/// `lparam` is a boxed [`Made`].
const WM_PICTURE: u32 = ui::WM_APP;
/// `lparam` is a boxed list of games.
const WM_FOUND: u32 = ui::WM_APP + 1;
/// `lparam` is a boxed [`Program`].
const WM_PROGRAM: u32 = ui::WM_APP + 2;

const SEARCH: i32 = 100;
const ADD: i32 = 101;
const BACK: i32 = 102;
const PLAY: i32 = 103;
const FAVOURITE: i32 = 104;
const HIDE: i32 = 105;
const FAST: i32 = 106;
const QUIET: i32 = 107;
const PICK: i32 = 108;
const UNPICK: i32 = 109;
const PLACE: i32 = 110;
const FILTER: i32 = 200;
/// Every launcher with a button of its own, and All, Favourites and Hidden.
const MOST_FILTERS: usize = 14;

const FLY: usize = 1;
const STARTED: usize = 2;

/// In 96-DPI pixels.
const TOP: i32 = 64;
const LEAST: (i32, i32) = (860, 580);

/// A launcher needs a while before its game shows.
const STARTING: Duration = Duration::from_secs(8);
const LOOK_AGAIN: Duration = Duration::from_secs(20);

/// The game whose program was looked for, and what was found.
struct Program(String, Option<String>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Fast,
    Quiet,
    Cover,
    Place,
}

struct Page {
    key: String,
    /// The program that draws the game. `None` while it is not known.
    exe: Option<String>,
    /// It is still looked for.
    looking: bool,
    fast: bool,
    error: Option<String>,
}

/// The way from the wall to a page, or back.
struct Way {
    ends: Flight,
    start: Instant,
    opening: bool,
}

struct State {
    hwnd: HWND,
    wall_window: HWND,
    search: HWND,
    add: HWND,
    filter_buttons: Vec<HWND>,
    /// The page's buttons with their numbers, in the order Tab follows.
    buttons: Vec<(i32, HWND)>,
    theme: UiTheme,
    brushes: Brushes,
    dpi: u32,
    fonts: Fonts,
    /// `None` when what the user changed cannot be read: then it is not
    /// written over either.
    file: Option<PathBuf>,
    saved: Saved,
    /// As the launchers have them.
    found: Vec<Game>,
    /// With the user's own, sorted.
    games: Vec<Game>,
    scanning: bool,
    scanned: Option<Instant>,
    query: String,
    filter: Filter,
    filters: Vec<(Filter, String)>,
    /// The last game, when it is at the top.
    hero: Option<usize>,
    /// The games on the wall below it.
    order: Vec<usize>,
    wall: Wall,
    scroll: i32,
    wheel: i32,
    hot: Option<Spot>,
    pressed: Option<Spot>,
    current: Option<Spot>,
    page: Option<Page>,
    way: Option<Way>,
    starting: Option<(String, Instant)>,
    orders: Sender<Order>,
    round: usize,
    asked: HashSet<(Size, String)>,
    pictures: HashMap<(Size, String), Picture>,
    focus: HWND,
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
    let class = AppClass::register(CLASS, IconKind::GameLibrary, Some(window_proc))?;
    let name = wide(WALL_CLASS);
    let wall = ui::WNDCLASSEXW {
        cbSize: size_of::<ui::WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wall_proc),
        hCursor: unsafe { ui::LoadCursorW(null_mut(), ui::IDC_ARROW) },
        lpszClassName: name.as_ptr(),
        ..Default::default()
    };
    unsafe { ui::RegisterClassExW(&wall) };
    let hwnd = class.create("Game Library", 1104, 740, null())?;
    if let Some(state) = unsafe { state_of(hwnd) } {
        win32::focus(state.wall_window);
        if state.file.is_none() {
            let words = "Game Library cannot read what you changed before, so your favourites and \
                         covers are missing. Nothing you change now is kept. The file is \
                         games.json in AppData, LyfeOS, GameLibrary.";
            win32::show_error(hwnd, words);
        }
    }
    win32::message_loop()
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
        let label = win32::static_control(hwnd, 0, "Find a game", 0, 0, 0, 0);
        unsafe { ui::ShowWindow(label, ui::SW_HIDE) };
        let search = win32::edit(hwnd, SEARCH, "", 0, 0, 1, 1, false, false);
        unsafe { SetWindowSubclass(search, Some(search_proc), 8, 0) };
        let filter_buttons = (FILTER..).take(MOST_FILTERS);
        let filter_buttons = filter_buttons.map(|id| button(id, "")).collect();
        let add = button(ADD, "Add a game");
        let wall_window = {
            let class = wide(WALL_CLASS);
            let style = ui::WS_CHILD | ui::WS_VISIBLE | ui::WS_TABSTOP | ui::WS_VSCROLL;
            let (none, menu) = (null_mut(), null_mut());
            unsafe {
                let name = null();
                ui::CreateWindowExW(
                    0,
                    class.as_ptr(),
                    name,
                    style,
                    0,
                    0,
                    1,
                    1,
                    hwnd,
                    menu,
                    none,
                    null(),
                )
            }
        };
        let buttons = [
            BACK, PLAY, FAVOURITE, HIDE, FAST, QUIET, PICK, UNPICK, PLACE,
        ]
        .map(|id| {
            (
                id,
                button(id, if id == BACK { "All games" } else { "Play" }),
            )
        });
        let file = system::saved_file().ok();
        let read = file.as_deref().map(Saved::read);
        let (file, saved) = match read {
            Some(Ok(saved)) => (file, saved),
            _ => (None, Saved::default()),
        };
        let mut state = Box::new(Self {
            hwnd,
            wall_window,
            search,
            add,
            filter_buttons,
            buttons: buttons.to_vec(),
            theme: win32::system_theme(),
            brushes: Brushes::new(),
            dpi: 96,
            fonts: Fonts::new(96),
            file,
            saved,
            found: Vec::new(),
            games: Vec::new(),
            scanning: false,
            scanned: None,
            query: String::new(),
            filter: Filter::All,
            filters: Vec::new(),
            hero: None,
            order: Vec::new(),
            wall: Wall::new(1, 96, false, 0),
            scroll: 0,
            wheel: 0,
            hot: None,
            pressed: None,
            current: None,
            page: None,
            way: None,
            starting: None,
            orders: covers::start(hwnd),
            round: 0,
            asked: HashSet::new(),
            pictures: HashMap::new(),
            focus: null_mut(),
        });
        state.refresh_fonts();
        state.fit_screen();
        state.refresh_theme();
        state.look_for_games();
        state.collect();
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
        self.round += 1;
        self.pictures.clear();
        self.asked.clear();
    }

    fn refresh_theme(&mut self) {
        self.theme = win32::system_theme();
        self.brushes.refresh();
        canvas::blend_title_bar(self.hwnd, &self.theme);
        canvas::theme_scroll_bars(self.wall_window, &self.theme);
        win32::invalidate_tree(self.hwnd);
    }

    // What there is.

    fn look_for_games(&mut self) {
        let recent = self.scanned.is_some_and(|time| time.elapsed() < LOOK_AGAIN);
        if self.scanning || recent {
            return;
        }
        self.scanning = true;
        let window = self.hwnd as isize;
        std::thread::spawn(move || post(window, WM_FOUND, find::games()));
    }

    /// Everything that was found and changed, put together again.
    fn collect(&mut self) {
        let current = self.current_game().map(|game| game.key.clone());
        self.games = library::collect(self.found.clone(), &self.saved);
        let key = self.page.as_ref().map(|page| page.key.clone());
        if key.is_some_and(|key| !self.games.iter().any(|game| game.key == key)) {
            // It was uninstalled meanwhile.
            self.finish_way();
            self.page = None;
        }
        self.refresh_list(current);
    }

    /// Saves what the user changed. A failure shows on the open page.
    fn save(&mut self) {
        self.saved.set_quiet(&self.games);
        let result = match &self.file {
            Some(file) => self.saved.write(file).map_err(|error| error.to_string()),
            None => Err("games.json cannot be read".into()),
        };
        if let (Err(error), Some(page)) = (result, &mut self.page) {
            page.error = Some(format!(
                "This is not kept after you close Game Library: {error}"
            ));
        }
    }

    fn change(&mut self, change: impl FnOnce(&mut game_library_core::saved::About)) {
        let Some(page) = &mut self.page else {
            return;
        };
        page.error = None;
        self.saved.change(&page.key, change);
        self.save();
        self.collect();
        self.show_page();
    }

    /// What the search box and the buttons leave over. `keep` stays the
    /// current game if it is still there.
    fn refresh_list(&mut self, keep: Option<String>) {
        self.fit_filters();
        let mut order = library::shown(&self.games, &self.saved, &self.filter, &self.query);
        let first = order.first().copied();
        let played = first.is_some_and(|index| self.games[index].last_played.is_some());
        let on_top = self.filter == Filter::All && self.query.is_empty() && played;
        self.hero = first.filter(|_| on_top);
        if on_top {
            order.remove(0);
        }
        self.order = order;
        self.hot = None;
        self.pressed = None;
        let index = keep.and_then(|key| self.place_of(&key));
        self.layout();
        self.current = index.map(Spot::Cover).or(self.wall.first());
        self.announce();
    }

    /// Where a game is on the wall, below the top.
    fn place_of(&self, key: &str) -> Option<usize> {
        self.order
            .iter()
            .position(|game| self.games[*game].key == key)
    }

    fn current_game(&self) -> Option<&Game> {
        self.game_at(self.current?)
    }

    fn game_at(&self, spot: Spot) -> Option<&Game> {
        let index = match spot {
            Spot::HeroPlay | Spot::HeroSettings => self.hero?,
            Spot::Cover(at) | Spot::CoverPlay(at) => *self.order.get(at)?,
        };
        self.games.get(index)
    }

    fn open_game(&self) -> Option<(&Page, &Game)> {
        let page = self.page.as_ref()?;
        let game = self.games.iter().find(|game| game.key == page.key)?;
        Some((page, game))
    }

    fn is_starting(&self, key: &str) -> bool {
        let starting = self.starting.as_ref();
        starting.is_some_and(|(other, since)| other == key && since.elapsed() < STARTING)
    }

    fn about(&self, game: &Game) -> String {
        if self.is_starting(&game.key) {
            return "Starting…".into();
        }
        library::about(game, system::now())
    }

    // Where everything is.

    /// As many launchers beside the search box as there is room for.
    fn fit_filters(&mut self) {
        let left = self.px(MARGIN + 260 + 12);
        let room = self.client().right - left - self.px(MARGIN + 124 + 12);
        let font = self.fonts.get(Font::Bold);
        let Some(measure) = Canvas::new(1, 1, self.theme, self.dpi) else {
            return;
        };
        let side = self.px(26);
        let width = |words: &str| measure.text_width(words, font) + side;
        for launchers in (1..=MOST_FILTERS - 3).rev() {
            self.filters = library::filters(&self.games, &self.saved, launchers);
            let whole: i32 = self.filters.iter().map(|(_, words)| width(words)).sum();
            if whole <= room {
                break;
            }
        }
        self.filters.truncate(MOST_FILTERS);
        if self.games.is_empty() {
            self.filters.clear();
        }
        if !self
            .filters
            .iter()
            .any(|(filter, _)| *filter == self.filter)
        {
            // "Other" holds other launchers in a window of another size.
            let same = self.filters.iter().find(|(filter, _)| {
                matches!((filter, &self.filter), (Filter::From(new), Filter::From(old))
                    if old.iter().all(|source| new.contains(source)))
            });
            self.filter = same.map_or(Filter::All, |(filter, _)| filter.clone());
        }
        let mut left = left;
        let widths: Vec<i32> = self.filters.iter().map(|(_, words)| width(words)).collect();
        let on_wall = self.on_wall();
        for (index, hwnd) in self.filter_buttons.iter().enumerate() {
            let (width, words) = match self.filters.get(index) {
                Some((_, words)) => (widths[index], words.as_str()),
                None => (0, ""),
            };
            let area = rect(left, self.px(16), width, self.px(36));
            put(*hwnd, area, on_wall && width > 0);
            if win32::window_text(*hwnd) != words {
                win32::set_text(*hwnd, words);
            }
            left += width;
        }
    }

    /// The wall shows, or is about to.
    fn on_wall(&self) -> bool {
        match &self.way {
            Some(way) => !way.opening,
            None => self.page.is_none(),
        }
    }

    fn layout(&mut self) {
        let client = self.client();
        if client.right == 0 {
            return;
        }
        let on_wall = self.on_wall();
        // What goes away does so first, or it shows through for a moment.
        if on_wall {
            self.show_page();
        }
        let search = rect(self.px(MARGIN), self.px(14), self.px(260), self.px(40));
        put(self.search, search, on_wall);
        let add = self.px(124);
        let add = rect(
            client.right - self.px(MARGIN) - add,
            self.px(14),
            add,
            self.px(40),
        );
        put(self.add, add, on_wall);
        self.fit_filters();
        let top = self.px(TOP);
        let area = rect(0, top, client.right, client.bottom - top);
        // It also shows the way to a page and back.
        put(self.wall_window, area, on_wall || self.way.is_some());
        self.measure();
        self.show_page();
        win32::invalidate_tree(self.hwnd);
    }

    /// Fits the wall and its scroll bar to the window.
    fn measure(&mut self) {
        // The bar takes room when it comes, so what fits is known only then.
        for _ in 0..2 {
            let view = client_of(self.wall_window);
            self.wall = Wall::new(view.right, self.dpi, self.hero.is_some(), self.order.len());
            let height = self.wall.height();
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
        if self.way.is_some() {
            return;
        }
        self.scroll = to;
        self.hot = None;
        self.measure();
        self.redraw_wall();
    }

    fn redraw_wall(&self) {
        unsafe { gdi::InvalidateRect(self.wall_window, null(), 0) };
    }

    /// Asks for the pictures near what shows, and lets go of the far ones.
    fn order_pictures(&mut self) {
        let height = client_of(self.wall_window).bottom;
        let near = self.wall.on_screen(self.scroll - height / 2, 2 * height);
        let small = self.wall.cover_size();
        let mut wanted: Vec<(Size, usize, (i32, i32))> = near
            .map(|index| (Size::Small, self.order[index], small))
            .collect();
        if let Some(hero) = self.hero {
            let (_, area) = self.wall.hero_parts();
            let size = (area.right - area.left, area.bottom - area.top);
            if size.0 > 0 {
                wanted.push((Size::Wide, hero, size));
            }
        }
        if let Some((page, _)) = self.open_game() {
            let index = self.games.iter().position(|game| game.key == page.key);
            let (width, height) = paint::PAGE_COVER;
            let size = (self.px(width), self.px(height));
            wanted.extend(index.map(|index| (Size::Large, index, size)));
        }
        for (size, index, (width, height)) in wanted {
            let game = &self.games[index];
            let key = (size, game.key.clone());
            // One of another size is drawn stretched until the new one is there.
            let old = self.pictures.get(&key);
            let fits = old.is_some_and(|old| (old.width, old.height) == (width, height));
            if !fits && self.asked.insert(key) {
                let _ = self.orders.send(Order {
                    round: self.round,
                    size,
                    width,
                    height,
                    game: game.clone(),
                    own: self.saved.about(&game.key).cover,
                });
            }
        }
        let far = self.wall.on_screen(self.scroll - 3 * height, 7 * height);
        let keys = far.map(|index| self.games[self.order[index]].key.as_str());
        let mut keep: HashSet<&str> = keys.collect();
        let page = self.page.as_ref().map(|page| page.key.as_str());
        keep.extend(page);
        let hero = self.hero.map(|hero| self.games[hero].key.as_str());
        self.pictures.retain(|(size, key), _| match size {
            Size::Small => keep.contains(key.as_str()),
            Size::Large => page == Some(key),
            Size::Wide => hero == Some(key),
        });
    }

    fn picture(&mut self, made: Made) {
        if made.round != self.round {
            return;
        }
        // A picture from Epic's server is a file on this PC now.
        for game in self.games.iter_mut().chain(&mut self.found) {
            if game.key == made.key {
                game.cover = made.cover.clone();
                game.wide = made.wide.clone();
            }
        }
        let key = (made.size, made.key);
        self.asked.remove(&key);
        self.pictures.insert(key, made.picture);
        // The window may have another size by now.
        self.order_pictures();
        self.redraw_wall();
        if self.page.is_some() {
            let cover = self.page_cover();
            let area = RECT {
                top: cover.top + self.px(TOP),
                bottom: cover.bottom + self.px(TOP),
                ..cover
            };
            unsafe { gdi::InvalidateRect(self.hwnd, &area, 0) };
        }
    }

    /// Makes one game's pictures again.
    fn forget_pictures(&mut self, key: &str) {
        for size in [Size::Small, Size::Large] {
            let key = (size, key.to_owned());
            self.asked.remove(&key);
            self.pictures.remove(&key);
        }
    }

    // The wall.

    fn ring_shows(&self) -> bool {
        unsafe {
            let hidden = ui::SendMessageW(self.wall_window, ui::WM_QUERYUISTATE, 0, 0);
            input::GetFocus() == self.wall_window && hidden & ui::UISF_HIDEFOCUS as isize == 0
        }
    }

    /// Tells a screen reader what the arrow keys are on.
    fn announce(&self) {
        let words = match (self.current, self.current_game()) {
            (Some(Spot::HeroPlay), Some(game)) => {
                format!("Play {}. {}", game.name, self.about(game))
            }
            (Some(Spot::HeroSettings), Some(game)) => format!("Game settings of {}", game.name),
            (Some(Spot::Cover(at)), Some(game)) => {
                let (name, from) = (&game.name, game.source.name());
                format!("{name}, {from}, {} of {}", at + 1, self.order.len())
            }
            _ => "No games".into(),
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
        let area = self.wall.area(to);
        let gap = self.px(12);
        let top = match to {
            // All of the last game, not only its buttons.
            Spot::HeroPlay | Spot::HeroSettings => 0,
            _ => area.top - gap,
        };
        let scroll = self.scroll.max(area.bottom + gap - view).min(top);
        self.scroll_to(scroll);
    }

    fn key(&mut self, key: u16) -> bool {
        let Some(at) = self.current else {
            return false;
        };
        let last = self.order.len().checked_sub(1).map(Spot::Cover);
        let rows = client_of(self.wall_window).bottom / self.wall.row_height();
        let far = |across, down| {
            let steps = 0..rows.max(1);
            Some(steps.fold(at, |at, _| self.wall.next(at, across, down)))
        };
        let to = match key {
            input::VK_LEFT => Some(self.wall.next(at, -1, 0)),
            input::VK_RIGHT => Some(self.wall.next(at, 1, 0)),
            input::VK_UP => Some(self.wall.next(at, 0, -1)),
            input::VK_DOWN => Some(self.wall.next(at, 0, 1)),
            input::VK_PRIOR => far(0, -1),
            input::VK_NEXT => far(0, 1),
            input::VK_HOME => self.wall.first(),
            input::VK_END => last.or(self.wall.first()),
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
        let Some(key) = self.game_at(spot).map(|game| game.key.clone()) else {
            return;
        };
        match spot {
            Spot::HeroPlay | Spot::CoverPlay(_) => self.play(&key),
            Spot::HeroSettings | Spot::Cover(_) => {
                self.current = Some(spot);
                self.open(&key);
            }
        }
    }

    fn play(&mut self, key: &str) {
        // A second click while the launcher is still busy.
        if self.is_starting(key) {
            return;
        }
        let Some(game) = self.games.iter().find(|game| game.key == key) else {
            return;
        };
        if let Err(error) = system::start(&game.start) {
            let error = format!("{} did not start. {error}.", game.name);
            if self.page.is_none() {
                self.open(key);
            }
            if let Some(page) = &mut self.page {
                page.error = Some(error);
            }
            self.show_page();
            return;
        }
        self.starting = Some((key.to_owned(), Instant::now()));
        let wait = STARTING.as_millis() as u32 + 50;
        unsafe { ui::SetTimer(self.hwnd, STARTED, wait, None) };
        if let Some(page) = &mut self.page {
            page.error = None;
        }
        self.saved
            .change(key, |about| about.played = Some(system::now()));
        self.save();
        self.collect();
        self.show_page();
    }

    // A game's page.

    fn open(&mut self, key: &str) {
        let Some(game) = self.games.iter().find(|game| game.key == key) else {
            return;
        };
        self.page = Some(Page {
            key: key.to_owned(),
            exe: None,
            looking: false,
            fast: false,
            error: None,
        });
        // Windows knows games from the Store by another name than their file.
        if game.source != Source::Xbox {
            match game.exe.clone() {
                Some(exe) => self.program(Program(key.to_owned(), Some(exe))),
                None if game.folder.is_empty() => {}
                None => {
                    if let Some(page) = &mut self.page {
                        page.looking = true;
                    }
                    let (window, key) = (self.hwnd as isize, key.to_owned());
                    let folder = game.folder.clone();
                    std::thread::spawn(move || {
                        let exe = find::main_program(&folder);
                        post(window, WM_PROGRAM, Program(key, exe));
                    });
                }
            }
        }
        self.order_pictures();
        self.fly(true);
    }

    fn close(&mut self) {
        self.finish_way();
        if self.page.is_some() {
            self.fly(false);
        }
    }

    fn program(&mut self, Program(key, exe): Program) {
        if let Some(page) = self.page.as_mut().filter(|page| page.key == key) {
            page.fast = exe.as_deref().is_some_and(system::has_fast_card);
            page.exe = exe;
            page.looking = false;
            self.show_page();
        }
    }

    /// Starts the way to the open page, or from it back to the wall.
    fn fly(&mut self, opening: bool) {
        let client = self.client();
        let still = motion::reduced_motion() || client.right == 0;
        let area = RECT {
            bottom: client.bottom - self.px(TOP),
            ..client
        };
        let key = self.page.as_ref().map(|page| page.key.clone());
        let place = key.and_then(|key| self.place_of(&key));
        let height = area.bottom;
        let shows = place.filter(|at| self.wall.on_screen(self.scroll, height).contains(at));
        self.hot = None;
        // The wall is as wide as its window without a scroll bar.
        let view = RECT {
            right: client_of(self.wall_window).right,
            ..area
        };
        let view = if view.right > 1 { view } else { area };
        let ends = if still {
            None
        } else {
            self.flight_ends(view, shows)
        };
        self.way = ends.map(|ends| Way {
            ends,
            start: Instant::now(),
            opening,
        });
        if self.way.is_none() {
            self.arrive(opening);
            return;
        }
        self.layout();
        if let Some(way) = &mut self.way {
            way.start = Instant::now();
        }
        unsafe {
            gdi::UpdateWindow(self.hwnd);
            ui::SetTimer(self.hwnd, FLY, 10, None);
        }
    }

    fn fly_on(&mut self) {
        let whole = Duration::from_millis(motion::durations().normal);
        match &self.way {
            Some(way) if way.start.elapsed() < whole => unsafe {
                gdi::InvalidateRect(self.wall_window, null(), 0);
                gdi::UpdateWindow(self.wall_window);
            },
            _ => self.finish_way(),
        }
    }

    fn finish_way(&mut self) {
        unsafe { ui::KillTimer(self.hwnd, FLY) };
        if let Some(way) = self.way.take() {
            self.arrive(way.opening);
        }
    }

    fn arrive(&mut self, opening: bool) {
        if opening {
            self.layout();
            let play = self.buttons[1].1;
            win32::focus(play);
        } else {
            let key = self.page.take().map(|page| page.key);
            self.layout();
            let at = key.and_then(|key| self.place_of(&key));
            self.current = at.map(Spot::Cover).or(self.current).or(self.wall.first());
            self.announce();
            win32::focus(self.wall_window);
        }
        unsafe { gdi::UpdateWindow(self.hwnd) };
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = vec![Row::Quiet, Row::Cover];
        if let Some((page, game)) = self.open_game() {
            if page.exe.is_some() || page.looking {
                rows.insert(0, Row::Fast);
            }
            if !game.folder.is_empty() {
                rows.push(Row::Place);
            }
        }
        rows
    }

    /// Every button of the page that shows, and where it is in the window.
    fn page_places(&self, width: i32) -> Vec<(HWND, i32, RECT)> {
        let Some((page, _)) = self.open_game() else {
            return Vec::new();
        };
        let (left, room) = self.page_words(width);
        let mut places = vec![(
            BACK,
            rect(self.px(20), self.px(14), self.px(118), self.px(40)),
        )];
        let mut x = left;
        for (id, wide) in [(PLAY, 124), (FAVOURITE, 124), (HIDE, 164)] {
            let area = rect(x, self.px(TOP + 104), self.px(wide), self.px(44));
            places.push((id, area));
            x = area.right + self.px(10);
        }
        let own_cover = self.saved.about(&page.key).cover.is_some();
        for (index, row) in (0..).zip(self.rows()) {
            let top = self.px(TOP + ROWS + index * ROW);
            let whole = rect(
                left + self.px(ROW_GAP),
                top + self.px(ROW_GAP),
                room - 2 * self.px(ROW_GAP),
                self.px(ROW - 2 * ROW_GAP),
            );
            let small = |from: i32, width: i32| {
                let left = left + room - self.px(from);
                rect(left, top + self.px(14), self.px(width), self.px(36))
            };
            match row {
                Row::Fast => places.push((FAST, whole)),
                Row::Quiet => places.push((QUIET, whole)),
                Row::Cover => {
                    places.push((PICK, small(108, 92)));
                    if own_cover {
                        places.push((UNPICK, small(208, 92)));
                    }
                }
                Row::Place => places.push((PLACE, small(136, 120))),
            }
        }
        let hwnd = |id: i32| self.buttons.iter().find(|(other, _)| *other == id);
        let find = |(id, area)| hwnd(id).map(|(_, hwnd)| (*hwnd, id, area));
        places.into_iter().filter_map(find).collect()
    }

    fn words_on(&self, id: i32) -> String {
        let Some((page, game)) = self.open_game() else {
            return String::new();
        };
        let about = self.saved.about(&page.key);
        match id {
            BACK => "All games",
            PLAY => "Play",
            FAVOURITE => "Favourite",
            HIDE if game.source == Source::Own => "Take off the wall",
            HIDE if about.hidden => "Show on the wall",
            HIDE => "Hide from the wall",
            FAST => "Fast graphics card",
            QUIET => "Quiet while playing",
            PICK => "Choose",
            UNPICK => "Put back",
            _ => "Open folder",
        }
        .into()
    }

    /// Puts the page's buttons in their places, with words for a screen reader.
    fn show_page(&mut self) {
        let on_page = self.page.is_some() && !self.on_wall();
        let flying = self.way.is_some();
        let places = if on_page {
            self.page_places(self.client().right)
        } else {
            Vec::new()
        };
        for (id, hwnd) in &self.buttons {
            let place = places.iter().find(|(_, other, _)| other == id);
            match place {
                Some((_, _, area)) if !flying || *id == BACK => put(*hwnd, *area, true),
                _ => unsafe {
                    ui::ShowWindow(*hwnd, ui::SW_HIDE);
                },
            }
        }
        let Some((page, _)) = self.open_game() else {
            return;
        };
        let about = self.saved.about(&page.key);
        for (id, hwnd) in &self.buttons {
            let state = match *id {
                FAVOURITE => about.favourite,
                FAST => page.fast,
                QUIET => !about.loud,
                _ => false,
            };
            let words = match *id {
                FAVOURITE | FAST | QUIET => {
                    format!(
                        "{}, {}",
                        self.words_on(*id),
                        if state { "on" } else { "off" }
                    )
                }
                PICK => "Choose a cover picture".into(),
                UNPICK => "Put the old cover back".into(),
                id => self.words_on(id),
            };
            if win32::window_text(*hwnd) != words {
                win32::set_text(*hwnd, &words);
            }
        }
        if on_page && !flying {
            // A button that had the keyboard may be gone.
            unsafe {
                let focus = input::GetFocus();
                if focus != self.hwnd && !focus.is_null() && ui::IsWindowVisible(focus) == 0 {
                    win32::focus(self.buttons[1].1);
                }
            }
            win32::invalidate_tree(self.hwnd);
        }
    }

    fn page_error(&mut self, error: String) {
        if let Some(page) = &mut self.page {
            page.error = Some(error);
        }
        self.show_page();
    }

    fn command(&mut self, id: i32) {
        self.finish_way();
        if id >= FILTER {
            if let Some((filter, _)) = self.filters.get((id - FILTER) as usize) {
                self.filter = filter.clone();
                self.scroll = 0;
                self.refresh_list(None);
            }
            return;
        }
        if id == ADD {
            return self.add_game();
        }
        let Some((page, game)) = self.open_game() else {
            return;
        };
        let (key, game) = (page.key.clone(), game.clone());
        match id {
            BACK => self.close(),
            PLAY => self.play(&key),
            FAVOURITE => self.change(|about| about.favourite = !about.favourite),
            HIDE if game.source == Source::Own => {
                self.saved.own.retain(|own| own_key(&own.exe) != key);
                self.saved.games.remove(&key);
                self.save();
                self.close();
                self.finish_way();
                self.collect();
            }
            HIDE => self.change(|about| about.hidden = !about.hidden),
            QUIET => self.change(|about| about.loud = !about.loud),
            FAST => {
                if let Some(exe) = page.exe.clone() {
                    let fast = !page.fast;
                    match system::set_fast_card(&exe, fast) {
                        Ok(()) => self.program(Program(key, Some(exe))),
                        Err(error) => {
                            self.page_error(format!("Windows did not change it: {error}"));
                        }
                    }
                }
            }
            PICK => {
                let kinds = [("Pictures", "*.jpg;*.jpeg;*.png;*.bmp")];
                match ask_open(self.hwnd, "Choose a cover", &kinds) {
                    Ok(Some(file)) => {
                        self.forget_pictures(&key);
                        let file = file.to_string_lossy().into_owned();
                        self.change(|about| about.cover = Some(file));
                    }
                    Ok(None) => {}
                    Err(error) => self.page_error(error.into()),
                }
            }
            UNPICK => {
                self.forget_pictures(&key);
                self.change(|about| about.cover = None);
            }
            PLACE => {
                let folder = Path::new(&game.folder);
                let opened = if folder.is_dir() {
                    let explorer = std::process::Command::new("explorer.exe")
                        .arg(folder)
                        .spawn();
                    explorer.map(drop).map_err(|error| error.to_string())
                } else {
                    Err("it is not there any more".into())
                };
                if let Err(error) = opened {
                    self.page_error(format!("The folder did not open: {error}"));
                }
            }
            _ => {}
        }
    }

    fn add_game(&mut self) {
        let file = match ask_open(self.hwnd, "Add a game", &[("Programs", "*.exe")]) {
            Ok(Some(file)) => file,
            Ok(None) => return,
            Err(error) => return win32::show_error(self.hwnd, error),
        };
        let exe = file.to_string_lossy().into_owned();
        let key = own_key(&exe);
        if !self.saved.own.iter().any(|own| own_key(&own.exe) == key) {
            let name = library::name_of(&exe);
            self.saved.own.push(Own { name, exe });
            self.collect();
            self.save();
        }
        self.open(&key);
    }

    /// Enter, wherever the keyboard is.
    fn enter(&mut self) {
        let focus = unsafe { input::GetFocus() };
        if focus == self.search {
            let first = self.hero.map_or(Spot::Cover(0), |_| Spot::HeroSettings);
            self.activate(first);
        } else if focus == self.wall_window {
            self.finish_way();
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
        } else if !self.query.is_empty() {
            win32::set_text(self.search, "");
        }
    }

    fn typed(&mut self) {
        let query = win32::window_text(self.search).trim().to_owned();
        if query != self.query {
            self.query = query;
            self.scroll = 0;
            self.refresh_list(None);
        }
    }

    fn draw(&self, hdc: gdi::HDC) {
        let client = self.client();
        if let Some(mut paint) = Canvas::new(client.right, client.bottom, self.theme, self.dpi) {
            if self.page.is_some() && self.way.is_none() {
                self.draw_page(&mut paint, self.px(TOP), true);
            } else {
                paint.fill(paint.all, self.theme.background);
            }
            paint.present(hdc, 0, 0);
        }
    }

    fn draw_wall_window(&self, hdc: gdi::HDC) {
        let area = client_of(self.wall_window);
        let paint = match &self.way {
            Some(way) => {
                let whole = motion::durations().normal.max(1) as f64;
                let part = way.start.elapsed().as_secs_f64() * 1000.0 / whole;
                let part = motion::ease_standard(part);
                self.draw_flight(&way.ends, if way.opening { part } else { 1.0 - part })
            }
            None => self.draw_wall(area, None),
        };
        if let Some(paint) = paint {
            paint.present(hdc, 0, 0);
        }
    }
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

/// Hands something from a thread to the window.
fn post<T>(window: isize, message: u32, what: T) -> bool {
    let what = Box::into_raw(Box::new(what));
    unsafe {
        let sent = ui::PostMessageW(window as HWND, message, 0, what as isize) != 0;
        if !sent {
            // The window is gone.
            drop(Box::from_raw(what));
        }
        sent
    }
}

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
            let font = state.fonts.get(Font::Body);
            paint.text("Find a game", area, font, theme.text_muted, LEFT);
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
        WM_PICTURE => {
            state.picture(*Box::from_raw(lparam as *mut Made));
            0
        }
        WM_FOUND => {
            state.found = *Box::from_raw(lparam as *mut Vec<Game>);
            state.scanning = false;
            state.scanned = Some(Instant::now());
            let before = state.saved.quiet.clone();
            state.finish_way();
            state.collect();
            state.saved.set_quiet(&state.games);
            if state.saved.quiet != before {
                state.save();
            }
            0
        }
        WM_PROGRAM => {
            state.program(*Box::from_raw(lparam as *mut Program));
            0
        }
        ui::WM_TIMER => {
            match wparam {
                FLY => state.fly_on(),
                STARTED => {
                    ui::KillTimer(hwnd, STARTED);
                    win32::invalidate_tree(hwnd);
                }
                _ => {}
            }
            0
        }
        ui::WM_SIZE => {
            if wparam as u32 != ui::SIZE_MINIMIZED {
                state.finish_way();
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
                // A game may be new, or was just played.
                state.look_for_games();
            }
            0
        }
        ui::WM_SETFOCUS => {
            let last = state.focus;
            let there = !last.is_null() && ui::IsWindowVisible(last) != 0;
            win32::focus(if there {
                last
            } else if state.page.is_some() {
                state.buttons[1].1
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
        ui::WM_APPCOMMAND if (lparam >> 16) & 0xFFF == 1 && state.page.is_some() => {
            state.close();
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
        state.wall.at(x.into(), i32::from(y) + state.scroll)
    };
    let flying = state.way.is_some();
    match message {
        ui::WM_MOUSEMOVE if !flying => {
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
        ui::WM_LBUTTONDOWN if !flying => {
            state.pressed = spot();
            win32::focus(hwnd);
            0
        }
        ui::WM_LBUTTONUP if !flying => {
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
        ui::WM_KEYDOWN if !flying && state.key(wparam as u16) => 0,
        ui::WM_CHAR => {
            // Typing looks for a game right away.
            let letter = char::from_u32(wparam as u32);
            if !flying && letter.is_some_and(char::is_alphanumeric) {
                win32::focus(state.search);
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
            state.draw_wall_window(hdc);
            gdi::EndPaint(hwnd, &paint);
            0
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
