#![allow(unsafe_code)]

use chrono::{Datelike, NaiveDate};
use chrono_tz::Tz;
use daily_core::app::{Command, Daily};
use daily_core::calendar::{datetime_from_ms, Calendar};
use daily_core::calendar_grid::{CalendarGrid, CalendarGridCell, CalendarGridKind};
use daily_core::clock::ClockNow;
use daily_core::runtime::{system_app, SystemBackend};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::{colorref, shiori_layout, Metrics, Rect as UiRect};
use design_tokens::TokenSet;
use std::ptr::null;
use windows_sys::Win32::Foundation as foundation;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi as hidpi;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

const IDC_COMMAND: i32 = 100;
const IDC_RUN: i32 = 101;
const IDC_OUTPUT: i32 = 102;
const IDC_DISPLAY: i32 = 103;
const IDC_TODAY: i32 = 200;
const IDC_WEEK: i32 = 201;
const IDC_MONTH: i32 = 202;
const IDC_ADD: i32 = 203;
const IDC_IMPORT: i32 = 204;
const IDC_EXPORT: i32 = 205;
const IDC_DAY_BASE: i32 = 1000;
const IDC_WEEKDAY_BASE: i32 = 1100;
const DAY_BUTTON_COUNT: usize = 42;
const TIMER_ID: usize = 1;
const GWLP_USERDATA: i32 = -21;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

struct State {
    app: Option<Daily<SystemBackend>>,
    command: foundation::HWND,
    run: foundation::HWND,
    output: foundation::HWND,
    display: foundation::HWND,
    active_button: i32,
    view: Command,
    buttons: [foundation::HWND; 6],
    day_buttons: Vec<foundation::HWND>,
    weekday_labels: [foundation::HWND; 7],
    grid: Option<CalendarGrid>,
    selected_date: NaiveDate,
    today: NaiveDate,
    brushes: Brushes,
    font: gdi::HFONT,
    display_font: gdi::HFONT,
    notice: String,
    last_output: String,
}

impl State {
    fn create(hwnd: foundation::HWND) -> Result<Box<Self>, String> {
        let dpi = unsafe { hidpi::GetDpiForWindow(hwnd) }.max(96);
        let metrics = Metrics::standard();
        let font = win32::create_font(dpi, metrics.font_body, false);
        let display_font = win32::create_font(dpi, 24, true);
        if font.is_null() || display_font.is_null() {
            unsafe {
                gdi::DeleteObject(font);
                gdi::DeleteObject(display_font);
            }
            return Err("could not create Calendar fonts".into());
        }
        let today = current_context()?.2;
        let (app, notice) = match system_app() {
            Ok(app) => (Some(app), String::new()),
            Err(error) => (None, error.to_string()),
        };
        let day_buttons = (0..DAY_BUTTON_COUNT)
            .map(|index| win32::button(hwnd, IDC_DAY_BASE + index as i32, "", 0, 0, 1, 1))
            .collect::<Vec<_>>();
        let weekday_labels = std::array::from_fn(|index| {
            win32::static_control(
                hwnd,
                IDC_WEEKDAY_BASE + index as i32,
                WEEKDAYS[index],
                0,
                0,
                1,
                1,
            )
        });
        let state = Box::new(Self {
            app,
            command: win32::edit(hwnd, IDC_COMMAND, "", 0, 0, 1, 1, false, false),
            run: win32::button(hwnd, IDC_RUN, "Run", 0, 0, 1, 1),
            output: win32::edit(hwnd, IDC_OUTPUT, "", 0, 0, 1, 1, true, true),
            display: win32::static_control(hwnd, IDC_DISPLAY, "Calendar", 0, 0, 1, 1),
            active_button: IDC_TODAY,
            view: Command::CalendarToday,
            buttons: [
                win32::button(hwnd, IDC_TODAY, "Today", 0, 0, 1, 1),
                win32::button(hwnd, IDC_WEEK, "Week", 0, 0, 1, 1),
                win32::button(hwnd, IDC_MONTH, "Month", 0, 0, 1, 1),
                win32::button(hwnd, IDC_ADD, "Add event", 0, 0, 1, 1),
                win32::button(hwnd, IDC_IMPORT, "Import ICS", 0, 0, 1, 1),
                win32::button(hwnd, IDC_EXPORT, "Export ICS", 0, 0, 1, 1),
            ],
            day_buttons,
            weekday_labels,
            grid: None,
            selected_date: today,
            today,
            brushes: Brushes::new(),
            font,
            display_font,
            notice,
            last_output: String::new(),
        });
        if state.command.is_null()
            || state.run.is_null()
            || state.output.is_null()
            || state.display.is_null()
            || state.buttons.iter().any(|button| button.is_null())
            || state.day_buttons.iter().any(|button| button.is_null())
            || state.weekday_labels.iter().any(|label| label.is_null())
        {
            return Err("could not create Calendar controls".into());
        }
        for control in std::iter::once(state.command)
            .chain(std::iter::once(state.run))
            .chain(std::iter::once(state.output))
            .chain(state.buttons)
            .chain(state.day_buttons.iter().copied())
            .chain(state.weekday_labels)
        {
            win32::set_font(control, state.font);
        }
        win32::set_font(state.display, state.display_font);
        let mut state = state;
        state.refresh_output(hwnd);
        Ok(state)
    }

