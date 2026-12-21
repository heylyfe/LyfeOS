use crate::calculator::{self, Category, Mode};
use crate::clock::{Clock, ClockError, ClockNow, FiredKind, TimerStatus};
use crate::notes::{Note, Notes, NotesError};
use crate::time::{self, TimeError};
use notifications_core::{DeliveryBackend, Notifier};
use std::fmt;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Config {
    pub data_dir: PathBuf,
    pub notes_root: PathBuf,
}

impl Config {
    pub fn for_user() -> Self {
        #[cfg(windows)]
        {
            let app_data = std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let profile = std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            Self {
                data_dir: app_data.join("LyfeOS").join("Daily"),
                notes_root: profile
                    .join("Documents")
                    .join("LyfeOS Notes")
                    .join("Sticky Notes"),
            }
        }
        #[cfg(not(windows))]
        {
            let data_home = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
                })
                .unwrap_or_else(|| PathBuf::from("."));
            Self {
                data_dir: data_home.join("lyfeos").join("daily"),
                notes_root: data_home
                    .join("lyfeos")
                    .join("LyfeOS Notes")
                    .join("Sticky Notes"),
            }
        }
    }

    pub fn clock_path(&self) -> PathBuf {
        self.data_dir.join("clock.json")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Calculate {
        mode: Mode,
        expression: String,
    },
    Convert {
        category: Category,
        value: String,
        from: String,
        to: String,
    },
    TimerStart {
        label: String,
        duration_ms: u64,
    },
    TimerPause(u64),
    TimerResume(u64),
    TimerCancel(u64),
    StopwatchStart,
    StopwatchPause,
    StopwatchReset,
    AlarmAdd {
        label: String,
        when: String,
    },
    AlarmCancel(u64),
    Tick,
    Status,
    NotesList,
    NoteNew {
        title: String,
    },
    NoteOpen {
        path: String,
    },
    NoteSave {
        path: String,
    },
    NoteDelete {
        path: String,
    },
    Help,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub lines: Vec<String>,
    pub editor: Option<Note>,
}

impl Response {
    fn lines(lines: Vec<String>) -> Self {
        Self {
            lines,
            editor: None,
        }
    }

    fn one(line: impl Into<String>) -> Self {
        Self::lines(vec![line.into()])
    }
}

#[derive(Debug)]
pub struct DailyError(pub String);

impl fmt::Display for DailyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DailyError {}

impl From<calculator::CalculatorError> for DailyError {
    fn from(error: calculator::CalculatorError) -> Self {
        Self(error.to_string())
    }
}

impl From<ClockError> for DailyError {
    fn from(error: ClockError) -> Self {
        Self(error.to_string())
    }
}

impl From<NotesError> for DailyError {
    fn from(error: NotesError) -> Self {
        Self(error.to_string())
    }
}

impl From<TimeError> for DailyError {
    fn from(error: TimeError) -> Self {
        Self(error.to_string())
    }
}

impl From<String> for DailyError {
    fn from(error: String) -> Self {
        Self(error)
    }
}

pub struct Daily<B: DeliveryBackend> {
    config: Config,
    clock: Clock,
    notes: Notes,
    notifier: Notifier<B>,
}

impl<B: DeliveryBackend> Daily<B> {
    pub fn load(config: Config, notifier: Notifier<B>) -> Result<Self, DailyError> {
        let clock = Clock::load(&config.clock_path())?;
        let notes = Notes::new(config.notes_root.clone());
        Ok(Self {
            config,
            clock,
            notes,
            notifier,
        })
    }

    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    pub fn notes(&self) -> &Notes {
        &self.notes
    }

    pub fn notifier(&self) -> &Notifier<B> {
        &self.notifier
    }

