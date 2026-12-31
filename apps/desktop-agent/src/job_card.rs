//! Short card for a long Echo job: what it clicked and typed, and whether the
//! last action can be undone.

use crate::undo::{self, LastAction};
use freefall_lines::commands::{element_name, quote};
use freefall_lines::elements::element_role;
use freefall_lines::Command;
use jarvis_pill::{CardKind, SendCard};
use serde_json::Value;
use std::time::Duration;

/// A job must have been acting at least this long to get a card.
pub const LONG_JOB: Duration = Duration::from_secs(30);
const MAX_LINES: usize = 4;
const MAX_CHARS: usize = 88;

/// The card for a finished job, or None when it was short or did nothing.
pub fn card(id: u64, elapsed: Duration, done: &[Command]) -> Option<SendCard> {
    if elapsed < LONG_JOB {
        return None;
    }
    let actions: Vec<String> = done.iter().filter_map(describe).collect();
    if actions.is_empty() {
        return None;
    }
    let (undo, foot) = match undo::last_action(done) {
        LastAction::Undoable { message, .. } => (true, message),
        LastAction::Cannot { why } => (false, format!("The last action cannot be undone: {why}.")),
        LastAction::Nothing => (false, String::new()),
    };
    Some(SendCard {
        kind: CardKind::Finished { undo },
        id,
        text: few_lines(actions).join("\n"),
        foot,
        ..SendCard::default()
    })
}

fn element_label(command: &Command) -> Option<String> {
    let element = command.args.get("element")?;
    Some(quote(&element_name(element)))
}

fn describe(command: &Command) -> Option<String> {
    let verb = command.verb.as_str();
    let line = match verb {
        "type" => {
            let text = command.args.get("text").and_then(Value::as_str).unwrap_or("");
            format!("Typed {}", quote(text))
        }
        "el_type" => {
            let text = command.args.get("text").and_then(Value::as_str).unwrap_or("");
            match element_label(command) {
                Some(name) => format!("Typed {} into {}", quote(text), name),
                None => format!("Typed {}", quote(text)),
            }
        }
        "click" | "el_click" | "double_click" | "right_click" | "el_press" => {
            match element_label(command) {
                Some(name) => {
                    let role = command
                        .args
                        .get("element")
                        .and_then(|element| element.as_object())
                        .map(element_role)
                        .unwrap_or_default();
                    if verb == "el_press" && matches!(role.as_str(), "checkbox" | "switch") {
                        format!("Changed setting {}", name)
                    } else {
                        format!("Clicked {}", name)
                    }
                }
                None => {
                    let text = command.args.get("text").and_then(Value::as_str);
                    match text {
                        Some(text) if !text.trim().is_empty() => format!("Clicked {}", quote(text)),
                        _ => "Clicked on the screen".to_string(),
                    }
                }
            }
        }
        "open" => {
            let name = command.args.get("text").and_then(Value::as_str).unwrap_or("something");
            format!("Opened {}", quote(name))
        }
        "press" => {
            let keys: Vec<&str> = command
                .args
                .get("keys")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if keys.is_empty() {
                format!("Pressed {}", command.raw.trim_start_matches("press "))
            } else {
                format!("Pressed {}", keys.join("+"))
            }
        }
        "drag" | "el_drag" => "Dragged on the screen".to_string(),
        "scroll" => "Scrolled".to_string(),
        "move" | "wait" | "inspect" | "el_focus" | "point_at" | "el_point" => return None,
        verb if freefall_lines::draw::is_draw_verb(verb) => return None,
        _ => command.raw.trim().to_string(),
    };
    Some(clip(&line))
}

fn clip(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= MAX_CHARS {
        return clean;
    }
    let mut short: String = clean.chars().take(MAX_CHARS.saturating_sub(1)).collect();
    short.push('…');
    short
}

fn few_lines(actions: Vec<String>) -> Vec<String> {
    if actions.len() <= MAX_LINES {
        return actions;
    }
    let earlier = actions.len() - (MAX_LINES - 1);
    let mut lines = vec![format!("{earlier} earlier actions")];
    lines.extend(actions.into_iter().skip(earlier));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use freefall_lines::{parse_line, Parsed};

    fn commands(lines: &[&str]) -> Vec<Command> {
        let parse = |line: &&str| match parse_line(line, Some(1280), Some(720), 0, None, true) {
            Some(Parsed::Command(command)) => command,
            other => panic!("{line}: {other:?}"),
        };
        lines.iter().map(parse).collect()
    }

    fn long(lines: &[&str]) -> Option<SendCard> {
        card(1, LONG_JOB, &commands(lines))
    }

    #[test]
    fn short_jobs_and_jobs_that_only_looked_have_no_card() {
        let done = commands(&["type \"hi\""]);
        assert_eq!(card(1, Duration::from_secs(29), &done), None);
        assert_eq!(long(&[]), None);
        assert_eq!(long(&["move 10 20", "wait 100"]), None);
    }

    #[test]
    fn a_long_job_lists_its_last_actions_and_offers_undo() {
        let card = long(&[
            "click 10 20",
            "type \"hello\"",
            "type \"world\"",
            "click 30 40",
            "type \"last\"",
        ])
        .unwrap();
        assert_eq!(card.kind, CardKind::Finished { undo: true });
        assert_eq!(
            card.text,
            "2 earlier actions\nTyped \"world\"\nClicked on the screen\nTyped \"last\""
        );
        assert!(card.foot.contains("typed text"), "{}", card.foot);
    }

    #[test]
    fn what_stays_done_has_no_undo_button_and_says_why() {
        for lines in [&["type \"hi\"", "open \"Notepad\""][..], &["click 10 20"]] {
            let card = long(lines).unwrap();
            assert_eq!(card.kind, CardKind::Finished { undo: false });
            assert!(card.foot.contains("cannot be undone"), "{}", card.foot);
        }
    }

    #[test]
    fn a_tick_box_and_a_drag_go_back() {
        let mut tick = commands(&["click 10 20"]).remove(0);
        tick.verb = "el_press".into();
        tick.args = serde_json::Map::new();
        let element = serde_json::json!({"role": "checkbox", "name": "Dark mode"});
        tick.args.insert("element".into(), element);
        let done = card(1, LONG_JOB, &[tick]).unwrap();
        assert_eq!(done.kind, CardKind::Finished { undo: true });
        assert!(done.text.starts_with("Changed setting"), "{}", done.text);
        assert!(done.foot.contains("setting"), "{}", done.foot);
        let done = long(&["drag 1 2 3 4"]).unwrap();
        assert_eq!(done.foot, "This moves it back.");
    }
}
