#![allow(unsafe_code)]

use crate::view::{self, Sky};
use chrono_tz::Tz;
use daily_core::app::{Command, Daily, Response};
use daily_core::clock::{next_alarm_occurrence, AlarmRepeat, ClockNow, TimerStatus};
use daily_core::runtime::{system_app, SystemBackend};
use daily_core::time::{system_now, system_zone};
use daily_core::world_clock::WorldClocks;
use design_tokens::ui::win32::canvas::{self, button_face, Canvas, Look, CENTER, LEFT};
use design_tokens::ui::win32::smooth::mix;
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::{Metrics, UiTheme};
use design_tokens::{Rgb, TokenSet};
use std::collections::BTreeSet;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::Shell as shell;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const TABS: [&str; 4] = ["Timer", "Stopwatch", "Alarms", "World"];
/// Minutes, and the pastel each stone has.
const PRESETS: [(u32, &str); 6] = [
    (1, "butter"),
    (5, "peach"),
    (10, "sakura"),
    (15, "lilac"),
    (25, "sky"),
    (45, "mint"),
];
/// Running timers shown side by side; the rest wait their turn.
const PILLS: usize = 4;

const IDC_TAB: i32 = 100;
const IDC_PRESET: i32 = 110;
const IDC_PILL: i32 = 120;
const IDC_LESS: i32 = 130;
const IDC_MORE: i32 = 131;
const IDC_MAIN: i32 = 132;
const IDC_SECOND: i32 = 133;
const IDC_DAY: i32 = 140;
const IDC_LIST: i32 = 150;
const IDC_TIME: i32 = 151;
const IDC_NAME: i32 = 152;
const IDC_ADD_ALARM: i32 = 153;
const IDC_CITY: i32 = 154;
const IDC_ADD_CITY: i32 = 155;
const TICK: usize = 1;
const GWLP_USERDATA: i32 = -21;
const EDGE: i32 = 16;

struct Fonts {
    huge: gdi::HFONT,
    large: gdi::HFONT,
    time: gdi::HFONT,
    strong: gdi::HFONT,
    body: gdi::HFONT,
    small: gdi::HFONT,
}

impl Fonts {
    fn new(dpi: u32) -> Self {
        let metrics = Metrics::standard();
        Self {
            huge: win32::create_font(dpi, 60, true),
            large: win32::create_font(dpi, 44, true),
            time: win32::create_font(dpi, 30, true),
            strong: win32::create_font(dpi, 16, true),
            body: win32::create_font(dpi, metrics.font_body, false),
            small: win32::create_font(dpi, metrics.font_small, false),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        let all = [
            self.huge,
            self.large,
            self.time,
            self.strong,
            self.body,
            self.small,
        ];
        for font in all {
            unsafe {
                gdi::DeleteObject(font);
            }
        }
    }
}

/// One line of the list on the alarm and world pages.
struct Row {
    time: String,
    title: String,
    detail: String,
    sky: Option<[Sky; 24]>,
    /// What takes it away; the clock for here has nothing.
    remove: Option<Command>,
}

struct State {
    app: Option<Daily<SystemBackend>>,
    zone: Tz,
    tab: usize,
    /// Minutes on the dial before a timer starts.
    minutes: u32,
    /// The timer on the dial, or `None` while setting one.
    timer: Option<u64>,
    dragging: bool,
    days: [bool; 7],
    rows: Vec<Row>,
    notice: String,
    failed: bool,
    last_second: u64,
    dpi: u32,
    fonts: Fonts,
    brushes: Brushes,
    tabs: [HWND; 4],
    presets: [HWND; 6],
    pills: [HWND; PILLS],
    less: HWND,
    more: HWND,
    main: HWND,
    second: HWND,
    list: HWND,
    time: HWND,
    name: HWND,
    day_buttons: [HWND; 7],
    add_alarm: HWND,
    city: HWND,
    add_city: HWND,
}

fn palette(name: &str) -> Rgb {
    TokenSet::embedded()
        .palette_color(name)
        .unwrap_or(UiTheme::dark().accent)
}

impl State {
    fn create(hwnd: HWND) -> Option<Box<Self>> {
        let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
        let (app, notice) = match system_app() {
            Ok(app) => (Some(app), String::new()),
            Err(error) => (None, format!("Clock could not start its alarms. {error}")),
        };
        let button = |id: i32, text: &str| {
            let button = win32::button(hwnd, id, text, 0, 0, 1, 1);
            canvas::watch_mouse(button);
            button
        };
        let edit = |id, text| win32::edit(hwnd, id, text, 0, 0, 1, 1, false, false);
        let list = win32::control(
            hwnd,
            IDC_LIST,
            "ListBox",
            "",
            ui::WS_CHILD
                | ui::WS_TABSTOP
                | ui::WS_VSCROLL
                | (ui::LBS_OWNERDRAWFIXED
                    | ui::LBS_HASSTRINGS
                    | ui::LBS_NOTIFY
                    | ui::LBS_NOINTEGRALHEIGHT) as u32,
            0,
            0,
            1,
            1,
        );
        let failed = app.is_none();
        let state = Box::new(Self {
            app,
            zone: system_zone().unwrap_or(Tz::UTC),
            tab: 0,
            minutes: 25,
            timer: None,
            dragging: false,
            days: [false; 7],
            rows: Vec::new(),
            notice,
            failed,
            last_second: 0,
            dpi,
            fonts: Fonts::new(dpi),
            brushes: Brushes::new(),
            tabs: std::array::from_fn(|i| button(IDC_TAB + i as i32, TABS[i])),
            pills: std::array::from_fn(|i| button(IDC_PILL + i as i32, "")),
            less: button(IDC_LESS, "One minute less"),
            more: button(IDC_MORE, "One minute more"),
            presets: std::array::from_fn(|i| {
                button(IDC_PRESET + i as i32, &format!("{} minutes", PRESETS[i].0))
            }),
            main: button(IDC_MAIN, "Start"),
            second: button(IDC_SECOND, "Cancel"),
            list,
            time: edit(IDC_TIME, "07:30"),
            name: edit(IDC_NAME, "Wake up"),
            day_buttons: std::array::from_fn(|i| button(IDC_DAY + i as i32, view::DAYS[i])),
            add_alarm: button(IDC_ADD_ALARM, "Add"),
            city: edit(IDC_CITY, ""),
            add_city: button(IDC_ADD_CITY, "Add"),
        });
        if state.children().any(|child| child.is_null()) {
            return None;
        }
        unsafe {
            shell::SetWindowSubclass(state.list, Some(list_proc), 0, 0);
        }
        for field in [state.time, state.name, state.city] {
            win32::field_on_card(field);
        }
        state.set_fonts();
        Some(state)
    }