    pub fn execute(
        &mut self,
        command: Command,
        note_text: &str,
        now: ClockNow,
    ) -> Result<Response, DailyError> {
        match command {
            Command::Calculate { mode, expression } => {
                Ok(Response::one(calculator::evaluate_text(&expression, mode)?))
            }
            Command::Convert {
                category,
                value,
                from,
                to,
            } => Ok(Response::one(calculator::convert_text(
                category, &value, &from, &to,
            )?)),
            Command::TimerStart { label, duration_ms } => {
                let id = self.update_clock(|clock| clock.start_timer(&label, duration_ms, now))?;
                Ok(Response::one(format!("timer {id} started")))
            }
            Command::TimerPause(id) => {
                self.update_clock(|clock| clock.pause_timer(id, now))?;
                Ok(Response::one(format!("timer {id} paused")))
            }
            Command::TimerResume(id) => {
                self.update_clock(|clock| clock.resume_timer(id, now))?;
                Ok(Response::one(format!("timer {id} resumed")))
            }
            Command::TimerCancel(id) => {
                self.update_clock(|clock| clock.cancel_timer(id))?;
                Ok(Response::one(format!("timer {id} cancelled")))
            }
            Command::StopwatchStart => {
                self.update_clock(|clock| clock.start_stopwatch(now))?;
                Ok(Response::one("stopwatch started"))
            }
            Command::StopwatchPause => {
                self.update_clock(|clock| clock.pause_stopwatch(now))?;
                Ok(Response::one(format!(
                    "stopwatch paused at {}",
                    format_duration(self.clock.stopwatch().elapsed(now.unix_ms))
                )))
            }
            Command::StopwatchReset => {
                self.update_clock(|clock| {
                    clock.reset_stopwatch();
                    Ok(())
                })?;
                Ok(Response::one("stopwatch reset"))
            }
            Command::AlarmAdd { label, when } => {
                let at_unix_ms = time::parse_when(&when)?;
                let id = self.update_clock(|clock| clock.add_alarm(&label, at_unix_ms, now))?;
                Ok(Response::one(format!("alarm {id} set for {when}")))
            }
            Command::AlarmCancel(id) => {
                self.update_clock(|clock| clock.cancel_alarm(id))?;
                Ok(Response::one(format!("alarm {id} cancelled")))
            }
            Command::Tick => {
                let mut next = self.clock.clone();
                let report = next.tick(now, &mut self.notifier)?;
                if !report.fired.is_empty() {
                    next.save(&self.config.clock_path())?;
                }
                self.clock = next;
                let mut lines = report
                    .fired
                    .iter()
                    .map(|fired| {
                        format!(
                            "{} {} {}: {}",
                            match fired.kind {
                                FiredKind::Timer => "timer",
                                FiredKind::Alarm => "alarm",
                            },
                            fired.id,
                            "finished",
                            fired.label
                        )
                    })
                    .collect::<Vec<_>>();
                lines.extend(
                    report
                        .retry
                        .into_iter()
                        .map(|label| format!("notification failed; will retry: {label}")),
                );
                Ok(Response::lines(lines))
            }
            Command::Status => Ok(Response::lines(self.status(now))),
            Command::NotesList => {
                let notes = self.notes.list()?;
                Ok(Response::lines(if notes.is_empty() {
                    vec!["no sticky notes".into()]
                } else {
                    notes
                        .iter()
                        .map(|note| format!("{} — {}", note.path, note.title))
                        .collect()
                }))
            }
            Command::NoteNew { title } => {
                let note = self.notes.create(&title, note_text)?;
                Ok(Response {
                    lines: vec![format!("created {}", note.path)],
                    editor: Some(note),
                })
            }
            Command::NoteOpen { path } => {
                let note = self.notes.open(&path)?;
                Ok(Response {
                    lines: vec![format!("opened {} — {}", note.path, note.title)],
                    editor: Some(note),
                })
            }
            Command::NoteSave { path } => {
                let note = self.notes.save(&path, note_text)?;
                Ok(Response {
                    lines: vec![format!("saved {}", note.path)],
                    editor: Some(note),
                })
            }
            Command::NoteDelete { path } => {
                let trash = self.notes.delete(&path)?;
                Ok(Response::one(format!(
                    "moved {path} to {}",
                    trash.display()
                )))
            }
            Command::Help => Ok(Response::lines(help_lines())),
        }
    }

    fn update_clock<R>(
        &mut self,
        update: impl FnOnce(&mut Clock) -> Result<R, ClockError>,
    ) -> Result<R, DailyError> {
        let mut next = self.clock.clone();
        let result = update(&mut next)?;
        next.save(&self.config.clock_path())?;
        self.clock = next;
        Ok(result)
    }

