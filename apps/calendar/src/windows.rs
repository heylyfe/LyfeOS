#![allow(unsafe_code)]

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use chrono_tz::Tz;
use daily_core::app::{Command, Daily};
use daily_core::calendar::{datetime_from_ms, Occurrence, Recurrence};
use daily_core::calendar_grid::{CalendarGrid, CalendarGridCell};
use daily_core::clock::ClockNow;
use daily_core::runtime::{system_app, SystemBackend};
use design_tokens::ui::win32::canvas::{
    self, button_face, palette, Canvas, Look, CENTER, LEFT, RIGHT,
};
use design_tokens::ui::win32::{self, panel, AppClass, Brushes, IconKind};
use design_tokens::ui::{Metrics, UiTheme};
use design_tokens::Rgb;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const IDC_TAB: i32 = 100;
const IDC_BACK: i32 = 110;
const IDC_TODAY: i32 = 111;
const IDC_NEXT: i32 = 112;
const IDC_EVENTS: i32 = 120;
const IDC_REMIND: i32 = 121;
const IDC_DELETE: i32 = 122;
const IDC_NEW: i32 = 130;
const IDC_ADD: i32 = 131;
const IDC_IMPORT: i32 = 132;
const IDC_EXPORT: i32 = 133;
const IDC_OPEN: i32 = 134;
const IDC_DAY: i32 = 1000;
const DAYS: usize = 42;
const TIMER_ID: usize = 1;
const FLYOUT: &str = "LyfeOS.Calendar.Flyout";
/// How long a flyout that was clicked away still counts as open, so that the
/// click on the clock that closed it does not open it again.
const LINGER_MS: u32 = 700;
const GWLP_USERDATA: i32 = -21;
const EDGE: i32 = 20;
const FLYOUT_SIZE: (i32, i32) = (780, 580);
/// How wide the tear-off page is.
const PAGE: i32 = 264;
const REMIND_MINUTES: u32 = 10;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const HINT: &str = "Write it your way: dentist Tuesday 3pm, or Mum's birthday 3 May every year.";
const SHORT_HINT: &str = "For example: dentist Tuesday 3pm";
const ICS: &[(&str, &str)] = &[("Calendar file", "*.ics")];

struct Fonts {
    day: gdi::HFONT,
    title: gdi::HFONT,
    large: gdi::HFONT,
    strong: gdi::HFONT,
    body: gdi::HFONT,
    small: gdi::HFONT,
}