    fn children(&self) -> impl Iterator<Item = HWND> + '_ {
        let single = [
            self.less,
            self.more,
            self.main,
            self.second,
            self.list,
            self.time,
            self.name,
            self.add_alarm,
            self.city,
            self.add_city,
        ];
        self.tabs
            .iter()
            .chain(&self.pills)
            .chain(&self.presets)
            .chain(&self.day_buttons)
            .copied()
            .chain(single)
    }

    fn set_fonts(&self) {
        for child in self.children() {
            win32::set_font(child, self.fonts.body);
        }
        win32::set_font(self.time, self.fonts.time);
    }

    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    fn execute(&mut self, command: Command, now: ClockNow) -> Result<Response, String> {
        match self.app.as_mut() {
            Some(app) => crate::execute(app, command, now),
            None => Err("Clock could not start its alarms, so nothing was saved.".into()),
        }
    }

    /// Runs a command and shows only what went wrong: the page shows the rest.
    fn act(&mut self, hwnd: HWND, command: Command) -> bool {
        let result = self.execute(command, system_now());
        self.failed = result.is_err();
        self.notice = result.err().unwrap_or_default();
        self.show(hwnd);
        !self.failed
    }

    fn fail(&mut self, hwnd: HWND, notice: &str) {
        self.failed = true;
        self.notice = notice.into();
        redraw(hwnd);
    }

    /// Rings what is due.
    fn tick(&mut self, hwnd: HWND) {
        let now = system_now();
        let second = now.unix_ms / 1000;
        if second != self.last_second {
            let new_minute = second / 60 != self.last_second / 60;
            self.last_second = second;
            match self.app.as_mut().map(|app| app.tick_clock(now)) {
                Some(Ok(lines)) if !lines.is_empty() => {
                    self.failed = false;
                    let nice = |line: &String| match line.split_once(" finished: ") {
                        Some((_, label)) => format!("{label} is done."),
                        None => line.clone(),
                    };
                    self.notice = lines.iter().map(nice).collect::<Vec<_>>().join(" ");
                    self.show(hwnd);
                }
                Some(Err(error)) => self.fail(hwnd, &error.to_string()),
                _ => {}
            }
            if new_minute && self.tab >= 2 {
                self.fill_rows();
            }
            if self.tab == 0 {
                self.name_pills();
                redraw(hwnd);
            }
        }
        if self.tab == 1 && self.watch_runs() {
            let dial = self.dial(hwnd);
            unsafe {
                gdi::InvalidateRect(hwnd, &dial, 0);
            }
        }
    }

    fn watch_runs(&self) -> bool {
        self.app
            .as_ref()
            .is_some_and(|app| app.clock().stopwatch().running())
    }

    /// The timers still going, newest last.
    fn live_timers(&self) -> Vec<(u64, String, u64)> {
        let now = system_now().unix_ms;
        let Some(app) = self.app.as_ref() else {
            return Vec::new();
        };
        app.clock()
            .timers()
            .iter()
            .filter(|timer| timer.status != TimerStatus::Completed)
            .map(|timer| {
                let left = timer.remaining(now).div_ceil(1000);
                (timer.id, timer.label.clone(), left)
            })
            .collect()
    }

    fn name_pills(&self) {
        let timers = self.live_timers();
        for (index, pill) in self.pills.iter().enumerate() {
            let text = match timers.get(index) {
                Some((_, _, left)) => view::short_time(*left),
                None => "New timer".into(),
            };
            if win32::window_text(*pill) != text {
                win32::set_text(*pill, &text);
                redraw(*pill);
            }
        }
    }