    fn run_line(&mut self, hwnd: foundation::HWND, line: &str) {
        let command = match crate::interpret(line) {
            Ok(command) => command,
            Err(error) => {
                self.notice = error;
                self.refresh_output(hwnd);
                return;
            }
        };
        let active = match &command {
            Command::CalendarToday => Some(IDC_TODAY),
            Command::CalendarWeek(_) => Some(IDC_WEEK),
            Command::CalendarMonth(_, _) => Some(IDC_MONTH),
            _ => None,
        };
        if let Some(id) = active {
            match current_context() {
                Ok((_, _, today)) => {
                    self.today = today;
                    self.selected_date = selected_date(&command, today);
                }
                Err(error) => {
                    self.notice = error;
                    self.refresh_output(hwnd);
                    return;
                }
            }
            self.view = command.clone();
            self.active_button = id;
        }
        let now = daily_core::time::system_now();
        let result = match self.app.as_mut() {
            Some(app) => crate::execute(app, command, now),
            None => Err(self.notice.clone()),
        };
        match result {
            Ok(response) => {
                if active.is_some() {
                    self.notice.clear();
                } else {
                    self.notice = response.lines.join("\n");
                }
                win32::set_text(self.command, "");
            }
            Err(error) => self.notice = error,
        }
        self.refresh_output(hwnd);
    }

    fn edit_template(&mut self, hwnd: foundation::HWND, text: &str, notice: &str) {
        win32::set_text(self.command, text);
        self.notice = notice.into();
        win32::focus(self.command);
        self.refresh_output(hwnd);
    }

    fn select_day(&mut self, hwnd: foundation::HWND, index: usize) {
        let Some(date) = self
            .grid
            .as_ref()
            .and_then(|grid| grid.cells.get(index))
            .map(|cell| cell.date)
        else {
            return;
        };
        self.selected_date = date;
        self.notice.clear();
        self.refresh_output(hwnd);
    }

    fn refresh_output(&mut self, hwnd: foundation::HWND) {
        let (now, timezone, today) = match current_context() {
            Ok(context) => context,
            Err(error) => {
                self.notice = error;
                win32::set_text(self.output, &self.notice);
                return;
            }
        };
        if self.today != today {
            self.today = today;
            if matches!(self.view, Command::CalendarToday) {
                self.selected_date = today;
            }
        }
        let mut lines = Vec::new();
        if !self.notice.is_empty() {
            lines.push(self.notice.clone());
            lines.push(String::new());
        }
        let mut next_grid = None;
        if let Some(app) = self.app.as_mut() {
            match app.tick_calendar(now, timezone) {
                Ok(reminders) if !reminders.is_empty() => {
                    self.notice = reminders.join("\n");
                    lines.push(self.notice.clone());
                }
                Ok(_) => {}
                Err(error) => lines.push(error.to_string()),
            }
            match crate::execute(app, self.view.clone(), now) {
                Ok(_) => {
                    let result = build_grid(app.calendar(), &self.view, timezone, today)
                        .map_err(|error| error.to_string());
                    match result {
                        Ok(grid) => next_grid = Some(grid),
                        Err(error) => lines.push(error),
                    }
                }
                Err(error) => lines.push(error),
            }
        }
        if let Some(grid) = next_grid {
            self.grid = Some(grid);
            self.ensure_selection();
            self.update_day_buttons();
            self.update_display();
            layout(hwnd, self);
        }
        if let Some(cell) = self
            .grid
            .as_ref()
            .and_then(|grid| grid.cell(self.selected_date))
        {
            lines.push(format!("{}:", cell.date));
            if cell.events.is_empty() {
                lines.push("No events".into());
            } else {
                let timezone = self
                    .grid
                    .as_ref()
                    .map(|grid| grid.timezone)
                    .unwrap_or(timezone);
                for occurrence in &cell.events {
                    lines.push(format!(
                        "{} | {} | {}",
                        occurrence.when(timezone),
                        occurrence.event.summary,
                        occurrence.event.uid
                    ));
                }
            }
        }
        let output = lines.join("\n");
        if output != self.last_output {
            win32::set_text(self.output, &output);
            self.last_output = output;
        }
        win32::invalidate_tree(hwnd);
    }