    fn status(&self, now: ClockNow) -> Vec<String> {
        let mut lines = Vec::new();
        if self.clock.timers().is_empty() {
            lines.push("no timers".into());
        } else {
            for timer in self.clock.timers() {
                lines.push(format!(
                    "timer {} {}: {} remaining — {}",
                    timer.id,
                    match timer.status {
                        TimerStatus::Running => "running",
                        TimerStatus::Paused => "paused",
                        TimerStatus::Completed => "completed",
                    },
                    format_duration(timer.remaining(now.unix_ms)),
                    timer.label
                ));
            }
        }
        if self.clock.alarms().is_empty() {
            lines.push("no alarms".into());
        } else {
            for alarm in self.clock.alarms() {
                lines.push(format!(
                    "alarm {} @{} {}: {}",
                    alarm.id,
                    alarm.at_unix_ms,
                    if alarm.fired { "fired" } else { "pending" },
                    alarm.label
                ));
            }
        }
        lines.push(format!(
            "stopwatch {}: {}",
            if self.clock.stopwatch().running() {
                "running"
            } else {
                "paused"
            },
            format_duration(self.clock.stopwatch().elapsed(now.unix_ms))
        ));
        lines
    }
}

pub fn parse_command(line: &str) -> Result<Command, DailyError> {
    let line = line.trim();
    if line.is_empty() {
        return Err(DailyError("empty command; type help".into()));
    }
    let (name, rest) = line
        .split_once(char::is_whitespace)
        .map(|(name, rest)| (name, rest.trim()))
        .unwrap_or((line, ""));
    let fail = || DailyError(format!("invalid {name} command; type help"));
    match name.to_ascii_lowercase().as_str() {
        "calc" | "calculate" => Ok(Command::Calculate {
            mode: Mode::Standard,
            expression: required(rest, fail)?.to_owned(),
        }),
        "sci" | "scientific" => Ok(Command::Calculate {
            mode: Mode::Scientific,
            expression: required(rest, fail)?.to_owned(),
        }),
        "convert" => {
            let parts = rest.split_whitespace().collect::<Vec<_>>();
            if parts.len() != 4 {
                return Err(fail());
            }
            Ok(Command::Convert {
                category: Category::parse(parts[0]).ok_or_else(|| {
                    DailyError(
                        "category must be length, mass, temperature, time, data, speed or volume"
                            .into(),
                    )
                })?,
                value: parts[1].to_owned(),
                from: parts[2].to_owned(),
                to: parts[3].to_owned(),
            })
        }
        "timer" => parse_timer(rest).ok_or_else(fail),
        "stopwatch" => match rest {
            "start" => Ok(Command::StopwatchStart),
            "pause" => Ok(Command::StopwatchPause),
            "reset" => Ok(Command::StopwatchReset),
            _ => Err(fail()),
        },
        "alarm" => parse_alarm(rest).ok_or_else(fail),
        "tick" if rest.is_empty() => Ok(Command::Tick),
        "status" if rest.is_empty() => Ok(Command::Status),
        "note" | "notes" => parse_note(rest).ok_or_else(fail),
        "help" if rest.is_empty() => Ok(Command::Help),
        _ => Err(fail()),
    }
}

fn required(value: &str, fail: impl FnOnce() -> DailyError) -> Result<&str, DailyError> {
    if value.is_empty() {
        Err(fail())
    } else {
        Ok(value)
    }
}

fn parse_timer(rest: &str) -> Option<Command> {
    let (action, tail) = rest
        .split_once(char::is_whitespace)
        .map(|(action, tail)| (action, tail.trim()))
        .unwrap_or((rest, ""));
    match action {
        "pause" | "resume" | "cancel" => {
            let id = parse_id(tail)?;
            match action {
                "pause" => Some(Command::TimerPause(id)),
                "resume" => Some(Command::TimerResume(id)),
                _ => Some(Command::TimerCancel(id)),
            }
        }
        "start" => {
            let (duration, label) = tail
                .split_once(char::is_whitespace)
                .map(|(duration, label)| (duration, label.trim()))
                .unwrap_or((tail, "timer"));
            Some(Command::TimerStart {
                label: label.to_owned(),
                duration_ms: parse_duration(duration)?,
            })
        }
        _ => {
            let (duration, label) = rest
                .split_once(char::is_whitespace)
                .map(|(duration, label)| (duration, label.trim()))
                .unwrap_or((rest, "timer"));
            Some(Command::TimerStart {
                label: label.to_owned(),
                duration_ms: parse_duration(duration)?,
            })
        }
    }
}