    /// Shows the open page's controls, with the right words, in their places.
    fn show(&mut self, hwnd: HWND) {
        let timers = self.live_timers();
        if !timers.iter().any(|(id, ..)| Some(*id) == self.timer) {
            self.timer = None;
        }
        let setting = self.timer.is_none();
        let paused = self.timer_status() == Some(TimerStatus::Paused);
        let elapsed = self.app.as_ref().map_or(0, |app| {
            app.clock().stopwatch().elapsed(system_now().unix_ms)
        });
        let (main, second) = match self.tab {
            0 if setting => ("Start", None),
            0 => (if paused { "Resume" } else { "Pause" }, Some("Cancel")),
            _ if self.watch_runs() => ("Pause", Some("Reset")),
            _ if elapsed > 0 => ("Resume", Some("Reset")),
            _ => ("Start", None),
        };
        win32::set_text(self.main, main);
        win32::set_text(self.second, second.unwrap_or(""));
        self.name_pills();
        self.fill_rows();
        let show = |child: HWND, visible: bool| unsafe {
            // A hidden button must not keep the keyboard.
            if !visible && input::GetFocus() == child {
                win32::focus(self.tabs[self.tab]);
            }
            ui::ShowWindow(child, if visible { ui::SW_SHOWNA } else { ui::SW_HIDE });
        };
        let (timer, dial) = (self.tab == 0, self.tab < 2);
        // One more than the timers: the last pill sets a new one.
        let pills = if timer && !timers.is_empty() {
            timers.len() + 1
        } else {
            0
        };
        for (index, pill) in self.pills.iter().enumerate() {
            show(*pill, index < pills);
        }
        for preset in self.presets.iter().chain([&self.less, &self.more]) {
            show(*preset, timer && setting);
        }
        show(self.main, dial);
        show(self.second, dial && second.is_some());
        show(self.list, !dial && !self.rows.is_empty());
        for child in self
            .day_buttons
            .iter()
            .chain([&self.time, &self.name, &self.add_alarm])
        {
            show(*child, self.tab == 2);
        }
        for child in [self.city, self.add_city] {
            show(child, self.tab == 3);
        }
        self.arrange(hwnd);
        unsafe {
            let pace = match self.tab {
                1 if self.watch_runs() => 33,
                0 if !timers.is_empty() => 200,
                _ => 1000,
            };
            ui::SetTimer(hwnd, TICK, pace, None);
        }
        win32::invalidate_tree(hwnd);
    }

    fn timer_status(&self) -> Option<TimerStatus> {
        let timers = self.app.as_ref()?.clock().timers();
        let timer = timers.iter().find(|timer| Some(timer.id) == self.timer)?;
        Some(timer.status)
    }