    fn ensure_selection(&mut self) {
        let Some(grid) = self.grid.as_ref() else {
            return;
        };
        if grid.cell(self.selected_date).is_some() {
            return;
        }
        self.selected_date = if grid.cell(self.today).is_some() {
            self.today
        } else {
            grid.anchor
        };
    }

    fn update_day_buttons(&self) {
        let Some(grid) = self.grid.as_ref() else {
            return;
        };
        for (index, button) in self.day_buttons.iter().enumerate() {
            if let Some(cell) = grid.cells.get(index) {
                let count = cell.events.len();
                win32::set_text(
                    *button,
                    &format!(
                        "{} — {} event{}",
                        cell.date,
                        count,
                        if count == 1 { "" } else { "s" }
                    ),
                );
                unsafe {
                    ui::ShowWindow(*button, ui::SW_SHOW);
                }
            } else {
                unsafe {
                    ui::ShowWindow(*button, ui::SW_HIDE);
                }
            }
        }
    }

    fn update_display(&self) {
        let Some(grid) = self.grid.as_ref() else {
            return;
        };
        let label = match grid.kind {
            CalendarGridKind::Month => format!("Calendar · {}", grid.anchor.format("%B %Y")),
            CalendarGridKind::Week => {
                let end = grid
                    .cells
                    .last()
                    .map(|cell| cell.date)
                    .unwrap_or(grid.anchor);
                format!("Calendar · {} — {}", grid.anchor, end)
            }
        };
        win32::set_text(self.display, &label);
    }
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            gdi::DeleteObject(self.font);
            gdi::DeleteObject(self.display_font);
        }
    }
}

fn current_context() -> Result<(ClockNow, Tz, NaiveDate), String> {
    let now = daily_core::time::system_now();
    let timezone = daily_core::time::system_zone()
        .unwrap_or_else(|_| "UTC".parse().expect("UTC is a valid IANA zone"));
    let today = datetime_from_ms(now.unix_ms)
        .map_err(|error| error.to_string())?
        .with_timezone(&timezone)
        .date_naive();
    Ok((now, timezone, today))
}

fn selected_date(command: &Command, today: NaiveDate) -> NaiveDate {
    match command {
        Command::CalendarToday => today,
        Command::CalendarWeek(date) => *date,
        Command::CalendarMonth(year, month) => {
            if today.year() == *year && today.month() == *month {
                today
            } else {
                NaiveDate::from_ymd_opt(*year, *month, 1).unwrap_or(today)
            }
        }
        _ => today,
    }
}

fn build_grid(
    calendar: &Calendar,
    view: &Command,
    timezone: Tz,
    today: NaiveDate,
) -> Result<CalendarGrid, daily_core::calendar::CalendarError> {
    match view {
        Command::CalendarToday => CalendarGrid::week(calendar, today, timezone, today),
        Command::CalendarWeek(date) => CalendarGrid::week(calendar, *date, timezone, today),
        Command::CalendarMonth(year, month) => {
            CalendarGrid::month(calendar, *year, *month, timezone, today)
        }
        _ => CalendarGrid::week(calendar, today, timezone, today),
    }
}

pub fn run() -> Result<(), String> {
    let class = AppClass::register(
        "LyfeOS.Calendar.Window",
        IconKind::Calendar,
        Some(window_proc),
    )?;
    let hwnd = class.create("Calendar", 780, 860, null())?;
    unsafe {
        // The first tick fills the window at once; later ones follow the minute.
        ui::SetTimer(hwnd, TIMER_ID, 1, None);
    }
    win32::message_loop()
}

