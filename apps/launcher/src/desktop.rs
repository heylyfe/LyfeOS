//! Open windows and app sounds: switch to a window by its name, or type what to do with it.

use crate::{fuzzy, Item, ItemKind, LaunchTarget, RankedItem};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenWindow {
    /// The window handle.
    pub id: isize,
    pub title: String,
    pub app: String,
}

/// One app that has sound, however many streams it plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundApp {
    pub app: String,
    pub muted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowAction {
    Switch,
    Minimize,
    Close,
}

pub trait Desktop {
    /// Front to back.
    fn windows(&mut self) -> Vec<OpenWindow>;
    fn sounds(&mut self) -> Result<Vec<SoundApp>, String>;
    fn act(&mut self, window: isize, action: WindowAction) -> Result<(), String>;
    fn mute(&mut self, app: &str, muted: bool) -> Result<(), String>;
}

enum Verb {
    Window(WindowAction),
    Mute(bool),
}

/// `close notepad` split into what to do and to what. English and French.
fn split_verb(query: &str) -> Option<(Verb, &str)> {
    let (word, rest) = query.trim().split_once(char::is_whitespace)?;
    let verb = match word.to_lowercase().as_str() {
        "mute" | "muet" => Verb::Mute(true),
        "unmute" => Verb::Mute(false),
        "close" | "fermer" => Verb::Window(WindowAction::Close),
        "minimize" | "minimise" | "réduire" => Verb::Window(WindowAction::Minimize),
        _ => return None,
    };
    let rest = rest.trim();
    (!rest.is_empty()).then_some((verb, rest))
}

/// Every word must appear as typed: a loose match could close the wrong window.
fn names(query: &str, texts: &[&str]) -> bool {
    let texts: Vec<String> = texts.iter().map(|text| text.to_lowercase()).collect();
    query
        .split_whitespace()
        .map(str::to_lowercase)
        .all(|word| texts.iter().any(|text| text.contains(&word)))
}

/// Rows for `mute discord` or `close notepad`, best first.
pub fn action_items(query: &str, desktop: &mut dyn Desktop) -> Vec<Item> {
    let Some((verb, name)) = split_verb(query) else {
        return Vec::new();
    };
    match verb {
        Verb::Window(action) => {
            let (word, hint) = match action {
                WindowAction::Close => ("Close", "it still asks about unsaved work"),
                _ => ("Minimize", "the window stays open"),
            };
            desktop
                .windows()
                .into_iter()
                .filter(|window| names(name, &[&window.title, &window.app]))
                .map(|window| {
                    window_item(&window, action, format!("{word} {}", window.title), hint)
                })
                .collect()
        }
        Verb::Mute(muted) => {
            let apps = match desktop.sounds() {
                Ok(apps) => apps,
                Err(error) => return vec![note("Sound is unavailable", error)],
            };
            let items: Vec<Item> = apps
                .into_iter()
                .filter(|sound| names(name, &[&sound.app]))
                .map(|sound| {
                    let word = if muted { "Mute" } else { "Unmute" };
                    let state = match (sound.muted, muted) {
                        (true, true) => "already muted",
                        (false, false) => "already on",
                        _ => "only this app changes",
                    };
                    Item::inline(
                        format!("action:sound:{muted}:{}", sound.app),
                        format!("{word} {}", sound.app),
                        state,
                        ItemKind::Sound,
                    )
                    .with_target(LaunchTarget::Mute {
                        app: sound.app,
                        muted,
                    })
                })
                .collect();
            if items.is_empty() {
                return vec![note(
                    &format!("No app called “{name}” has sound right now"),
                    "An app shows up here once it has played something".to_string(),
                )];
            }
            items
        }
    }
}

/// Open windows whose title or app matches, to switch to.
pub fn window_items(query: &str, desktop: &mut dyn Desktop) -> Vec<RankedItem> {
    desktop
        .windows()
        .into_iter()
        .filter(|window| names(query, &[&window.title, &window.app]))
        .filter_map(|window| {
            let item = window_item(
                &window,
                WindowAction::Switch,
                window.title.clone(),
                "Enter to switch to it",
            )
            .with_keywords(vec![window.app.clone()]);
            // Going back to what is open beats opening it again.
            let score = fuzzy::score_item(&item, query)?.saturating_add(60);
            Some(RankedItem::new(item, score))
        })
        .collect()
}

fn window_item(window: &OpenWindow, action: WindowAction, title: String, hint: &str) -> Item {
    Item::inline(
        format!("window:{action:?}:{}", window.id),
        title,
        format!("{} · {hint}", window.app),
        ItemKind::Window,
    )
    .with_target(LaunchTarget::Window {
        id: window.id,
        action,
    })
}

fn note(title: &str, detail: String) -> Item {
    Item::inline("action:sound:note", title, detail, ItemKind::Sound)
}