fn parse_alarm(rest: &str) -> Option<Command> {
    let (action, tail) = rest
        .split_once(char::is_whitespace)
        .map(|(action, tail)| (action, tail.trim()))
        .unwrap_or((rest, ""));
    if action == "cancel" {
        return Some(Command::AlarmCancel(parse_id(tail)?));
    }
    let (when, label) = if action == "add" {
        tail.split_once(char::is_whitespace)
            .map(|(when, label)| (when, label.trim()))
            .unwrap_or((tail, "alarm"))
    } else {
        rest.split_once(char::is_whitespace)
            .map(|(when, label)| (when, label.trim()))
            .unwrap_or((rest, "alarm"))
    };
    if when.is_empty() {
        return None;
    }
    Some(Command::AlarmAdd {
        label: label.to_owned(),
        when: when.to_owned(),
    })
}

fn parse_note(rest: &str) -> Option<Command> {
    if rest.is_empty() || rest == "list" {
        return Some(Command::NotesList);
    }
    let (action, value) = rest
        .split_once(char::is_whitespace)
        .map(|(action, value)| (action, value.trim()))
        .unwrap_or((rest, ""));
    if value.is_empty() {
        return None;
    }
    match action {
        "new" => Some(Command::NoteNew {
            title: value.to_owned(),
        }),
        "open" => Some(Command::NoteOpen {
            path: value.to_owned(),
        }),
        "save" => Some(Command::NoteSave {
            path: value.to_owned(),
        }),
        "delete" => Some(Command::NoteDelete {
            path: value.to_owned(),
        }),
        _ => None,
    }
}

fn parse_id(value: &str) -> Option<u64> {
    value.parse::<u64>().ok().filter(|id| *id != 0)
}

pub fn parse_duration(value: &str) -> Option<u64> {
    if value.is_empty() {
        return None;
    }
    if value.bytes().all(|byte| byte.is_ascii_digit()) {
        return value.parse::<u64>().ok()?.checked_mul(1000);
    }
    let bytes = value.as_bytes();
    let mut position = 0;
    let mut total = 0u64;
    while position < bytes.len() {
        let start = position;
        while position < bytes.len() && bytes[position].is_ascii_digit() {
            position += 1;
        }
        if start == position {
            return None;
        }
        let number = value[start..position].parse::<u64>().ok()?;
        let remaining = &value[position..];
        let (unit, multiplier) = [
            ("ms", 1u64),
            ("s", 1000),
            ("m", 60_000),
            ("h", 3_600_000),
            ("d", 86_400_000),
        ]
        .into_iter()
        .find(|(unit, _)| remaining.starts_with(unit))?;
        position += unit.len();
        total = total.checked_add(number.checked_mul(multiplier)?)?;
    }
    Some(total)
}

pub fn format_duration(milliseconds: u64) -> String {
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1000) % 60;
    let millis = milliseconds % 1000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

pub fn help_lines() -> Vec<String> {
    [
        "calc <expression> | sci <expression>",
        "convert <length|mass|temperature|time|data|speed|volume> <value> <from> <to>",
        "timer start <duration> [label] | timer pause|resume|cancel <id>",
        "stopwatch start|pause|reset | status | tick",
        "alarm add <YYYY-MM-DDTHH:MM[:SS]|@unix-ms> [label] | alarm cancel <id>",
        "note list | note new <title> | note open|save|delete <file.md>",
        "Durations: 500ms, 30s, 5m, 2h, 1d, 1h30m; a bare number is seconds.",
        "GUI: the Markdown editor feeds note new/save; CLI note save reads stdin. No currency conversion.",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}