fn dated_command(month: bool) -> Result<String, String> {
    let (_, _, date) = current_context()?;
    if month {
        Ok(format!("calendar month {}", date.format("%Y-%m")))
    } else {
        Ok(format!("calendar week {date}"))
    }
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
    let width = (client.right - client.left).max(scale(640));
    let content = width - 2 * padding;
    let display_height = scale(56);
    let command_height = scale(40);
    let button_height = scale(40);
    let column = (content - 6 * gap) / 7;
    unsafe {
        ui::MoveWindow(state.display, padding, padding, content, display_height, 1);
        let command_y = padding + display_height + gap;
        let run_width = scale(96);
        ui::MoveWindow(
            state.command,
            padding,
            command_y,
            content - run_width - gap,
            command_height,
            1,
        );
        ui::MoveWindow(
            state.run,
            padding + content - run_width,
            command_y,
            run_width,
            command_height,
            1,
        );
    }
    let quick_y = padding + display_height + gap + command_height + gap;
    let quick_width = (content - 2 * gap) / 3;
    for (index, button) in state.buttons.iter().enumerate() {
        let row = index / 3;
        let column_index = index % 3;
        unsafe {
            ui::MoveWindow(
                *button,
                padding + column_index as i32 * (quick_width + gap),
                quick_y + row as i32 * (button_height + gap),
                quick_width,
                button_height,
                1,
            );
        }
    }
    let weekday_y = quick_y + 2 * (button_height + gap);
    let weekday_height = scale(24);
    for (index, label) in state.weekday_labels.iter().enumerate() {
        unsafe {
            ui::MoveWindow(
                *label,
                padding + index as i32 * (column + gap),
                weekday_y,
                column,
                weekday_height,
                1,
            );
        }
    }
    let grid_y = weekday_y + weekday_height + gap;
    let output_height = scale(132);
    let output_y = client.bottom - padding - output_height;
    unsafe {
        ui::MoveWindow(state.output, padding, output_y, content, output_height, 1);
    }
    let rows = match state.grid.as_ref().map(|grid| grid.kind) {
        Some(CalendarGridKind::Week) => 1,
        _ => 6,
    };
    let available = output_y - grid_y - gap;
    let cell_height = ((available - (rows - 1) * gap) / rows).clamp(scale(48), scale(96));
    for (index, button) in state.day_buttons.iter().enumerate() {
        let row = index / 7;
        let column_index = index % 7;
        unsafe {
            ui::MoveWindow(
                *button,
                padding + column_index as i32 * (column + gap),
                grid_y + row as i32 * (cell_height + gap),
                column,
                cell_height,
                1,
            );
        }
    }
}

