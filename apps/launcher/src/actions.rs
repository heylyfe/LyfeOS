use crate::catalog::installed_apps;
use crate::{Item, ItemKind, LaunchTarget};
use daily_core::app::{parse_command, Command, Daily};
use daily_core::calculator::{evaluate_text, Mode};
use daily_core::clock::ClockNow;
use jarvis_core::{CancelToken, JarvisCore, TurnStatus};
use notifications_core::DeliveryBackend;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Activation {
    OpenPath(PathBuf),
    OpenDaily(PathBuf),
    Results(Vec<Item>),
    /// Text for the clipboard.
    Copy(String),
    /// Nothing left to show. `restore` gives the focus back to the previous window.
    Done {
        restore: bool,
    },
    None,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JarvisPending {
    pub id: String,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JarvisTurn {
    pub request_id: String,
    pub response: String,
    pub status: TurnStatus,
    pub pending: Option<JarvisPending>,
}

pub trait ActionBackend {
    fn start_timer(&mut self, label: &str, duration_ms: u64, now: ClockNow) -> Result<(), String>;
    fn create_note(&mut self, title: &str, text: &str, now: ClockNow) -> Result<String, String>;
    fn create_event(&mut self, text: &str, now: ClockNow) -> Result<String, String>;
    fn ask_jarvis(&mut self, prompt: &str) -> Result<JarvisTurn, String>;
    fn confirm_jarvis(&mut self, id: &str, approve: bool) -> Result<JarvisTurn, String>;
}

pub struct NoopActions;

impl ActionBackend for NoopActions {
    fn start_timer(
        &mut self,
        _label: &str,
        _duration_ms: u64,
        _now: ClockNow,
    ) -> Result<(), String> {
        Err("timer actions are not connected".to_string())
    }

    fn create_note(&mut self, _title: &str, _text: &str, _now: ClockNow) -> Result<String, String> {
        Err("note actions are not connected".to_string())
    }

    fn create_event(&mut self, _text: &str, _now: ClockNow) -> Result<String, String> {
        Err("calendar actions are not connected".to_string())
    }

    fn ask_jarvis(&mut self, _prompt: &str) -> Result<JarvisTurn, String> {
        Err("JARVIS actions are not connected".to_string())
    }

    fn confirm_jarvis(&mut self, _id: &str, _approve: bool) -> Result<JarvisTurn, String> {
        Err("JARVIS actions are not connected".to_string())
    }
}

pub struct CoreActions<B: DeliveryBackend> {
    daily: Daily<B>,
    jarvis: JarvisCore,
}

impl<B: DeliveryBackend> CoreActions<B> {
    pub fn new(daily: Daily<B>, jarvis: JarvisCore) -> Self {
        Self { daily, jarvis }
    }
}

impl<B: DeliveryBackend> ActionBackend for CoreActions<B> {
    fn start_timer(&mut self, label: &str, duration_ms: u64, now: ClockNow) -> Result<(), String> {
        daily_start_timer(&mut self.daily, label, duration_ms, now)
    }

    fn create_note(&mut self, title: &str, text: &str, now: ClockNow) -> Result<String, String> {
        daily_create_note(&mut self.daily, title, text, now)
    }

    fn create_event(&mut self, text: &str, now: ClockNow) -> Result<String, String> {
        daily_create_event(&mut self.daily, text, now)
    }

    fn ask_jarvis(&mut self, prompt: &str) -> Result<JarvisTurn, String> {
        jarvis_ask(&mut self.jarvis, prompt)
    }

    fn confirm_jarvis(&mut self, id: &str, approve: bool) -> Result<JarvisTurn, String> {
        jarvis_confirm(&mut self.jarvis, id, approve)
    }
}

pub fn daily_start_timer<B: DeliveryBackend>(
    daily: &mut Daily<B>,
    label: &str,
    duration_ms: u64,
    now: ClockNow,
) -> Result<(), String> {
    daily
        .execute(
            Command::TimerStart {
                label: label.to_string(),
                duration_ms,
            },
            "",
            now,
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn daily_create_note<B: DeliveryBackend>(
    daily: &mut Daily<B>,
    title: &str,
    text: &str,
    now: ClockNow,
) -> Result<String, String> {
    let response = daily
        .execute(
            Command::NoteNew {
                title: title.to_string(),
            },
            text,
            now,
        )
        .map_err(|error| error.to_string())?;
    Ok(response.lines.join("\n"))
}

pub fn daily_create_event<B: DeliveryBackend>(
    daily: &mut Daily<B>,
    text: &str,
    now: ClockNow,
) -> Result<String, String> {
    let command = Command::EventNew {
        text: text.to_string(),
    };
    let response = daily
        .execute(command, "", now)
        .map_err(|error| error.to_string())?;
    Ok(response.lines.join("\n"))
}

pub fn jarvis_ask(core: &mut JarvisCore, prompt: &str) -> Result<JarvisTurn, String> {
    core.handle_text(prompt, &CancelToken::new())
        .map(convert_turn)
        .map_err(|error| error.to_string())
}

pub fn jarvis_confirm(
    core: &mut JarvisCore,
    id: &str,
    approve: bool,
) -> Result<JarvisTurn, String> {
    if approve {
        core.confirm(id, &CancelToken::new())
    } else {
        core.deny(id)
    }
    .map(convert_turn)
    .map_err(|error| error.to_string())
}

fn convert_turn(turn: jarvis_core::TurnResult) -> JarvisTurn {
    let pending = turn.pending.map(|pending| JarvisPending {
        id: pending.id().to_string(),
        summary: pending.summary().to_string(),
    });
    JarvisTurn {
        request_id: turn.request_id,
        response: turn.response,
        status: turn.status,
        pending,
    }
}

pub fn quick_item(query: &str, install_root: &Path, pending_jarvis: Option<&str>) -> Option<Item> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    if let Some(id) = pending_jarvis {
        if matches!(query.to_ascii_lowercase().as_str(), "yes" | "oui") {
            return Some(confirm_item(id, true));
        }
        if matches!(query.to_ascii_lowercase().as_str(), "no" | "non") {
            return Some(confirm_item(id, false));
        }
    }
    if let Some(prompt) = strip_prefix_ascii(query, "ask jarvis:") {
        let prompt = prompt.trim();
        if !prompt.is_empty() {
            return Some(
                Item::inline(
                    "action:jarvis:ask",
                    format!("ask JARVIS: {prompt}"),
                    "JARVIS Core · Enter to ask; actions still require confirmation",
                    ItemKind::Jarvis,
                )
                .with_target(LaunchTarget::AskJarvis(prompt.to_string())),
            );
        }
    }
    if query.eq_ignore_ascii_case("shot") {
        return Some(screenshot_item(install_root));
    }
    if command_name(query).is_some_and(|name| name.eq_ignore_ascii_case("timer")) {
        if let Ok(Command::TimerStart { label, duration_ms }) = parse_command(query) {
            return Some(
                Item::inline(
                    format!("action:timer:{duration_ms}:{label}"),
                    format!("Start {query}"),
                    "Clock · Enter to save the timer and open Clock",
                    ItemKind::Timer,
                )
                .with_target(LaunchTarget::Timer { label, duration_ms }),
            );
        }
    }
    if let Some(text) = command_rest(query, "note") {
        if !text.is_empty() {
            let title = note_title(text);
            return Some(
                Item::inline(
                    "action:note:create",
                    "Create sticky note",
                    format!("Notes · {}", one_line(text, 180)),
                    ItemKind::Note,
                )
                .with_target(LaunchTarget::Note {
                    title,
                    text: text.to_string(),
                }),
            );
        }
    }
    calculator_item(query)
}

/// The event a sentence would add, and whether it is hardly a search.
pub fn event_item(query: &str) -> Option<(Item, bool)> {
    let explicit = command_rest(query.trim(), "event");
    let text = explicit.unwrap_or(query.trim());
    let event = daily_core::quick::parse_now(text)?;
    let item = Item::inline(
        "action:event:create",
        format!("Add “{}”", one_line(&event.summary, 120)),
        format!("Calendar · {} · Enter to add", event.when()),
        ItemKind::CalendarEvent,
    )
    .with_target(LaunchTarget::Event {
        text: text.to_string(),
    });
    Some((item, event.certain || explicit.is_some()))
}

fn screenshot_item(install_root: &Path) -> Item {
    if let Some(mut item) = installed_apps(install_root)
        .into_iter()
        .find(|item| item.id == "lyfeos:screenshot")
    {
        item.id = "action:screenshot".to_string();
        item.title = "Take a screenshot".to_string();
        item.subtitle = "Screenshot · Enter to start the host; no capture is automatic".to_string();
        item.kind = ItemKind::Screenshot;
        item.keywords = vec!["shot".to_string(), "screenshot".to_string()];
        return item;
    }
    Item::inline(
        "action:screenshot:unavailable",
        "Screenshot is not installed",
        "Install Screenshot through Setup, then try shot again",
        ItemKind::Screenshot,
    )
}

fn calculator_item(query: &str) -> Option<Item> {
    let explicit = command_name(query).filter(|name| {
        name.eq_ignore_ascii_case("calc")
            || name.eq_ignore_ascii_case("calculate")
            || name.eq_ignore_ascii_case("sci")
            || name.eq_ignore_ascii_case("scientific")
    });
    if explicit.is_some() {
        // Only the word so far: that is a search for Calculator.
        query.trim().split_once(char::is_whitespace)?;
        return match parse_command(query) {
            Ok(Command::Calculate { mode, expression }) => {
                calculator_result(&expression, mode, true)
            }
            Ok(_) => None,
            Err(error) => Some(calculator_error(error.to_string())),
        };
    }
    let looks_numeric = query.chars().any(|character| character.is_ascii_digit())
        && query
            .chars()
            .any(|character| matches!(character, '+' | '-' | '*' | '/' | '^' | '(' | ')'));
    if looks_numeric {
        return calculator_result(query, Mode::Standard, false);
    }
    let answer = daily_core::sheet::convert_line(query)?;
    Some(calculator_answer(query, Mode::Standard, answer))
}

fn calculator_result(expression: &str, mode: Mode, explicit: bool) -> Option<Item> {
    let answer = evaluate_text(expression, mode)
        // "3,5+2" is how half of Europe types 3.5+2.
        .or_else(|error| {
            if comma_may_group(expression) {
                return Err(error);
            }
            evaluate_text(&expression.replace(',', "."), mode).map_err(|_| error)
        });
    match answer {
        Ok(answer) => Some(calculator_answer(expression, mode, answer)),
        Err(error) if explicit => Some(calculator_error(error.to_string())),
        Err(_) => {
            if mode == Mode::Standard
                && (expression.contains('^')
                    || expression
                        .chars()
                        .any(|character| character.is_ascii_alphabetic()))
            {
                if let Ok(answer) = evaluate_text(expression, Mode::ScientificDegrees) {
                    return Some(calculator_answer(
                        expression,
                        Mode::ScientificDegrees,
                        answer,
                    ));
                }
            }
            None
        }
    }
}

/// `1,000` is a thousand to some people and one to others.
fn comma_may_group(expression: &str) -> bool {
    expression.split(',').skip(1).any(|after| {
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        digits == 3
    })
}

fn calculator_answer(expression: &str, mode: Mode, answer: String) -> Item {
    Item::inline(
        format!("action:calculator:{mode:?}:{expression}"),
        format!("= {answer}"),
        format!("{expression} · Calculator"),
        ItemKind::Calculator,
    )
}

fn calculator_error(error: String) -> Item {
    Item::inline(
        "action:calculator:error",
        "Calculator error",
        error,
        ItemKind::Calculator,
    )
}

pub fn jarvis_items(turn: JarvisTurn) -> Vec<Item> {
    let mut items = vec![Item::inline(
        format!("action:jarvis:response:{}", turn.request_id),
        format!("JARVIS: {}", one_line(&turn.response, 300)),
        format!("{:?}", turn.status),
        ItemKind::Jarvis,
    )];
    if let Some(pending) = turn.pending {
        items.push(confirm_item(&pending.id, true).with_keywords(vec![pending.summary.clone()]));
        items.push(confirm_item(&pending.id, false));
        items[1].subtitle = format!("{} · {}", pending.summary, pending.id);
        items[2].subtitle = format!("Deny without changes · {}", pending.id);
    }
    items
}

fn confirm_item(id: &str, approve: bool) -> Item {
    Item::inline(
        format!("action:jarvis:confirm:{id}:{approve}"),
        if approve {
            "Yes — confirm JARVIS action"
        } else {
            "No — deny JARVIS action"
        },
        id,
        ItemKind::Jarvis,
    )
    .with_target(LaunchTarget::JarvisConfirm {
        id: id.to_string(),
        approve,
    })
}

fn note_title(text: &str) -> String {
    let title = text
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .take(80)
        .collect::<String>();
    let title = title.trim();
    if title.is_empty() {
        "Launcher note".to_string()
    } else {
        title.to_string()
    }
}

fn one_line(text: &str, limit: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

fn command_name(text: &str) -> Option<&str> {
    text.split_whitespace().next()
}

fn command_rest<'a>(text: &'a str, command: &str) -> Option<&'a str> {
    let (name, rest) = text
        .split_once(char::is_whitespace)
        .map(|(name, rest)| (name, rest.trim()))
        .unwrap_or((text, ""));
    if name.eq_ignore_ascii_case(command) {
        Some(rest)
    } else {
        None
    }
}

fn strip_prefix_ascii<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    if text.get(..prefix.len())?.eq_ignore_ascii_case(prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}