    /// The column the page is set in: the window's middle.
    fn column(&self, hwnd: HWND) -> RECT {
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(hwnd, &mut client);
        }
        let width = (client.right - 2 * self.px(EDGE)).min(self.px(560));
        let left = (client.right - width) / 2;
        RECT {
            left,
            top: self.px(EDGE),
            right: left + width,
            bottom: client.bottom - self.px(EDGE),
        }
    }

    fn dial(&self, hwnd: HWND) -> RECT {
        let column = self.column(hwnd);
        // Room for the tabs and pills above, the stones and button below.
        let (above, below) = (self.px(100), self.px(176));
        let room = column.bottom - column.top - above - below;
        let size = room
            .clamp(self.px(240), self.px(420))
            .min(column.right - column.left);
        let left = (column.left + column.right - size) / 2;
        let top = column.top + above + ((room - size) / 2).max(0);
        RECT {
            left,
            top,
            right: left + size,
            bottom: top + size,
        }
    }

    /// The card a new alarm is made in.
    fn form(&self, hwnd: HWND) -> RECT {
        let column = self.column(hwnd);
        let bottom = column.bottom - self.px(28);
        RECT {
            top: bottom - self.px(if self.tab == 2 { 164 } else { 64 }),
            bottom,
            ..column
        }
    }

    fn arrange(&self, hwnd: HWND) {
        let column = self.column(hwnd);
        let px = |value| self.px(value);
        let place = |child: HWND, left: i32, top: i32, width: i32, height: i32| unsafe {
            ui::MoveWindow(child, left, top, width, height, 1);
        };
        // Evenly spaced from `left`, or centred when it is `None`.
        let row = |children: &[HWND], left: Option<i32>, top, width: i32, height, gap: i32| {
            let whole = (width + gap) * children.len() as i32 - gap;
            let left = left.unwrap_or((column.left + column.right - whole) / 2);
            for (index, child) in children.iter().enumerate() {
                place(
                    *child,
                    left + index as i32 * (width + gap),
                    top,
                    width,
                    height,
                );
            }
        };
        let tab_row = self.tab_row(hwnd);
        let width = (tab_row.right - tab_row.left) / 4;
        row(
            &self.tabs,
            None,
            tab_row.top,
            width,
            tab_row.bottom - tab_row.top,
            0,
        );
        if self.tab < 2 {
            let dial = self.dial(hwnd);
            let pills = (self.live_timers().len() + 1).min(PILLS);
            let top = column.top + px(54);
            row(&self.pills[..pills], None, top, px(92), px(32), px(8));
            let middle = (dial.left + dial.right) / 2;
            let half = (dial.top + dial.bottom) / 2 + px(44);
            place(self.less, middle - px(44), half, px(36), px(36));
            place(self.more, middle + px(8), half, px(36), px(36));
            row(
                &self.presets,
                None,
                dial.bottom + px(24),
                px(52),
                px(52),
                px(12),
            );
            let top = dial.bottom
                + px(if self.tab == 0 && self.timer.is_none() {
                    100
                } else {
                    40
                });
            let both = [self.main, self.second];
            let shown = if win32::window_text(self.second).is_empty() {
                &both[..1]
            } else {
                &both[..]
            };
            row(shown, None, top, px(148), px(48), px(12));
            return;
        }
        let form = self.form(hwnd);
        let top = column.top + px(52);
        let width = column.right - column.left;
        place(self.list, column.left, top, width, form.top - px(16) - top);
        let (left, right) = (form.left + px(16), form.right - px(16));
        if self.tab == 2 {
            let top = form.top + px(16);
            place(self.time, left, top, px(116), px(52));
            let name = left + px(128);
            place(self.name, name, top, right - name, px(52));
            let top = top + px(64);
            row(&self.day_buttons, Some(left), top, px(36), px(36), px(6));
            place(self.add_alarm, right - px(84), top, px(84), px(36));
        } else {
            let top = form.top + px(12);
            let city = left + px(44);
            place(self.city, city, top, right - city - px(108), px(40));
            place(self.add_city, right - px(96), top, px(96), px(40));
        }
    }

    /// The row of tabs.
    fn tab_row(&self, hwnd: HWND) -> RECT {
        let column = self.column(hwnd);
        RECT {
            bottom: column.top + self.px(36),
            ..column
        }
    }

    fn fill_rows(&mut self) {
        let now = system_now();
        let here = view::at(now.unix_ms, self.zone);
        self.rows = match (self.tab, self.app.as_ref()) {
            (2, Some(app)) => {
                let mut alarms: Vec<_> = app
                    .clock()
                    .alarms()
                    .iter()
                    .filter(|alarm| !alarm.fired || alarm.repeat.is_some())
                    .collect();
                alarms.sort_by_key(|alarm| alarm.at_unix_ms);
                alarms
                    .into_iter()
                    .map(|alarm| {
                        let rings = view::at(alarm.at_unix_ms, self.zone);
                        Row {
                            time: rings.format("%H:%M").to_string(),
                            title: alarm.label.clone(),
                            detail: view::alarm_days(alarm.repeat.as_ref(), here, rings),
                            sky: None,
                            remove: Some(Command::AlarmCancel(alarm.id)),
                        }
                    })
                    .collect()
            }
            (3, _) => {
                let path = daily_core::app::Config::for_user().world_clocks_path();
                let clocks = WorldClocks::load(&path);
                if let Err(error) = &clocks {
                    self.failed = true;
                    self.notice = error.to_string();
                }
                let place = |zone: Tz, title: String, detail: String, remove| Row {
                    time: view::at(now.unix_ms, zone).format("%H:%M").to_string(),
                    title,
                    detail,
                    sky: Some(view::sky(now.unix_ms, zone)),
                    remove,
                };
                let home = here.format("Here, %A %-d %B").to_string();
                let mut rows = vec![place(self.zone, view::city(self.zone), home, None)];
                for zone in clocks.unwrap_or_default().zones() {
                    let detail = view::beside(here, view::at(now.unix_ms, zone));
                    let remove = Command::WorldRemove(zone.name().into());
                    rows.push(place(zone, view::city(zone), detail, Some(remove)));
                }
                rows
            }
            _ => Vec::new(),
        };
        unsafe {
            let ask = |what, wparam, lparam| ui::SendMessageW(self.list, what, wparam, lparam);
            let (chosen, top) = (ask(ui::LB_GETCURSEL, 0, 0), ask(ui::LB_GETTOPINDEX, 0, 0));
            ask(ui::WM_SETREDRAW, 0, 0);
            ask(ui::LB_RESETCONTENT, 0, 0);
            let height = self.px(if self.tab == 3 { 104 } else { 72 });
            ask(ui::LB_SETITEMHEIGHT, 0, height as isize);
            for row in &self.rows {
                // What a screen reader says.
                let text = win32::wide(&format!("{}, {}, {}", row.title, row.time, row.detail));
                ask(ui::LB_ADDSTRING, 0, text.as_ptr() as isize);
            }
            ask(ui::LB_SETCURSEL, chosen as usize, 0);
            ask(ui::LB_SETTOPINDEX, top.max(0) as usize, 0);
            ask(ui::WM_SETREDRAW, 1, 0);
            gdi::InvalidateRect(self.list, null(), 0);
        }
    }

    fn remove_row(&mut self, hwnd: HWND, index: usize) {
        if let Some(command) = self.rows.get(index).and_then(|row| row.remove.clone()) {
            self.act(hwnd, command);
        }
    }

    fn main_button(&mut self, hwnd: HWND) {
        let command = match (self.tab, self.timer, self.timer_status()) {
            (1, ..) if self.watch_runs() => Command::StopwatchPause,
            (1, ..) => Command::StopwatchStart,
            (_, Some(id), Some(TimerStatus::Paused)) => Command::TimerResume(id),
            (_, Some(id), _) => Command::TimerPause(id),
            (_, None, _) => {
                let command = Command::TimerStart {
                    label: format!("{} minute timer", self.minutes),
                    duration_ms: u64::from(self.minutes) * 60_000,
                };
                if self.act(hwnd, command) {
                    self.timer = self.live_timers().last().map(|(id, ..)| *id);
                    self.show(hwnd);
                }
                return;
            }
        };
        self.act(hwnd, command);
    }

    fn add_alarm(&mut self, hwnd: HWND) {
        let Some(minute_of_day) = view::minute_of_day(&win32::window_text(self.time)) else {
            win32::focus(self.time);
            self.fail(hwnd, "Write the time like 07:30.");
            return;
        };
        let name = win32::window_text(self.name).trim().to_owned();
        let label = if name.is_empty() {
            "Alarm".into()
        } else {
            name
        };
        let chosen: BTreeSet<u8> = (0..7).filter(|day| self.days[usize::from(*day)]).collect();
        let once = chosen.is_empty();
        let repeat = AlarmRepeat {
            weekdays: if once { (0..7).collect() } else { chosen },
            timezone: self.zone.name().into(),
            minute_of_day,
        };
        let command = if once {
            match next_alarm_occurrence(&repeat, system_now().unix_ms) {
                Ok(at) => Command::AlarmAdd {
                    label,
                    when: format!("@{at}"),
                },
                Err(error) => return self.fail(hwnd, &error.to_string()),
            }
        } else {
            Command::AlarmRepeat { label, repeat }
        };
        if self.act(hwnd, command) {
            self.days = [false; 7];
            self.show(hwnd);
        }
    }

    fn add_city(&mut self, hwnd: HWND) {
        let text = win32::window_text(self.city);
        let Some(zone) = view::find_zone(&text) else {
            win32::focus(self.city);
            let notice = "No time zone found. Try a big city near it.";
            return self.fail(hwnd, notice);
        };
        if self.act(hwnd, Command::WorldAdd(zone.name().into())) {
            win32::set_text(self.city, "");
        }
    }

    fn command(&mut self, hwnd: HWND, id: i32, code: u32) {
        if code == ui::EN_CHANGE && id == IDC_TIME {
            // The line under the days says when it will ring.
            return redraw(hwnd);
        }
        let from = |first: i32, count: usize| {
            usize::try_from(id - first)
                .ok()
                .filter(|index| *index < count)
        };
        if code != ui::BN_CLICKED {
            return;
        }
        if id == ui::IDOK {
            // Enter in one of the boxes.
            let focus = unsafe { input::GetFocus() };
            if focus == self.time || focus == self.name {
                self.add_alarm(hwnd);
            } else if focus == self.city {
                self.add_city(hwnd);
            }
        } else if let Some(tab) = from(IDC_TAB, 4) {
            self.tab = tab;
            self.failed = false;
            self.notice.clear();
            self.show(hwnd);
        } else if let Some(index) = from(IDC_PRESET, PRESETS.len()) {
            self.set_minutes(hwnd, PRESETS[index].0);
        } else if let Some(index) = from(IDC_PILL, PILLS) {
            self.timer = self.live_timers().get(index).map(|(id, ..)| *id);
            self.show(hwnd);
        } else if let Some(day) = from(IDC_DAY, 7) {
            self.days[day] = !self.days[day];
            let state = if self.days[day] { ", chosen" } else { "" };
            win32::set_text(
                self.day_buttons[day],
                &format!("{}{state}", view::DAYS[day]),
            );
            redraw(self.day_buttons[day]);
            redraw(hwnd);
        } else {
            match id {
                IDC_LESS => self.set_minutes(hwnd, self.minutes - 1),
                IDC_MORE => self.set_minutes(hwnd, self.minutes + 1),
                IDC_MAIN => self.main_button(hwnd),
                IDC_SECOND if self.tab == 1 => {
                    self.act(hwnd, Command::StopwatchReset);
                }
                IDC_SECOND => {
                    if let Some(id) = self.timer {
                        self.act(hwnd, Command::TimerCancel(id));
                    }
                }
                IDC_ADD_ALARM => self.add_alarm(hwnd),
                IDC_ADD_CITY => self.add_city(hwnd),
                _ => {}
            }
        }
    }

    fn set_minutes(&mut self, hwnd: HWND, minutes: u32) {
        self.minutes = minutes.clamp(1, 60);
        self.notice.clear();
        redraw(hwnd);
        for preset in self.presets {
            redraw(preset);
        }
    }

    /// Turns the dial to the mouse. `false` when it is not on the ring.
    fn turn_dial(&mut self, hwnd: HWND, lparam: isize, start: bool) -> bool {
        if self.tab != 0 || self.timer.is_some() || !(start || self.dragging) {
            return false;
        }
        let dial = self.dial(hwnd);
        let at = |low: isize| f32::from((low & 0xffff) as i16);
        let x = at(lparam) - (dial.left + dial.right) as f32 / 2.0;
        let y = at(lparam >> 16) - (dial.top + dial.bottom) as f32 / 2.0;
        let radius = (dial.right - dial.left) as f32 / 2.0;
        if start && !(0.6..=1.1).contains(&(x.hypot(y) / radius)) {
            return false;
        }
        self.set_minutes(hwnd, view::dial_minute(x, y));
        true
    }

    fn paint(&self, hwnd: HWND, canvas: &mut Canvas) {
        let theme = canvas.theme;
        canvas.fill(canvas.all, theme.background);
        match self.tab {
            0 => self.paint_timer(hwnd, canvas),
            1 => self.paint_stopwatch(hwnd, canvas),
            _ => self.paint_lists(hwnd, canvas),
        }
        let column = self.column(hwnd);
        let notice = RECT {
            top: column.bottom - canvas.px(20),
            bottom: column.bottom + canvas.px(4),
            ..column
        };
        let color = if self.failed {
            theme.danger
        } else {
            theme.text
        };
        canvas.text(&self.notice, notice, self.fonts.body, color, CENTER);
    }

    /// Sixty marks round a circle, `lit` of them on, and a bead where the last
    /// one ends.
    fn paint_ring(&self, canvas: &mut Canvas, dial: RECT, lit: f32, color: Rgb) {
        let theme = canvas.theme;
        let middle = (
            (dial.left + dial.right) as f32 / 2.0,
            (dial.top + dial.bottom) as f32 / 2.0,
        );
        let outer = (dial.right - dial.left) as f32 / 2.0 - canvas.px(12) as f32;
        let thick = canvas.px(6) as f32;
        let point = |mark: f32, radius: f32| {
            let angle = mark / 60.0 * std::f32::consts::TAU;
            (
                middle.0 + radius * angle.sin(),
                middle.1 - radius * angle.cos(),
            )
        };
        for mark in 1..=60 {
            let long = if mark % 5 == 0 { 30 } else { 22 };
            let inner = outer - canvas.px(long) as f32;
            let on = (lit - mark as f32 + 1.0).clamp(0.0, 1.0);
            let color = mix(theme.border, color, on);
            let at = mark as f32;
            canvas.stroke(point(at, inner), point(at, outer), thick, color);
        }
        let bead = point(lit, outer + canvas.px(2) as f32);
        canvas.dot(bead, canvas.px(9) as f32, theme.background);
        canvas.dot(bead, canvas.px(6) as f32, palette("rose"));
    }

    /// The words in the middle of the dial. `raised` leaves room below.
    fn paint_middle(&self, canvas: &mut Canvas, dial: RECT, time: &str, below: &str, up: bool) {
        let theme = canvas.theme;
        let middle = (dial.top + dial.bottom) / 2
            - canvas.px(match below {
                "" => 0,
                _ if up => 22,
                _ => 10,
            });
        let font = if time.len() > 5 {
            self.fonts.large
        } else {
            self.fonts.huge
        };
        let place = RECT {
            top: middle - canvas.px(40),
            bottom: middle + canvas.px(36),
            ..dial
        };
        canvas.figures(time, place, font, theme.text);
        let under = RECT {
            top: place.bottom - canvas.px(4),
            bottom: place.bottom + canvas.px(20),
            ..dial
        };
        canvas.text(below, under, self.fonts.body, theme.text_muted, CENTER);
    }

    fn paint_timer(&self, hwnd: HWND, canvas: &mut Canvas) {
        let (dial, now) = (self.dial(hwnd), system_now().unix_ms);
        let accent = canvas.theme.accent;
        let timers = self
            .app
            .as_ref()
            .map_or(&[][..], |app| app.clock().timers());
        let Some(timer) = timers.iter().find(|timer| Some(timer.id) == self.timer) else {
            let ends = view::at(now + u64::from(self.minutes) * 60_000, self.zone);
            let below = format!("until {}", ends.format("%H:%M"));
            let time = view::short_time(u64::from(self.minutes) * 60);
            self.paint_ring(canvas, dial, self.minutes as f32, accent);
            return self.paint_middle(canvas, dial, &time, &below, true);
        };
        let left = timer.remaining(now);
        // Up to an hour the marks are minutes; a longer timer fills the ring.
        let whole = timer.duration_ms.max(3_600_000);
        let lit = left as f32 / whole as f32 * 60.0;
        let paused = timer.status == TimerStatus::Paused;
        let (below, color) = if paused {
            ("Paused".to_owned(), canvas.theme.text_muted)
        } else {
            let ends = view::at(now + left, self.zone);
            (format!("until {}", ends.format("%H:%M")), accent)
        };
        self.paint_ring(canvas, dial, lit, color);
        let time = view::short_time(left.div_ceil(1000));
        self.paint_middle(canvas, dial, &time, &below, false);
    }

    fn paint_stopwatch(&self, hwnd: HWND, canvas: &mut Canvas) {
        let dial = self.dial(hwnd);
        let elapsed = self.app.as_ref().map_or(0, |app| {
            app.clock().stopwatch().elapsed(system_now().unix_ms)
        });
        let lit = (elapsed % 60_000) as f32 / 1000.0;
        self.paint_ring(canvas, dial, lit, canvas.theme.accent);
        let time = view::short_time(elapsed / 1000);
        let time = format!("{time}.{}", elapsed / 100 % 10);
        self.paint_middle(canvas, dial, &time, "", false);
    }

    fn paint_lists(&self, hwnd: HWND, canvas: &mut Canvas) {
        let theme = canvas.theme;
        let form = self.form(hwnd);
        let (radius, line) = (canvas.px(Metrics::standard().radius_large), canvas.px(1));
        canvas.boxed(form, radius, line, theme.surface, theme.border);
        if self.rows.is_empty() {
            let area = RECT {
                top: self.tab_row(hwnd).bottom,
                bottom: form.top,
                ..form
            };
            let middle = (area.top + area.bottom) / 2;
            let title = RECT {
                top: middle - canvas.px(26),
                bottom: middle,
                ..area
            };
            let hint = RECT {
                top: middle,
                bottom: middle + canvas.px(24),
                ..area
            };
            let muted = theme.text_muted;
            canvas.text("No alarms", title, self.fonts.strong, theme.text, CENTER);
            canvas.text("Set one below.", hint, self.fonts.body, muted, CENTER);
        }
        if self.tab == 3 {
            let label = RECT {
                left: form.left + canvas.px(16),
                ..form
            };
            canvas.text("City", label, self.fonts.body, theme.text, LEFT);
        }
        if self.tab == 2 {
            let hint = RECT {
                left: form.left + canvas.px(16),
                top: form.bottom - canvas.px(40),
                right: form.right - canvas.px(16),
                bottom: form.bottom - canvas.px(12),
            };
            let words = self.when_it_rings();
            canvas.text(&words, hint, self.fonts.small, theme.text_muted, LEFT);
        }
    }

    fn when_it_rings(&self) -> String {
        let Some(minute_of_day) = view::minute_of_day(&win32::window_text(self.time)) else {
            return "Write the time like 07:30.".into();
        };
        let weekdays: BTreeSet<u8> = (0..7).filter(|day| self.days[usize::from(*day)]).collect();
        let once = weekdays.is_empty();
        let repeat = AlarmRepeat {
            weekdays: if once { (0..7).collect() } else { weekdays },
            timezone: self.zone.name().into(),
            minute_of_day,
        };
        let now = system_now().unix_ms;
        let Ok(at) = next_alarm_occurrence(&repeat, now) else {
            return String::new();
        };
        let (here, rings) = (view::at(now, self.zone), view::at(at, self.zone));
        if once {
            let day = view::alarm_days(None, here, rings).to_lowercase();
            format!("Rings once, {day}. Pick days to repeat it.")
        } else {
            let days = view::alarm_days(Some(&repeat), here, rings);
            format!("Repeats: {days}.")
        }
    }

    fn paint_row(&self, item: &controls::DRAWITEMSTRUCT) {
        let Some(row) = self.rows.get(item.itemID as usize) else {
            return;
        };
        let rect = item.rcItem;
        let theme = self.brushes.theme();
        let size = (rect.right - rect.left, rect.bottom - rect.top);
        let Some(mut canvas) = Canvas::new(size.0, size.1, theme, self.dpi) else {
            return;
        };
        let (px, fonts) = (|value| self.px(value), &self.fonts);
        canvas.fill(canvas.all, theme.background);
        let mut words = RECT {
            left: px(16),
            right: size.0 - px(16),
            ..canvas.all
        };
        let chosen = item.itemState & controls::ODS_SELECTED != 0
            && unsafe { input::GetFocus() } == self.list;
        if chosen {
            let mut face = canvas.all;
            face.bottom -= px(8);
            let (radius, ring) = (px(20), px(2));
            canvas.boxed(face, radius, ring, theme.background, theme.focus_ring);
        }
        words.bottom = px(64);
        if row.remove.is_some() {
            // A small cross at the right takes the row away.
            let (x, y) = ((size.0 - px(24)) as f32, px(32) as f32);
            let arm = px(4) as f32;
            for (from, to) in [((-arm, -arm), (arm, arm)), ((-arm, arm), (arm, -arm))] {
                let (from, to) = ((x + from.0, y + from.1), (x + to.0, y + to.1));
                canvas.stroke(from, to, px(3) as f32 / 2.0, theme.text_muted);
            }
        }
        words.right -= px(32);
        let time = RECT {
            left: words.right - px(100),
            ..words
        };
        canvas.figures(&row.time, time, fonts.time, theme.text);
        words.right = time.left - px(8);
        let half = RECT {
            top: px(10),
            bottom: px(34),
            ..words
        };
        canvas.text(&row.title, half, fonts.strong, theme.text, LEFT);
        let half = RECT {
            top: px(33),
            bottom: px(55),
            ..words
        };
        canvas.text(&row.detail, half, fonts.body, theme.text_muted, LEFT);
        if let Some(sky) = &row.sky {
            self.paint_sky(&mut canvas, sky);
        }
        canvas.present(item.hDC, rect.left, rect.top);
    }

    /// The day over there, an hour a block, with one line for now that runs
    /// through every place in the list.
    fn paint_sky(&self, canvas: &mut Canvas, sky: &[Sky; 24]) {
        let (theme, px) = (canvas.theme, |value| self.px(value));
        let plain = theme.name == "high-contrast";
        let (left, right) = (px(16), canvas.all.right - px(16));
        let (top, bottom) = (px(64), px(88));
        let edge = |index: usize| left + (right - left) * index as i32 / 24;
        for (index, hour) in sky.iter().enumerate() {
            let color = match hour {
                Sky::Day if plain => theme.text,
                _ if plain => theme.background,
                Sky::Night => mix(palette("ink"), palette("cobalt"), 0.35),
                Sky::Dawn => palette("sakura"),
                Sky::Day => palette("sky"),
                Sky::Dusk => palette("peach"),
            };
            let block = RECT {
                left: edge(index),
                top,
                right: edge(index + 1) - px(2),
                bottom,
            };
            if plain {
                canvas.boxed(block, px(4), px(1), color, theme.border);
            } else {
                canvas.round(block, px(4), color);
            }
        }
        let minutes = system_now().unix_ms / 60_000 % 60;
        let hour = view::HOURS_BEFORE as f32 + minutes as f32 / 60.0;
        let x = left as f32 + (right - left) as f32 * hour / 24.0;
        let (top, bottom) = ((top - px(4)) as f32, (bottom + px(4)) as f32);
        canvas.stroke((x, top), (x, bottom), px(7) as f32, theme.background);
        canvas.stroke((x, top), (x, bottom), px(3) as f32, palette("rose"));
    }

    fn paint_button(&self, item: &controls::DRAWITEMSTRUCT) {
        let theme = self.brushes.theme();
        let id = item.CtlID as i32;
        let index = |first: i32| (id - first) as usize;
        let mut text = win32::window_text(item.hwndItem);
        let mut font = self.fonts.body;
        let (mut look, mut radius, mut behind) = (Look::Soft, 12, theme.background);
        match id {
            IDC_TAB..IDC_PRESET => {
                let open = index(IDC_TAB) == self.tab;
                look = if open { Look::Primary } else { Look::Quiet };
                radius = 18;
            }
            IDC_PRESET..IDC_PILL => {
                let (minutes, color) = PRESETS[index(IDC_PRESET)];
                (look, radius, font) = (Look::Pastel(color), 26, self.fonts.strong);
                text = minutes.to_string();
            }
            IDC_PILL..IDC_LESS => {
                let timers = self.live_timers();
                let shown = timers.get(index(IDC_PILL)).map(|(id, ..)| *id);
                look = if shown == self.timer {
                    Look::Soft
                } else {
                    Look::Quiet
                };
                radius = 16;
            }
            IDC_LESS | IDC_MORE => {
                (look, radius, font) = (Look::Quiet, 18, self.fonts.time);
                text = if id == IDC_LESS { "\u{2212}" } else { "+" }.into();
            }
            IDC_MAIN => (look, radius, font) = (Look::Primary, 24, self.fonts.strong),
            IDC_SECOND => (radius, font) = (24, self.fonts.strong),
            IDC_DAY..IDC_LIST => {
                let on = self.days[index(IDC_DAY)];
                look = if on { Look::Primary } else { Look::Soft };
                (radius, behind) = (18, theme.surface);
                text.truncate(1);
            }
            _ => (look, behind) = (Look::Primary, theme.surface),
        }
        let face = button_face(item, look, radius, behind, theme, self.dpi);
        let Some((mut canvas, color)) = face else {
            return;
        };
        if id == IDC_LESS || id == IDC_MORE {
            // Drawn, not written: a font's own signs sit too low.
            let middle = canvas.all.right as f32 / 2.0;
            let (arm, thick) = (canvas.px(7) as f32, canvas.px(2) as f32);
            canvas.stroke((middle - arm, middle), (middle + arm, middle), thick, color);
            if id == IDC_MORE {
                canvas.stroke((middle, middle - arm), (middle, middle + arm), thick, color);
            }
        } else {
            canvas.text(&text, canvas.all, font, color, CENTER);
        }
        canvas.present(item.hDC, item.rcItem.left, item.rcItem.top);
    }

    fn refresh_theme(&mut self, hwnd: HWND) {
        self.brushes.refresh();
        let theme = self.brushes.theme();
        canvas::blend_title_bar(hwnd, &theme);
        let bars = if theme.name == "dark" {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        };
        let bars = win32::wide(bars);
        unsafe {
            controls::SetWindowTheme(self.list, bars.as_ptr(), null());
        }
        win32::invalidate_tree(hwnd);
    }
}