impl Fonts {
    fn new(dpi: u32) -> Self {
        let metrics = Metrics::standard();
        Self {
            day: win32::create_font(dpi, 112, true),
            title: win32::create_font(dpi, 26, true),
            large: win32::create_font(dpi, 18, true),
            strong: win32::create_font(dpi, metrics.font_body, true),
            body: win32::create_font(dpi, metrics.font_body, false),
            small: win32::create_font(dpi, metrics.font_small, false),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        let all = [
            self.day,
            self.title,
            self.large,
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

struct State {
    /// The small one above the taskbar clock.
    flyout: bool,
    app: Option<Daily<SystemBackend>>,
    zone: Tz,
    /// A week at a time instead of a month.
    week: bool,
    today: NaiveDate,
    /// The day on the tear-off page; the grid shows its month or week.
    day: NaiveDate,
    grid: Option<CalendarGrid>,
    notice: String,
    failed: bool,
    dpi: u32,
    fonts: Fonts,
    brushes: Brushes,
    tabs: [HWND; 2],
    back: HWND,
    today_button: HWND,
    next: HWND,
    days: Vec<HWND>,
    events: HWND,
    remind: HWND,
    delete: HWND,
    new: HWND,
    add: HWND,
    import: HWND,
    export: HWND,
}

impl State {
    fn create(hwnd: HWND, flyout: bool) -> Result<Box<Self>, String> {
        let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
        let (_, zone, today) = here_and_now()?;
        let (app, notice) = match system_app() {
            Ok(app) => (Some(app), String::new()),
            Err(error) => (None, format!("Calendar could not start. {error}")),
        };
        let button = |id: i32, text: &str| {
            let button = win32::button(hwnd, id, text, 0, 0, 1, 1);
            canvas::watch_mouse(button);
            button
        };
        // The arrow keys move between the days; Tab goes past all of them.
        let group = |button: HWND| {
            style(button, ui::WS_GROUP, true);
            button
        };
        let failed = app.is_none();
        let (export, export_name) = if flyout {
            (IDC_OPEN, "Open Calendar")
        } else {
            (IDC_EXPORT, "Export")
        };
        let state = Box::new(Self {
            flyout,
            app,
            zone,
            week: false,
            today,
            day: today,
            grid: None,
            notice,
            failed,
            dpi,
            fonts: Fonts::new(dpi),
            brushes: Brushes::new(),
            back: button(IDC_BACK, "Back"),
            today_button: button(IDC_TODAY, "Today"),
            next: button(IDC_NEXT, "Next"),
            tabs: [button(IDC_TAB, "Month"), button(IDC_TAB + 1, "Week")],
            days: (0..DAYS as i32)
                .map(|index| {
                    let day = button(IDC_DAY + index, "");
                    if index == 0 {
                        group(day)
                    } else {
                        day
                    }
                })
                .collect(),
            events: win32::control(
                hwnd,
                IDC_EVENTS,
                "ListBox",
                "",
                ui::WS_CHILD
                    | ui::WS_TABSTOP
                    | ui::WS_GROUP
                    | ui::WS_VSCROLL
                    | (ui::LBS_OWNERDRAWFIXED
                        | ui::LBS_HASSTRINGS
                        | ui::LBS_NOTIFY
                        | ui::LBS_NOINTEGRALHEIGHT) as u32,
                0,
                0,
                1,
                1,
            ),
            remind: button(IDC_REMIND, ""),
            delete: button(IDC_DELETE, "Delete"),
            new: win32::edit(hwnd, IDC_NEW, "", 0, 0, 1, 1, false, false),
            add: button(IDC_ADD, "Add"),
            import: button(IDC_IMPORT, "Import"),
            export: button(export, export_name),
        });
        if state.children().any(|child| child.is_null()) {
            return Err("could not create Calendar controls".into());
        }
        if flyout {
            for child in [state.tabs[0], state.tabs[1], state.import] {
                unsafe { ui::ShowWindow(child, ui::SW_HIDE) };
            }
        }
        win32::field_on_card(state.new);
        state.set_fonts();
        Ok(state)
    }

    fn children(&self) -> impl Iterator<Item = HWND> + '_ {
        let single = [
            self.back,
            self.today_button,
            self.next,
            self.events,
            self.remind,
            self.delete,
            self.new,
            self.add,
            self.import,
            self.export,
        ];
        self.tabs.iter().chain(&self.days).copied().chain(single)
    }

    fn set_fonts(&self) {
        for child in self.children() {
            win32::set_font(child, self.fonts.body);
        }
        unsafe {
            let height = self.px(52) as isize;
            ui::SendMessageW(self.events, ui::LB_SETITEMHEIGHT, 0, height);
        }
    }

    fn px(&self, value: i32) -> i32 {
        Metrics::scale(value, self.dpi)
    }

    fn say(&mut self, hwnd: HWND, result: Result<String, String>) {
        self.failed = result.is_err();
        self.notice = result.unwrap_or_else(|error| error);
        redraw(hwnd);
    }

    /// Runs a command, and says what happened.
    fn act(&mut self, hwnd: HWND, command: Command) -> bool {
        let now = daily_core::time::system_now();
        let result = match self.app.as_mut() {
            Some(app) => crate::execute(app, command, now),
            None => Err("Calendar could not start, so nothing was saved.".into()),
        };
        let done = result.is_ok();
        self.say(hwnd, result.map(|response| response.lines.join(" ")));
        self.show(hwnd);
        done
    }

    /// What was typed: a new event, or a command for those who know them.
    fn add_typed(&mut self, hwnd: HWND) {
        let text = win32::window_text(self.new);
        if text.trim().is_empty() {
            win32::focus(self.new);
            return self.say(hwnd, Err("Write what it is and when first.".into()));
        }
        let command = match crate::interpret(&text) {
            Ok(command) => command,
            Err(error) => return self.say(hwnd, Err(error)),
        };
        let known = |state: &Self| -> Vec<String> {
            let events = state.app.iter().flat_map(|app| app.calendar().events());
            events.map(|event| event.uid.clone()).collect()
        };
        let before = known(self);
        if !self.act(hwnd, command) {
            return;
        }
        win32::set_text(self.new, "");
        // Turn to the page of the event that was just added.
        let events = self.app.iter().flat_map(|app| app.calendar().events());
        let added = events
            .filter(|event| !before.contains(&event.uid))
            .map(|event| event.start.naive().date())
            .next_back();
        if let Some(day) = added {
            self.turn_to(hwnd, day);
        }
    }

    fn turn_to(&mut self, hwnd: HWND, day: NaiveDate) {
        self.day = day;
        self.show(hwnd);
    }

    /// One month or week on, or back.
    fn step(&mut self, hwnd: HWND, by: i32) {
        let day = if self.week {
            self.day
                .checked_add_signed(Duration::days(7 * i64::from(by)))
        } else {
            let months = chrono::Months::new(1);
            if by > 0 {
                self.day.checked_add_months(months)
            } else {
                self.day.checked_sub_months(months)
            }
        };
        if let Some(day) = day {
            self.notice.clear();
            self.turn_to(hwnd, day);
        }
    }

    /// Hands out due reminders, and follows midnight.
    fn tick(&mut self, hwnd: HWND) {
        let (now, zone, today) = match here_and_now() {
            Ok(now) => now,
            Err(error) => return self.say(hwnd, Err(error)),
        };
        if self.day == self.today {
            self.day = today;
        }
        (self.zone, self.today) = (zone, today);
        match self.app.as_mut().map(|app| app.tick_calendar(now, zone)) {
            Some(Ok(lines)) if !lines.is_empty() => self.say(hwnd, Ok(lines.join(" "))),
            Some(Err(error)) => self.say(hwnd, Err(error.to_string())),
            _ => {}
        }
        self.show(hwnd);
    }

    /// Reads the events of the page and grid again and shows them.
    fn show(&mut self, hwnd: HWND) {
        let now = daily_core::time::system_now();
        let grid = self.app.as_mut().map(|app| {
            // Picks up what Launcher or another program added.
            crate::execute(app, Command::CalendarToday, now)?;
            let calendar = app.calendar();
            let grid = if self.week {
                CalendarGrid::week(calendar, self.day, self.zone, self.today)
            } else {
                let (year, month) = (self.day.year(), self.day.month());
                CalendarGrid::month(calendar, year, month, self.zone, self.today)
            };
            grid.map_err(|error| error.to_string())
        });
        match grid {
            Some(Ok(mut grid)) => {
                // Weeks that are all next month would only make the days smaller.
                while grid.cells.len() > 7 && !grid.cells[grid.cells.len() - 7].in_month {
                    grid.cells.truncate(grid.cells.len() - 7);
                }
                self.grid = Some(grid);
            }
            Some(Err(error)) => {
                self.failed = true;
                self.notice = error;
            }
            None => {}
        }
        let unreadable = self.app.iter().flat_map(|app| app.calendar().unreadable());
        let unreadable = unreadable.cloned().collect::<Vec<_>>();
        if self.notice.is_empty() && !unreadable.is_empty() {
            self.failed = true;
            self.notice = format!("Left out, can't be read: {}", unreadable.join("; "));
        }
        for (index, button) in self.days.iter().enumerate() {
            let cell = self.cells().get(index);
            if let Some(cell) = cell {
                let count = match cell.events.len() {
                    0 => "no events".into(),
                    1 => "1 event".into(),
                    count => format!("{count} events"),
                };
                let day = cell.date.format("%A %-d %B %Y");
                win32::set_text(*button, &format!("{day}, {count}"));
                style(*button, ui::WS_TABSTOP, cell.date == self.day);
            }
            unsafe {
                ui::ShowWindow(
                    *button,
                    if cell.is_some() {
                        ui::SW_SHOWNA
                    } else {
                        ui::SW_HIDE
                    },
                );
            }
        }
        self.fill_events();
        self.arrange(hwnd);
        win32::invalidate_tree(hwnd);
    }

    fn cells(&self) -> &[CalendarGridCell] {
        self.grid.as_ref().map_or(&[], |grid| &grid.cells)
    }

    /// The events on the page.
    fn page(&self) -> &[Occurrence] {
        let cell = self.cells().iter().find(|cell| cell.date == self.day);
        cell.map_or(&[], |cell| &cell.events)
    }

    fn fill_events(&self) {
        unsafe {
            let ask = |what, wparam, lparam| ui::SendMessageW(self.events, what, wparam, lparam);
            let chosen = ask(ui::LB_GETCURSEL, 0, 0);
            ask(ui::WM_SETREDRAW, 0, 0);
            ask(ui::LB_RESETCONTENT, 0, 0);
            for event in self.page() {
                let text = format!("{}, {}", event.event.summary, self.when(event));
                let text = win32::wide(&text);
                ask(ui::LB_ADDSTRING, 0, text.as_ptr() as isize);
            }
            ask(ui::LB_SETCURSEL, chosen.max(0) as usize, 0);
            ask(ui::WM_SETREDRAW, 1, 0);
        }
        self.name_reminder();
    }

    fn name_reminder(&self) {
        let text = match self.chosen().map(|event| event.event.reminder_minutes) {
            Some(Some(_)) => "Turn reminder off",
            _ => "Remind 10 min before",
        };
        win32::set_text(self.remind, text);
        redraw(self.remind);
    }

    fn chosen(&self) -> Option<&Occurrence> {
        let row = unsafe { ui::SendMessageW(self.events, ui::LB_GETCURSEL, 0, 0) };
        self.page().get(usize::try_from(row).ok()?)
    }

    fn toggle_reminder(&mut self, hwnd: HWND) {
        let Some(event) = self.chosen().map(|chosen| chosen.event.clone()) else {
            return;
        };
        let minutes = match event.reminder_minutes {
            Some(_) => 0,
            None => REMIND_MINUTES,
        };
        let uid = event.uid.clone();
        if self.act(hwnd, Command::EventReminder { uid, minutes }) {
            let name = event.summary;
            let done = match minutes {
                0 => format!("No reminder for {name}."),
                _ => format!("Windows reminds you {minutes} minutes before {name}."),
            };
            self.say(hwnd, Ok(done));
        }
    }

    fn delete_chosen(&mut self, hwnd: HWND) {
        let Some(event) = self.chosen().map(|chosen| chosen.event.clone()) else {
            return;
        };
        let repeats = match event.recurrence {
            Recurrence::Once => "",
            Recurrence::Repeating { .. } => " It repeats, and every one of them goes.",
        };
        let question = win32::wide(&format!("Delete “{}”?{repeats}", event.summary));
        let title = win32::wide("Calendar");
        let how = ui::MB_YESNO | ui::MB_ICONQUESTION | ui::MB_DEFBUTTON2;
        let answer = unsafe { ui::MessageBoxW(hwnd, question.as_ptr(), title.as_ptr(), how) };
        if answer == ui::IDYES {
            self.act(hwnd, Command::EventDelete { uid: event.uid });
            // The Delete button may be gone now, and must not keep the keyboard.
            win32::focus(self.new);
        }
    }

    fn when(&self, event: &Occurrence) -> String {
        let (start, end) = (
            event.start.with_timezone(&self.zone),
            event.end.with_timezone(&self.zone),
        );
        let time = if event.all_day() {
            let last = end.date_naive().pred_opt().unwrap_or(end.date_naive());
            if last > start.date_naive() {
                format!("{} to {}", start.format("%-d %b"), last.format("%-d %b"))
            } else {
                "All day".into()
            }
        } else if start.date_naive() == end.date_naive() {
            format!("{} to {}", start.format("%H:%M"), end.format("%H:%M"))
        } else {
            format!(
                "{} to {}",
                start.format("%-d %b %H:%M"),
                end.format("%-d %b %H:%M")
            )
        };
        match event.event.reminder_minutes {
            Some(minutes) => format!("{time}, remind {minutes} min"),
            None => time,
        }
    }

    fn files(&mut self, hwnd: HWND, import: bool) {
        let asked = if import {
            panel::ask_open(hwnd, "Import a calendar file", ICS)
        } else {
            panel::ask_save(hwnd, "Export your calendar", ICS, "Calendar.ics")
        };
        match asked {
            Ok(Some(path)) => {
                self.act(
                    hwnd,
                    if import {
                        Command::CalendarImport(path)
                    } else {
                        Command::CalendarExport(path)
                    },
                );
            }
            Ok(None) => {}
            Err(error) => self.say(hwnd, Err(error.into())),
        }
    }

    fn command(&mut self, hwnd: HWND, id: i32, code: u32) {
        if id == IDC_EVENTS && code == ui::LBN_SELCHANGE {
            return self.name_reminder();
        }
        if id == ui::IDOK {
            // Enter: presses the button it is on, or adds what was typed.
            let focus = unsafe { input::GetFocus() };
            let button = unsafe { ui::GetDlgCtrlID(focus) };
            match button {
                IDC_NEW => self.add_typed(hwnd),
                ui::IDOK | IDC_EVENTS => {}
                _ => self.command(hwnd, button, ui::BN_CLICKED),
            }
            return;
        }
        if code != ui::BN_CLICKED {
            return;
        }
        match id {
            IDC_TAB | 101 => {
                self.week = id != IDC_TAB;
                self.show(hwnd);
            }
            IDC_BACK => self.step(hwnd, -1),
            IDC_NEXT => self.step(hwnd, 1),
            IDC_TODAY => {
                self.notice.clear();
                self.turn_to(hwnd, self.today);
            }
            IDC_REMIND => self.toggle_reminder(hwnd),
            IDC_DELETE => self.delete_chosen(hwnd),
            IDC_ADD => self.add_typed(hwnd),
            IDC_IMPORT => self.files(hwnd, true),
            IDC_EXPORT => self.files(hwnd, false),
            IDC_OPEN => match open_window() {
                Ok(()) => close(hwnd),
                Err(error) => self.say(hwnd, Err(format!("Calendar did not open. {error}"))),
            },
            ui::IDCANCEL if self.flyout => close(hwnd),
            _ => {
                let index = usize::try_from(id - IDC_DAY).ok();
                let cell = index.and_then(|index| self.cells().get(index));
                if let Some(day) = cell.map(|cell| cell.date) {
                    self.notice.clear();
                    self.turn_to(hwnd, day);
                    // A day of another month turned the grid: follow it.
                    let at = self.cells().iter().position(|cell| cell.date == day);
                    if let Some(at) = at {
                        win32::focus(self.days[at]);
                    }
                }
            }
        }
    }

    fn client(&self, hwnd: HWND) -> RECT {
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(hwnd, &mut client);
        }
        client
    }

    /// The tear-off page at the left.
    fn page_card(&self, hwnd: HWND) -> RECT {
        let edge = self.px(EDGE);
        RECT {
            left: edge,
            top: edge,
            right: edge + self.px(PAGE),
            bottom: self.client(hwnd).bottom - edge,
        }
    }

    /// The card that new events are written on.
    fn form(&self, hwnd: HWND) -> RECT {
        let client = self.client(hwnd);
        let edge = self.px(EDGE);
        RECT {
            left: self.page_card(hwnd).right + edge,
            top: client.bottom - edge - self.px(104),
            right: client.right - edge,
            bottom: client.bottom - edge,
        }
    }

    /// The days, below the names of the weekdays.
    fn grid_area(&self, hwnd: HWND) -> RECT {
        let form = self.form(hwnd);
        RECT {
            top: self.px(EDGE + 76),
            bottom: form.top - self.px(14),
            ..form
        }
    }

    fn arrange(&self, hwnd: HWND) {
        let px = |value| self.px(value);
        let place = |child: HWND, left: i32, top: i32, width: i32, height: i32| unsafe {
            ui::MoveWindow(child, left, top, width.max(1), height.max(1), 1);
        };
        let page = self.page_card(hwnd);
        let (left, width) = (page.left + px(12), page.right - page.left - px(24));
        let top = page.top + px(264);
        let has_events = !self.page().is_empty();
        let remind = page.bottom - px(52);
        place(self.events, left, top, width, remind - px(8) - top);
        place(self.remind, left, remind, width - px(76), px(40));
        place(self.delete, left + width - px(68), remind, px(68), px(40));
        for child in [self.events, self.remind, self.delete] {
            unsafe {
                let how = if has_events {
                    ui::SW_SHOWNA
                } else {
                    ui::SW_HIDE
                };
                ui::ShowWindow(child, how);
            }
        }

        let form = self.form(hwnd);
        let top = px(EDGE);
        let mut right = form.right;
        for (child, width, gap) in [
            (self.next, 36, 0),
            (self.today_button, 72, 0),
            (self.back, 36, 0),
            (self.tabs[1], 72, 16),
            (self.tabs[0], 72, 0),
        ] {
            right -= px(width + gap);
            place(child, right, top, px(width), px(36));
        }

        let grid = self.grid_area(hwnd);
        let rows = self.cells().len().div_ceil(7).max(1) as i32;
        let gap = px(6);
        let (wide, tall) = (grid.right - grid.left + gap, grid.bottom - grid.top + gap);
        for (index, day) in (0..).zip(&self.days) {
            let (row, column) = (index / 7, index % 7);
            let (left, top) = (wide * column / 7, tall * row / rows);
            let (right, bottom) = (wide * (column + 1) / 7, tall * (row + 1) / rows);
            place(
                *day,
                grid.left + left,
                grid.top + top,
                right - left - gap,
                bottom - top - gap,
            );
        }

        let (left, right) = (form.left + px(12), form.right - px(12));
        let top = form.top + px(12);
        place(self.new, left, top, right - left - px(92), px(40));
        place(self.add, right - px(84), top, px(84), px(40));
        let top = form.bottom - px(42);
        let export = px(if self.flyout { 124 } else { 72 });
        place(self.export, right - export, top, export, px(32));
        place(self.import, right - px(144), top, px(72), px(32));
    }

    fn paint(&self, hwnd: HWND, canvas: &mut Canvas) {
        let (theme, px) = (canvas.theme, |value| self.px(value));
        canvas.fill(canvas.all, theme.background);
        self.paint_page(self.page_card(hwnd), canvas);

        let form = self.form(hwnd);
        let title = RECT {
            left: form.left,
            top: px(EDGE),
            right: form.right - px(if self.flyout { 152 } else { 312 }),
            bottom: px(EDGE + 36),
        };
        let shown = if self.week {
            let monday = self.day.week(Weekday::Mon);
            let (first, last) = (monday.first_day(), monday.last_day());
            let first = if first.month() == last.month() {
                first.format("%-d")
            } else {
                first.format("%-d %b")
            };
            format!("{first} to {}", last.format("%-d %b"))
        } else {
            self.day.format("%B %Y").to_string()
        };
        canvas.text(&shown, title, self.fonts.title, theme.text, LEFT);

        let grid = self.grid_area(hwnd);
        let wide = grid.right - grid.left + px(6);
        for (index, name) in (0..).zip(WEEKDAYS) {
            let place = RECT {
                left: grid.left + wide * index / 7 + px(8),
                top: grid.top - px(24),
                right: grid.left + wide * (index + 1) / 7,
                bottom: grid.top - px(4),
            };
            canvas.text(name, place, self.fonts.small, theme.text_muted, LEFT);
        }

        canvas.boxed(form, px(20), px(1), theme.surface, theme.border);
        let words = RECT {
            left: form.left + px(16),
            top: form.bottom - px(42),
            right: form.right - px(164),
            bottom: form.bottom - px(10),
        };
        let (text, color) = if self.notice.is_empty() {
            let hint = if self.flyout { SHORT_HINT } else { HINT };
            (hint, theme.text_muted)
        } else if self.failed {
            (self.notice.as_str(), theme.danger)
        } else {
            (self.notice.as_str(), theme.text)
        };
        canvas.text(text, words, self.fonts.small, color, LEFT);
    }

    /// A page of a tear-off calendar: the day as big as it goes, Sundays in
    /// red and Saturdays in blue as in Japan.
    fn paint_page(&self, page: RECT, canvas: &mut Canvas) {
        let (theme, px) = (canvas.theme, |value| self.px(value));
        canvas.boxed(page, px(20), px(1), theme.surface_raised, theme.border);
        let middle = (page.left + page.right) / 2;
        // The two holes it hangs from.
        for side in [-1, 1] {
            let at = ((middle + side * px(56)) as f32, (page.top + px(20)) as f32);
            canvas.dot(at, px(6) as f32, theme.border);
            canvas.dot(at, px(5) as f32, theme.background);
        }
        let line = |top: i32, height: i32| RECT {
            left: page.left + px(20),
            top: page.top + px(top),
            right: page.right - px(20),
            bottom: page.top + px(top + height),
        };
        let month = self.day.format("%B").to_string();
        let year = self.day.format("%Y").to_string();
        canvas.text(&month, line(40, 28), self.fonts.large, theme.text, LEFT);
        canvas.text(
            &year,
            line(40, 28),
            self.fonts.large,
            theme.text_muted,
            RIGHT,
        );
        let color = day_color(self.day, &theme);
        let day = self.day.day().to_string();
        canvas.text(&day, line(68, 136), self.fonts.day, color, CENTER);
        let name = if self.day == self.today {
            self.day.format("Today, %A").to_string()
        } else {
            self.day.format("%A").to_string()
        };
        canvas.text(&name, line(204, 28), self.fonts.large, theme.text, CENTER);
        // Where it tears.
        let y = (page.top + px(248)) as f32;
        let mut x = page.left + px(20);
        while x < page.right - px(20) {
            let to = (x + px(6)).min(page.right - px(20));
            let thick = px(1) as f32 * 1.5;
            canvas.stroke((x as f32, y), (to as f32, y), thick, theme.border);
            x += px(12);
        }
        if self.page().is_empty() {
            let place = line(264, 40);
            let nothing = "Nothing planned";
            canvas.text(nothing, place, self.fonts.body, theme.text_muted, CENTER);
        }
    }

    fn paint_event(&self, item: &controls::DRAWITEMSTRUCT) {
        let Some(event) = self.page().get(item.itemID as usize) else {
            return;
        };
        let rect = item.rcItem;
        let theme = self.brushes.theme();
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let Some(mut canvas) = Canvas::new(width, height, theme, self.dpi) else {
            return;
        };
        let px = |value| self.px(value);
        canvas.fill(canvas.all, theme.surface_raised);
        let mut face = canvas.all;
        face.bottom -= px(4);
        let is = |state| item.itemState & state != 0;
        if is(controls::ODS_FOCUS) && !is(controls::ODS_NOFOCUSRECT) {
            canvas.boxed(face, px(12), px(2), theme.surface, theme.focus_ring);
        } else if is(controls::ODS_SELECTED) && self.page().len() > 1 {
            canvas.round(face, px(12), theme.surface);
        }
        let bar = RECT {
            left: px(8),
            top: px(8),
            right: px(14),
            bottom: face.bottom - px(8),
        };
        canvas.pastel(bar, 3, event_color(event));
        let line = |top: i32| RECT {
            left: px(24),
            top: px(top),
            right: width - px(8),
            bottom: px(top + 20),
        };
        let name = &event.event.summary;
        canvas.text(name, line(5), self.fonts.strong, theme.text, LEFT);
        let when = self.when(event);
        canvas.text(&when, line(24), self.fonts.small, theme.text_muted, LEFT);
        canvas.present(item.hDC, rect.left, rect.top);
    }

    fn paint_day(&self, item: &controls::DRAWITEMSTRUCT, cell: &CalendarGridCell) {
        let theme = self.brushes.theme();
        let px = |value| self.px(value);
        let look = if cell.in_month {
            Look::Soft
        } else {
            Look::Quiet
        };
        let face = button_face(item, look, 12, theme.background, theme, self.dpi);
        let Some((mut canvas, _)) = face else {
            return;
        };
        let all = canvas.all;
        let focused = item.itemState & controls::ODS_FOCUS != 0
            && item.itemState & controls::ODS_NOFOCUSRECT == 0;
        if cell.date == self.day && !focused {
            canvas.boxed(all, px(12), px(2), theme.surface_raised, theme.accent);
        }
        let number = RECT {
            left: px(6),
            top: px(6),
            right: px(30),
            bottom: px(30),
        };
        let color = if cell.is_today {
            canvas.round(number, px(12), theme.accent_fill);
            theme.accent_text
        } else if cell.in_month {
            theme.text
        } else {
            theme.text_muted
        };
        let text = cell.date.day().to_string();
        canvas.text(&text, number, self.fonts.strong, color, CENTER);

        if self.flyout {
            // Too narrow for names; the page at the left has them.
            for (index, event) in (0..3).zip(&cell.events) {
                let left = px(9 + 14 * index);
                let dot = RECT {
                    left,
                    top: px(36),
                    right: left + px(10),
                    bottom: px(46),
                };
                canvas.pastel(dot, 5, event_color(event));
            }
            canvas.present(item.hDC, item.rcItem.left, item.rcItem.top);
            return;
        }

        // A week has room for the time above the name.
        let tall = if self.week { 38 } else { 17 };
        let room = (all.bottom - px(33) - px(4)) / px(tall + 2);
        let room = usize::try_from(room).unwrap_or(0);
        let count = cell.events.len();
        // The last line says how many more there are.
        let shown = if count > room {
            room.saturating_sub(1)
        } else {
            count
        };
        let line = |index: usize| {
            let top = px(33) + index as i32 * px(tall + 2);
            RECT {
                left: px(5),
                top,
                right: all.right - px(5),
                bottom: top + px(tall),
            }
        };
        for (index, event) in cell.events.iter().take(shown).enumerate() {
            let place = line(index);
            let ink = canvas.pastel(place, 6, event_color(event));
            let mut words = RECT {
                left: place.left + px(5),
                right: place.right - px(2),
                ..place
            };
            if self.week {
                let middle = (place.top + place.bottom) / 2;
                let time = if event.all_day() {
                    "All day".to_owned()
                } else {
                    let start = event.start.with_timezone(&self.zone);
                    start.format("%H:%M").to_string()
                };
                let first = RECT {
                    bottom: middle,
                    ..words
                };
                canvas.text(&time, first, self.fonts.small, ink, LEFT);
                words.top = middle;
            }
            let name = &event.event.summary;
            canvas.text(name, words, self.fonts.small, ink, LEFT);
        }
        if count > shown && room > 0 {
            let more = format!("{} more", count - shown);
            let place = line(shown);
            canvas.text(&more, place, self.fonts.small, theme.text_muted, CENTER);
        }
        canvas.present(item.hDC, item.rcItem.left, item.rcItem.top);
    }

    fn paint_button(&self, item: &controls::DRAWITEMSTRUCT) {
        let id = item.CtlID as i32;
        if let Some(cell) = usize::try_from(id - IDC_DAY)
            .ok()
            .and_then(|index| self.cells().get(index))
        {
            return self.paint_day(item, cell);
        }
        let theme = self.brushes.theme();
        let (look, behind) = match id {
            IDC_ADD => (Look::Primary, theme.surface),
            IDC_IMPORT | IDC_EXPORT | IDC_OPEN => (Look::Quiet, theme.surface),
            IDC_REMIND | IDC_DELETE => (Look::Soft, theme.surface_raised),
            IDC_TAB | 101 if (id != IDC_TAB) == self.week => (Look::Primary, theme.background),
            _ => (Look::Quiet, theme.background),
        };
        let face = button_face(item, look, 20, behind, theme, self.dpi);
        let Some((mut canvas, color)) = face else {
            return;
        };
        if id == IDC_BACK || id == IDC_NEXT {
            let side = canvas.px(if id == IDC_BACK { 3 } else { -3 }) as f32;
            let (x, y) = (
                canvas.all.right as f32 / 2.0,
                canvas.all.bottom as f32 / 2.0,
            );
            let (arm, thick) = (canvas.px(5) as f32, canvas.px(2) as f32);
            canvas.stroke((x + side, y - arm), (x - side, y), thick, color);
            canvas.stroke((x - side, y), (x + side, y + arm), thick, color);
        } else {
            let text = win32::window_text(item.hwndItem);
            canvas.text(&text, canvas.all, self.fonts.body, color, CENTER);
        }
        canvas.present(item.hDC, item.rcItem.left, item.rcItem.top);
    }

    fn refresh_theme(&mut self, hwnd: HWND) {
        self.brushes.refresh();
        let theme = self.brushes.theme();
        canvas::blend_title_bar(hwnd, &theme);
        canvas::theme_scroll_bars(self.events, &theme);
        win32::invalidate_tree(hwnd);
    }
}

/// The same event always has the same pastel.
fn event_color(event: &Occurrence) -> &'static str {
    let colors = ["sakura", "sky", "mint", "butter", "lilac", "peach"];
    let sum = event.event.uid.bytes().map(usize::from).sum::<usize>();
    colors[sum % colors.len()]
}

fn day_color(day: NaiveDate, theme: &UiTheme) -> Rgb {
    let color = match day.weekday() {
        Weekday::Sun => palette("rose"),
        Weekday::Sat => theme.accent,
        _ => theme.text,
    };
    // Big figures need 3 to 1.
    if theme.name == "high-contrast" || color.contrast_ratio(&theme.surface_raised) < 3.0 {
        theme.text
    } else {
        color
    }
}

fn style(hwnd: HWND, flag: u32, on: bool) {
    unsafe {
        let old = ui::GetWindowLongPtrW(hwnd, ui::GWL_STYLE);
        let flag = flag as isize;
        let new = if on { old | flag } else { old & !flag };
        ui::SetWindowLongPtrW(hwnd, ui::GWL_STYLE, new);
    }
}

fn redraw(hwnd: HWND) {
    unsafe {
        gdi::InvalidateRect(hwnd, null(), 0);
    }
}

fn here_and_now() -> Result<(ClockNow, Tz, NaiveDate), String> {
    let now = daily_core::time::system_now();
    let zone = daily_core::time::system_zone().unwrap_or(Tz::UTC);
    let today = datetime_from_ms(now.unix_ms)
        .map_err(|error| error.to_string())?
        .with_timezone(&zone)
        .date_naive();
    Ok((now, zone, today))
}

pub fn run() -> Result<(), String> {
    let class = AppClass::register(
        "LyfeOS.Calendar.Window",
        IconKind::Calendar,
        Some(window_proc),
    )?;
    let hwnd = class.create("Calendar", 1000, 760, null())?;
    if let Some(state) = unsafe { state_of(hwnd) } {
        state.refresh_theme(hwnd);
        state.show(hwnd);
        win32::focus(state.new);
    }
    unsafe {
        // The first tick hands out what is due; later ones follow the minute.
        ui::SetTimer(hwnd, TIMER_ID, 1, None);
    }
    win32::message_loop()
}

/// The same calendar, small and beside the taskbar clock. A click elsewhere or
/// Esc closes it. The clock starts this: `windhawk/taskbar-clock-calendar.wh.cpp`.
pub fn flyout() -> Result<(), String> {
    let name = win32::wide(FLYOUT);
    let open = unsafe { ui::FindWindowW(name.as_ptr(), null()) };
    if !open.is_null() {
        close(open);
        return Ok(());
    }
    let _class = AppClass::register(FLYOUT, IconKind::Calendar, Some(window_proc))?;
    let title = win32::wide("Calendar");
    let mut mouse = POINT::default();
    let mut screen = gdi::MONITORINFO {
        cbSize: size_of::<gdi::MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        ui::GetCursorPos(&mut mouse);
        let monitor = gdi::MonitorFromPoint(mouse, gdi::MONITOR_DEFAULTTONEAREST);
        gdi::GetMonitorInfoW(monitor, &mut screen);
        let work = screen.rcWork;
        let hwnd = ui::CreateWindowExW(
            ui::WS_EX_CONTROLPARENT | ui::WS_EX_TOOLWINDOW | ui::WS_EX_TOPMOST,
            name.as_ptr(),
            title.as_ptr(),
            ui::WS_POPUP | ui::WS_CLIPCHILDREN,
            // On its monitor from the start, so that the scale is right.
            work.left,
            work.top,
            1,
            1,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        let Some(state) = state_of(hwnd) else {
            return Err("could not create the small calendar".into());
        };
        ui::SetWindowTextW(hwnd, title.as_ptr());
        canvas::round_corners(hwnd);
        let place = beside_clock(work, mouse.y, |value| state.px(value));
        let (width, height) = (place.right - place.left, place.bottom - place.top);
        let how = ui::SWP_NOACTIVATE;
        let top = ui::HWND_TOPMOST;
        ui::SetWindowPos(hwnd, top, place.left, place.top, width, height, how);
        state.refresh_theme(hwnd);
        state.show(hwnd);
        ui::ShowWindow(hwnd, ui::SW_SHOW);
        ui::SetForegroundWindow(hwnd);
        win32::focus(state.new);
    }
    win32::message_loop()
}

/// The corner of the screen where the clock is: at the right, on the side of
/// the taskbar that was clicked.
fn beside_clock(work: RECT, clicked: i32, px: impl Fn(i32) -> i32) -> RECT {
    let gap = px(12);
    let width = px(FLYOUT_SIZE.0).min(work.right - work.left - 2 * gap);
    let height = px(FLYOUT_SIZE.1).min(work.bottom - work.top - 2 * gap);
    let right = work.right - gap;
    let top = if clicked < (work.top + work.bottom) / 2 {
        work.top + gap
    } else {
        work.bottom - gap - height
    };
    RECT {
        left: right - width,
        top,
        right,
        bottom: top + height,
    }
}

fn open_window() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let me = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut calendar = std::process::Command::new(me);
    let started = calendar.creation_flags(CREATE_NO_WINDOW).spawn();
    started.map(drop).map_err(|error| error.to_string())
}

fn is_ours(hwnd: HWND) -> bool {
    let mut owner = 0;
    unsafe { ui::GetWindowThreadProcessId(hwnd, &mut owner) };
    owner == std::process::id()
}

fn close(hwnd: HWND) {
    unsafe { ui::PostMessageW(hwnd, ui::WM_CLOSE, 0, 0) };
}

/// Fires just after each minute starts, so reminders are on time.
unsafe fn start_minute_timer(hwnd: HWND) {
    let into_minute = (daily_core::time::system_now().unix_ms % 60_000) as u32;
    ui::SetTimer(hwnd, TIMER_ID, 60_050 - into_minute, None);
}

unsafe fn state_of<'a>(hwnd: HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == ui::WM_NCCREATE {
        let create = &*(lparam as *const ui::CREATESTRUCTW);
        let flyout = create.style as u32 & ui::WS_POPUP != 0;
        return match State::create(hwnd, flyout) {
            Ok(state) => {
                ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
                1
            }
            Err(error) => {
                win32::show_error(hwnd, &error);
                0
            }
        };
    }
    let Some(state) = state_of(hwnd) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_SIZE => {
            state.arrange(hwnd);
            win32::invalidate_tree(hwnd);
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
        ui::WM_GETMINMAXINFO if !state.flyout => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            info.ptMinTrackSize.x = state.px(920);
            info.ptMinTrackSize.y = state.px(660);
        }
        // Our own question boxes take the keyboard too, and leave it open.
        ui::WM_ACTIVATE
            if state.flyout
                && wparam & 0xffff == ui::WA_INACTIVE as usize
                && !is_ours(lparam as HWND) =>
        {
            ui::ShowWindow(hwnd, ui::SW_HIDE);
            ui::SetTimer(hwnd, TIMER_ID, LINGER_MS, None);
        }
        ui::WM_TIMER if state.flyout => close(hwnd),
        ui::WM_TIMER => {
            start_minute_timer(hwnd);
            state.tick(hwnd);
        }
        ui::WM_COMMAND => {
            state.command(hwnd, (wparam & 0xffff) as i32, (wparam >> 16) as u32);
        }
        ui::WM_DRAWITEM => {
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            if item.CtlID as i32 == IDC_EVENTS {
                state.paint_event(item);
            } else {
                state.paint_button(item);
            }
            return 1;
        }
        ui::WM_PAINT => {
            let mut paint = std::mem::zeroed();
            let hdc = gdi::BeginPaint(hwnd, &mut paint);
            let client = state.client(hwnd);
            let theme = state.brushes.theme();
            let canvas = Canvas::new(client.right, client.bottom, theme, state.dpi);
            if let Some(mut canvas) = canvas {
                state.paint(hwnd, &mut canvas);
                canvas.present(hdc, 0, 0);
            }
            gdi::EndPaint(hwnd, &paint);
        }
        ui::WM_ERASEBKGND => return 1,
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORLISTBOX => {
            return win32::static_colors(&state.brushes, wparam as gdi::HDC, true, false) as isize;
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => state.refresh_theme(hwnd),
        ui::WM_DESTROY => {
            ui::KillTimer(hwnd, TIMER_ID);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flyout_stays_on_the_screen_beside_the_clock() {
        let work = |top, bottom| RECT {
            left: -1920,
            top,
            right: 0,
            bottom,
        };
        let sides = |r: RECT| (r.left, r.top, r.right, r.bottom);
        let below = beside_clock(work(0, 1032), 1050, |value| value);
        assert_eq!(sides(below), (-792, 440, -12, 1020));
        let above = beside_clock(work(48, 1080), 20, |value| value);
        assert_eq!(sides(above), (-792, 60, -12, 640));
        // Twice the size on a small screen: it shrinks instead of running off.
        let small = beside_clock(work(0, 720), 740, |value| 2 * value);
        assert_eq!(sides(small), (-1584, 24, -24, 696));
    }
}