fn draw_day(item: &controls::DRAWITEMSTRUCT, state: &State, cell: &CalendarGridCell, dpi: u32) {
    let theme = state.brushes.theme();
    let metrics = Metrics::standard();
    let dpi = dpi.max(96);
    let scale = |value| Metrics::scale(value, dpi);
    let rectangle = item.rcItem;
    let selected = cell.date == state.selected_date;
    let pressed = item.itemState & controls::ODS_SELECTED != 0;
    let focused = item.itemState & controls::ODS_FOCUS != 0;
    let (face, text, edge) = if cell.is_today {
        (theme.accent_fill, theme.accent_text, theme.accent_fill)
    } else {
        (
            if pressed || !cell.in_month {
                theme.surface
            } else {
                theme.surface_raised
            },
            if !cell.in_month {
                theme.text_muted
            } else if selected {
                theme.accent
            } else {
                theme.text
            },
            if selected { theme.accent } else { theme.border },
        )
    };
    win32::fill_rect(item.hDC, &rectangle, theme.background);
    let radius = scale(metrics.radius);
    unsafe {
        let brush = gdi::CreateSolidBrush(colorref(face));
        let pen = gdi::CreatePen(
            gdi::PS_SOLID,
            if selected {
                scale(2).max(2)
            } else {
                scale(1).max(1)
            },
            colorref(edge),
        );
        let old_brush = gdi::SelectObject(item.hDC, brush);
        let old_pen = gdi::SelectObject(item.hDC, pen);
        gdi::RoundRect(
            item.hDC,
            rectangle.left,
            rectangle.top,
            rectangle.right,
            rectangle.bottom,
            radius,
            radius,
        );
        gdi::SelectObject(item.hDC, old_pen);
        gdi::SelectObject(item.hDC, old_brush);
        gdi::DeleteObject(pen);
        gdi::DeleteObject(brush);
    }

    let label = win32::wide(&cell.date.day().to_string());
    let length = label.len() as i32 - 1;
    let mut measure = foundation::RECT::default();
    unsafe {
        gdi::DrawTextW(
            item.hDC,
            label.as_ptr(),
            length,
            &mut measure,
            gdi::DT_SINGLELINE | gdi::DT_CALCRECT,
        );
    }
    let mut content = rectangle;
    content.bottom -= scale(if cell.events.is_empty() { 4 } else { 14 });
    let mut text_rect = content;
    let mut format = gdi::DT_CENTER | gdi::DT_VCENTER | gdi::DT_SINGLELINE | gdi::DT_END_ELLIPSIS;
    if selected {
        let layout = shiori_layout(
            UiRect {
                left: content.left,
                top: content.top,
                right: content.right,
                bottom: content.bottom,
            },
            measure.right - measure.left,
            measure.bottom - measure.top,
            dpi,
        );
        if let Some(ribbon) = layout.ribbon {
            let rose = TokenSet::embedded()
                .palette_color("rose")
                .unwrap_or(theme.accent);
            win32::fill_rect(
                item.hDC,
                &foundation::RECT {
                    left: ribbon.left,
                    top: ribbon.top,
                    right: ribbon.right,
                    bottom: ribbon.bottom,
                },
                rose,
            );
            format = gdi::DT_LEFT | gdi::DT_VCENTER | gdi::DT_SINGLELINE | gdi::DT_END_ELLIPSIS;
        }
        text_rect = foundation::RECT {
            left: layout.text.left,
            top: layout.text.top,
            right: layout.text.right,
            bottom: layout.text.bottom,
        };
    }
    unsafe {
        gdi::SetBkMode(item.hDC, gdi::TRANSPARENT as i32);
        gdi::SetTextColor(item.hDC, colorref(text));
        gdi::DrawTextW(item.hDC, label.as_ptr(), length, &mut text_rect, format);
    }

    let dots = cell.events.len().min(3);
    if dots > 0 {
        let diameter = scale(4).max(4);
        let dot_gap = scale(4).max(4);
        let total = dots as i32 * diameter + (dots as i32 - 1) * dot_gap;
        let mut x = rectangle.left + (rectangle.right - rectangle.left - total) / 2;
        let y = rectangle.bottom - scale(9);
        let color = if cell.is_today {
            theme.accent_text
        } else if cell.in_month {
            theme.accent
        } else {
            theme.text_muted
        };
        for _ in 0..dots {
            unsafe {
                let brush = gdi::CreateSolidBrush(colorref(color));
                let pen = gdi::CreatePen(gdi::PS_SOLID, 1, colorref(color));
                let old_brush = gdi::SelectObject(item.hDC, brush);
                let old_pen = gdi::SelectObject(item.hDC, pen);
                gdi::Ellipse(item.hDC, x, y, x + diameter, y + diameter);
                gdi::SelectObject(item.hDC, old_pen);
                gdi::SelectObject(item.hDC, old_brush);
                gdi::DeleteObject(pen);
                gdi::DeleteObject(brush);
            }
            x += diameter + dot_gap;
        }
    }

    if focused {
        let width = scale(metrics.focus_width.max(2)).max(2);
        unsafe {
            let pen = gdi::CreatePen(gdi::PS_SOLID, width, colorref(theme.focus_ring));
            let old_pen = gdi::SelectObject(item.hDC, pen);
            let old_brush = gdi::SelectObject(item.hDC, gdi::GetStockObject(gdi::NULL_BRUSH));
            let inset = width / 2;
            gdi::RoundRect(
                item.hDC,
                rectangle.left + inset,
                rectangle.top + inset,
                rectangle.right - inset + 1,
                rectangle.bottom - inset + 1,
                radius,
                radius,
            );
            gdi::SelectObject(item.hDC, old_brush);
            gdi::SelectObject(item.hDC, old_pen);
            gdi::DeleteObject(pen);
        }
    }
}