fn redraw(hwnd: HWND) {
    unsafe {
        gdi::InvalidateRect(hwnd, null(), 0);
    }
}

pub fn run() -> Result<(), String> {
    let class = AppClass::register("LyfeOS.Clock.Window", IconKind::Clock, Some(window_proc))?;
    let hwnd = class.create("Clock", 460, 720, null())?;
    if let Some(state) = unsafe { state_of(hwnd) } {
        state.refresh_theme(hwnd);
        // Open on a timer that is already going.
        state.timer = state.live_timers().last().map(|(id, ..)| *id);
        state.show(hwnd);
    }
    win32::message_loop()
}

unsafe fn state_of<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

/// The cross in a row, and the Delete key.
unsafe extern "system" fn list_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    let parent = ui::GetParent(hwnd);
    match message {
        ui::WM_KEYDOWN if wparam == usize::from(input::VK_DELETE) => {
            let chosen = ui::SendMessageW(hwnd, ui::LB_GETCURSEL, 0, 0);
            if let (Some(state), Ok(index)) = (state_of(parent), usize::try_from(chosen)) {
                state.remove_row(parent, index);
            }
            return 0;
        }
        ui::WM_LBUTTONUP => {
            let result = shell::DefSubclassProc(hwnd, message, wparam, lparam);
            let at = ui::SendMessageW(hwnd, ui::LB_ITEMFROMPOINT, 0, lparam);
            let mut client = RECT::default();
            ui::GetClientRect(hwnd, &mut client);
            let x = i32::from((lparam & 0xffff) as i16);
            if let Some(state) = state_of(parent) {
                // The high part says that the click was below the last row.
                if at >> 16 == 0 && x > client.right - state.px(48) {
                    state.remove_row(parent, at as usize);
                }
            }
            return result;
        }
        _ => {}
    }
    shell::DefSubclassProc(hwnd, message, wparam, lparam)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == ui::WM_NCCREATE {
        let Some(state) = State::create(hwnd) else {
            return 0;
        };
        ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        return 1;
    }
    let Some(state) = state_of(hwnd) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_SIZE => {
            state.arrange(hwnd);
            redraw(hwnd);
        }
        ui::WM_DPICHANGED => {
            state.dpi = (wparam & 0xffff) as u32;
            state.fonts = Fonts::new(state.dpi);
            state.set_fonts();
            let to = &*(lparam as *const RECT);
            let (width, height) = (to.right - to.left, to.bottom - to.top);
            let how = ui::SWP_NOZORDER | ui::SWP_NOACTIVATE;
            ui::SetWindowPos(hwnd, null_mut(), to.left, to.top, width, height, how);
            state.show(hwnd);
        }
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            info.ptMinTrackSize.x = state.px(440);
            info.ptMinTrackSize.y = state.px(640);
        }
        ui::WM_TIMER => state.tick(hwnd),
        ui::WM_COMMAND => {
            state.command(hwnd, (wparam & 0xffff) as i32, (wparam >> 16) as u32);
        }
        ui::WM_LBUTTONDOWN if state.turn_dial(hwnd, lparam, true) => {
            state.dragging = true;
            input::SetCapture(hwnd);
        }
        ui::WM_MOUSEMOVE if state.dragging => {
            state.turn_dial(hwnd, lparam, false);
        }
        ui::WM_LBUTTONUP if state.dragging => {
            input::ReleaseCapture();
        }
        ui::WM_CAPTURECHANGED => state.dragging = false,
        ui::WM_DRAWITEM => {
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            if item.CtlID as i32 == IDC_LIST {
                state.paint_row(item);
            } else {
                state.paint_button(item);
            }
            return 1;
        }
        ui::WM_PAINT => {
            let mut paint = std::mem::zeroed();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            let mut client = RECT::default();
            ui::GetClientRect(hwnd, &mut client);
            let theme = state.brushes.theme();
            let canvas = Canvas::new(client.right, client.bottom, theme, state.dpi);
            if let Some(mut canvas) = canvas {
                state.paint(hwnd, &mut canvas);
                canvas.present(hdc, 0, 0);
            }
            gdi::EndPaint(hwnd, &paint);
        }
        ui::WM_ERASEBKGND => return 1,
        ui::WM_CTLCOLOREDIT => {
            return win32::static_colors(&state.brushes, wparam as gdi::HDC, true, false) as isize;
        }
        ui::WM_CTLCOLORLISTBOX => return state.brushes.background() as isize,
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => state.refresh_theme(hwnd),
        ui::WM_DESTROY => {
            ui::KillTimer(hwnd, TICK);
            ui::PostQuitMessage(0);
        }
        ui::WM_NCDESTROY => {
            let pointer = ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut State;
            drop(Box::from_raw(pointer));
            return ui::DefWindowProcW(hwnd, message, wparam, lparam);
        }
        _ => return ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
    0
}