/// Fires just after each minute starts, so reminders are on time.
unsafe fn start_minute_timer(hwnd: foundation::HWND) {
    let into_minute = (daily_core::time::system_now().unix_ms % 60_000) as u32;
    ui::SetTimer(hwnd, TIMER_ID, 60_050 - into_minute, None);
}

unsafe fn state_of<'a>(hwnd: foundation::HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State).as_mut()
}

unsafe extern "system" fn window_proc(
    hwnd: foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        ui::WM_NCCREATE => match State::create(hwnd) {
            Ok(state) => {
                ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
                1
            }
            Err(error) => {
                win32::show_error(hwnd, &error);
                0
            }
        },
        ui::WM_SIZE => {
            if let Some(state) = state_of(hwnd) {
                layout(hwnd, state);
            }
            0
        }
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            let dpi = hidpi::GetDpiForWindow(hwnd).max(96);
            info.ptMinTrackSize.x = Metrics::scale(680, dpi);
            info.ptMinTrackSize.y = Metrics::scale(800, dpi);
            0
        }
        ui::WM_TIMER => {
            start_minute_timer(hwnd);
            if let Some(state) = state_of(hwnd) {
                state.refresh_output(hwnd);
            }
            0
        }
        ui::WM_COMMAND => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let id = (wparam & 0xffff) as i32;
            if (IDC_DAY_BASE..IDC_DAY_BASE + DAY_BUTTON_COUNT as i32).contains(&id) {
                state.select_day(hwnd, (id - IDC_DAY_BASE) as usize);
                return 0;
            }
            match id {
                // Enter in the text box arrives as IDOK.
                IDC_RUN | ui::IDOK => {
                    let line = win32::window_text(state.command);
                    state.run_line(hwnd, &line);
                }
                IDC_TODAY => state.run_line(hwnd, "calendar today"),
                IDC_WEEK => match dated_command(false) {
                    Ok(command) => state.run_line(hwnd, &command),
                    Err(error) => state.notice = error,
                },
                IDC_MONTH => match dated_command(true) {
                    Ok(command) => state.run_line(hwnd, &command),
                    Err(error) => state.notice = error,
                },
                IDC_ADD => state.edit_template(
                    hwnd,
                    "",
                    "Type the event, then press Enter. For example: dentist Tuesday 3pm, or Mum's birthday 3 May every year. Without a time it lasts all day.",
                ),
                IDC_IMPORT => state.edit_template(
                    hwnd,
                    "calendar import C:\\path\\events.ics",
                    "Edit the path, then press Enter.",
                ),
                IDC_EXPORT => state.edit_template(
                    hwnd,
                    "calendar export C:\\path\\events.ics",
                    "Edit the path, then press Enter.",
                ),
                _ => {}
            }
            0
        }
        ui::WM_DRAWITEM => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            let item = &*(lparam as *const controls::DRAWITEMSTRUCT);
            let id = item.CtlID as i32;
            if (IDC_DAY_BASE..IDC_DAY_BASE + DAY_BUTTON_COUNT as i32).contains(&id) {
                let index = (id - IDC_DAY_BASE) as usize;
                if let Some(cell) = state.grid.as_ref().and_then(|grid| grid.cells.get(index)) {
                    draw_day(item, state, cell, hidpi::GetDpiForWindow(hwnd));
                }
            } else {
                win32::draw_button(
                    item,
                    &state.brushes,
                    hidpi::GetDpiForWindow(hwnd),
                    id == IDC_RUN || id == state.active_button,
                    false,
                );
            }
            1
        }
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORSTATIC => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            win32::static_colors(&state.brushes, wparam as gdi::HDC, true, false) as isize
        }
        ui::WM_ERASEBKGND => {
            let Some(state) = state_of(hwnd) else {
                return 0;
            };
            win32::erase_background(hwnd, wparam as gdi::HDC, &state.brushes) as isize
        }
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => {
            if let Some(state) = state_of(hwnd) {
                state.brushes.refresh();
                win32::invalidate_tree(hwnd);
            }
            0
        }
        ui::WM_DESTROY => {
            ui::KillTimer(hwnd, TIMER_ID);
            ui::PostQuitMessage(0);
            0
        }
        ui::WM_NCDESTROY => {
            let pointer = ui::SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut State;
            if !pointer.is_null() {
                drop(Box::from_raw(pointer));
            }
            ui::DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
