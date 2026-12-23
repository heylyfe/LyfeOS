use crate::apps;
use crate::speed::{macro_request, LocalState, Macro};
use crate::uia::{
    find_expected, normalize, parse_named_click, ScreenFingerprint, UiaCache, UiaMatch,
};
use crate::{check_lines_with_context, PlanContext, PlanDirective, Planner, PlannerCancellation};

pub struct SpeedPlanner {
    inner: Box<dyn Planner>,
    state: LocalState,
    cache: UiaCache,
    replay: Option<ReplayState>,
    apps: Vec<String>,
}

struct ReplayState {
    request: String,
    macro_value: Macro,
    next: usize,
    turn: usize,
    finished: bool,
}

impl SpeedPlanner {
    pub fn new(inner: Box<dyn Planner>, state: LocalState) -> Self {
        Self {
            inner,
            state,
            cache: UiaCache::default(),
            replay: None,
            apps: Vec::new(),
        }
    }

    /// The full plan in one reply: a local directive, else the inner planner.
    pub fn plan_directive(
        &mut self,
        task: &str,
        context: &PlanContext,
    ) -> Result<PlanDirective, String> {
        match self.local_directive(task, context)? {
            Some(directive) => Ok(directive),
            None => self
                .inner
                .plan_with_context(task, context)
                .map(PlanDirective::new),
        }
    }

    fn local(
        &mut self,
        task: &str,
        context: &PlanContext,
    ) -> Result<Option<PlanDirective>, String> {
        if self
            .replay
            .as_ref()
            .is_some_and(|replay| replay.request != task)
        {
            self.replay = None;
        }
        if macro_request(task).is_some() {
            return self.replay(task, context).map(Some);
        }
        self.replay = None;
        self.instant(task, context)
    }

    fn instant(
        &mut self,
        task: &str,
        context: &PlanContext,
    ) -> Result<Option<PlanDirective>, String> {
        let said = spoken(task);
        if let Some(line) = phrase_line(&said, context) {
            return directive(&line, &line, context).map(Some);
        }
        // "click X" is only a guess that X is a name, so a miss goes to the model.
        let (target, must_exist) = match said.as_str() {
            "open inbox" | "open my inbox" => ("Inbox".to_string(), true),
            said => match (after(said, SWITCH), after(said, CLICK)) {
                (Some(target), _) => (target.to_string(), true),
                (_, Some(target)) => (target.to_string(), false),
                _ => return self.open(said, context),
            },
        };
        let mut target = target;
        validate_target(&target)?;
        let mut found = self.cache.resolve(&target, context);
        if found == UiaMatch::Missing {
            if let Some(name) = closest_on_screen(&target, context) {
                found = self.cache.resolve(&name, context);
                target = name;
            }
        }
        let number = match found {
            UiaMatch::Unique(number) => number,
            _ if !must_exist => return Ok(None),
            UiaMatch::Ambiguous => {
                return Err(format!(
                    "instant command needs one enabled UIA match for {target:?}; no model call was made"
                ));
            }
            UiaMatch::Missing => {
                // "switch to Obsidian" when nothing on screen has that name.
                if let Some(opened) = self.open(&format!("open {target}"), context)? {
                    return Ok(Some(opened));
                }
                return Err(format!(
                    "instant command could not find {target:?} through UI Automation; no model call was made"
                ));
            }
        };
        let source = format!("click @{}", freefall_lines::commands::quote(&target));
        directive(&format!("press #{number}"), &source, context).map(Some)
    }

    /// "open X" for an installed app, a folder or a well-known website.
    fn open(&mut self, said: &str, context: &PlanContext) -> Result<Option<PlanDirective>, String> {
        let Some(name) = after(said, OPEN) else {
            return Ok(None);
        };
        let name = without_article(name);
        let mut target = apps::target(name, &self.apps);
        if target.is_none() || self.apps.is_empty() {
            // It may have been installed since the last look.
            self.apps = self.state.installed_apps();
            target = apps::target(name, &self.apps);
        }
        let Some(target) = target else {
            return Ok(None);
        };
        let line = format!("open {}", freefall_lines::commands::quote(&target));
        directive(&line, &line, context).map(Some)
    }

    fn replay(&mut self, request: &str, context: &PlanContext) -> Result<PlanDirective, String> {
        let continuing = self
            .replay
            .as_ref()
            .is_some_and(|replay| replay.request == request && context.turn > replay.turn);
        if !continuing {
            self.replay = None;
            let name = macro_request(request).unwrap_or("");
            let macro_value = self.state.macro_named(name)?;
            self.replay = Some(ReplayState {
                request: request.to_string(),
                macro_value,
                next: 0,
                turn: context.turn,
                finished: false,
            });
        }
        if self
            .replay
            .as_ref()
            .is_some_and(|replay| replay.finished && context.turn == replay.turn + 1)
        {
            self.replay = None;
            return Ok(PlanDirective::new(format!(
                "done {}",
                freefall_lines::commands::quote("macro finished")
            )));
        }
        let Some(mut replay) = self.replay.take() else {
            return Err("macro replay could not start".into());
        };
        if replay.finished {
            return Err("macro replay stopped because a fresh frame was not received".into());
        }
        if context.turn != replay.turn + 1 && !(replay.next == 0 && context.turn == replay.turn) {
            return Err("macro replay stopped because a fresh frame was not received".into());
        }
        let step_number = replay.next + 1;
        let step = replay.macro_value.steps[replay.next].clone();
        if ScreenFingerprint::capture(context) != step.screen {
            return Err(format!(
                "macro replay stopped at step {step_number}: the screen differs"
            ));
        }
        let (line, source) = match parse_named_click(&step.line)? {
            Some(target) => {
                let expected = step.target.as_ref().ok_or_else(|| {
                    format!("macro replay step {step_number} has no UIA expectation")
                })?;
                match find_expected(context.elements.as_ref(), &target, expected) {
                    UiaMatch::Unique(number) => (format!("press #{number}"), step.line.clone()),
                    UiaMatch::Ambiguous => {
                        return Err(format!(
                            "macro replay stopped at step {step_number}: the element is ambiguous"
                        ));
                    }
                    UiaMatch::Missing => {
                        return Err(format!(
                            "macro replay stopped at step {step_number}: the element is missing"
                        ));
                    }
                }
            }
            None => (step.line.clone(), step.line.clone()),
        };
        let checked = check_lines_with_context(&line, Some(context));
        if checked.len() != 1 {
            return Err(format!(
                "macro replay stopped at step {step_number}: the safety gate rejected the step"
            ));
        }
        let force_confirm = step.require_confirm
            || checked[0].verdict == "confirm"
            || context.mode == Some(crate::Mode::Drive);
        let directive = PlanDirective {
            lines: line,
            source_lines: Some(source),
            allow_vision: false,
            force_confirm,
            defer_turn: true,
        };
        replay.next += 1;
        replay.turn = context.turn;
        replay.finished = replay.next == replay.macro_value.steps.len();
        self.replay = Some(replay);
        Ok(directive)
    }
}

impl Planner for SpeedPlanner {
    fn plan(&mut self, task: &str) -> Result<String, String> {
        self.plan_directive(task, &PlanContext::default())
            .map(|directive| directive.lines)
    }

    fn plan_with_context(&mut self, task: &str, context: &PlanContext) -> Result<String, String> {
        self.plan_directive(task, context)
            .map(|directive| directive.lines)
    }

    fn local_directive(
        &mut self,
        task: &str,
        context: &PlanContext,
    ) -> Result<Option<PlanDirective>, String> {
        self.local(task, context)
    }

    fn finished(&mut self) {
        self.inner.finished();
    }

    /// Streams the inner planner. The session asks `local_directive` first.
    fn plan_stream_with_context(
        &mut self,
        task: &str,
        context: &PlanContext,
        cancel: &PlannerCancellation,
        on_chunk: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<String, String> {
        self.inner
            .plan_stream_with_context(task, context, cancel, on_chunk)
    }
}

/// One command and the end of the task, so nothing waits for a new screenshot
/// (there may be none: "copy that" changes nothing on screen).
fn directive(line: &str, source: &str, context: &PlanContext) -> Result<PlanDirective, String> {
    if check_lines_with_context(line, Some(context)).len() != 1 {
        return Err("instant command did not produce exactly one gate-checked line".into());
    }
    Ok(PlanDirective {
        lines: format!("{line}\ndone \"\""),
        source_lines: Some(format!("{source}\ndone \"\"")),
        allow_vision: false,
        force_confirm: false,
        defer_turn: false,
    })
}

/// Phrases that are one known command, so they skip the model. Every line still
/// passes the safety gate, which asks before the ones that close something.
/// The idea follows Echo's `src/freefall/instant.py` (MIT).
const PHRASES: &[(&str, &[&str])] = &[
    (
        "press ctrl+t",
        &[
            "new tab",
            "open a new tab",
            "open new tab",
            "nouvel onglet",
            "ouvre un nouvel onglet",
        ],
    ),
    (
        "press ctrl+w",
        &[
            "close tab",
            "close the tab",
            "close this tab",
            "ferme l'onglet",
            "ferme cet onglet",
        ],
    ),
    (
        "press ctrl+shift+t",
        &[
            "reopen tab",
            "reopen the tab",
            "reopen closed tab",
            "rouvre l'onglet",
        ],
    ),
    (
        "press ctrl+tab",
        &["next tab", "go to the next tab", "onglet suivant"],
    ),
    (
        "press ctrl+shift+tab",
        &[
            "previous tab",
            "go to the previous tab",
            "last tab",
            "onglet précédent",
        ],
    ),
    (
        "press ctrl+n",
        &["new window", "open a new window", "nouvelle fenêtre"],
    ),
    (
        "press alt+left",
        &[
            "go back",
            "back",
            "previous page",
            "retour",
            "reviens en arrière",
            "page précédente",
        ],
    ),
    (
        "press alt+right",
        &["go forward", "forward", "next page", "page suivante"],
    ),
    (
        "press f5",
        &[
            "refresh",
            "reload",
            "refresh the page",
            "reload the page",
            "actualise",
            "actualise la page",
            "recharge la page",
        ],
    ),
    (
        "press ctrl+l",
        &["address bar", "go to the address bar", "barre d'adresse"],
    ),
    (
        "press ctrl+f",
        &[
            "find",
            "find on this page",
            "search this page",
            "cherche dans la page",
        ],
    ),
    (
        "press ctrl+c",
        &[
            "copy",
            "copy that",
            "copy this",
            "copy it",
            "copie",
            "copie ça",
            "copier",
        ],
    ),
    (
        "press ctrl+x",
        &["cut", "cut that", "cut this", "coupe", "coupe ça", "couper"],
    ),
    (
        "press ctrl+v",
        &[
            "paste",
            "paste that",
            "paste it",
            "paste here",
            "colle",
            "colle ça",
            "coller",
        ],
    ),
    (
        "press ctrl+z",
        &["undo", "undo that", "annule ça", "annuler"],
    ),
    (
        "press ctrl+y",
        &["redo", "redo that", "rétablis", "rétablir"],
    ),
    (
        "press ctrl+a",
        &[
            "select all",
            "select everything",
            "sélectionne tout",
            "tout sélectionner",
        ],
    ),
    (
        "press ctrl+s",
        &[
            "save",
            "save this",
            "save it",
            "save the file",
            "enregistre",
            "sauvegarde",
        ],
    ),
    ("press ctrl+=", &["zoom in", "bigger", "zoome", "agrandis"]),
    (
        "press ctrl+-",
        &["zoom out", "smaller", "dézoome", "réduis le zoom"],
    ),
    (
        "press ctrl+0",
        &["reset zoom", "actual size", "normal size", "zoom normal"],
    ),
    (
        "press f11",
        &[
            "full screen",
            "fullscreen",
            "exit full screen",
            "plein écran",
        ],
    ),
    (
        "press ctrl+home",
        &[
            "go to the top",
            "scroll to the top",
            "top of the page",
            "tout en haut",
            "haut de la page",
        ],
    ),
    (
        "press ctrl+end",
        &[
            "go to the bottom",
            "scroll to the bottom",
            "bottom of the page",
            "tout en bas",
            "bas de la page",
        ],
    ),
    (
        "press volumeup",
        &[
            "volume up",
            "turn it up",
            "turn up the volume",
            "louder",
            "monte le son",
            "plus fort",
        ],
    ),
    (
        "press volumedown",
        &[
            "volume down",
            "turn it down",
            "turn down the volume",
            "quieter",
            "baisse le son",
            "moins fort",
        ],
    ),
    (
        "press mute",
        &[
            "mute",
            "unmute",
            "mute the sound",
            "coupe le son",
            "remets le son",
        ],
    ),
    (
        "press win+d",
        &[
            "show desktop",
            "show my desktop",
            "show the desktop",
            "affiche le bureau",
            "montre le bureau",
        ],
    ),
    (
        "press win+down",
        &[
            "minimize",
            "minimize this",
            "minimize the window",
            "minimise la fenêtre",
            "réduis la fenêtre",
        ],
    ),
    (
        "press win+up",
        &[
            "maximize",
            "maximize this",
            "maximize the window",
            "agrandis la fenêtre",
        ],
    ),
    (
        "press win+left",
        &["snap left", "move the window left", "fenêtre à gauche"],
    ),
    (
        "press win+right",
        &["snap right", "move the window right", "fenêtre à droite"],
    ),
    (
        "press alt+tab",
        &[
            "switch window",
            "switch windows",
            "previous window",
            "last window",
            "change de fenêtre",
        ],
    ),
    (
        "press win+tab",
        &[
            "show all windows",
            "show my windows",
            "task view",
            "montre toutes les fenêtres",
        ],
    ),
    (
        "press alt+f4",
        &[
            "close window",
            "close the window",
            "close this window",
            "close the app",
            "close this app",
            "ferme la fenêtre",
            "ferme l'application",
        ],
    ),
    (
        "press win",
        &[
            "start menu",
            "open the start menu",
            "open start",
            "menu démarrer",
            "ouvre le menu démarrer",
        ],
    ),
    (
        "press win+i",
        &[
            "windows settings",
            "open windows settings",
            "paramètres windows",
            "ouvre les paramètres windows",
        ],
    ),
    (
        "press win+n",
        &[
            "notifications",
            "show notifications",
            "open notifications",
            "montre les notifications",
        ],
    ),
    (
        "press win+shift+s",
        &[
            "screenshot",
            "take a screenshot",
            "capture d'écran",
            "fais une capture d'écran",
        ],
    ),
    (
        "press win+v",
        &[
            "clipboard history",
            "open clipboard history",
            "historique du presse-papiers",
        ],
    ),
    (
        "press win+.",
        &[
            "emoji",
            "emojis",
            "open the emoji panel",
            "ouvre les emojis",
        ],
    ),
    (
        "press escape",
        &[
            "escape",
            "press escape",
            "close the menu",
            "échap",
            "ferme le menu",
        ],
    ),
    ("press tab", &["next field", "champ suivant"]),
    ("press shift+tab", &["previous field", "champ précédent"]),
];
const SCROLL_DOWN: &[&str] = &[
    "scroll down",
    "scroll",
    "page down",
    "down a page",
    "descends",
    "défile vers le bas",
    "plus bas",
];
const SCROLL_UP: &[&str] = &[
    "scroll up",
    "page up",
    "up a page",
    "remonte",
    "défile vers le haut",
    "plus haut",
];
const SWITCH: &[&str] = &["switch to ", "passe à ", "va sur "];
const CLICK: &[&str] = &["click on ", "click ", "clique sur ", "appuie sur "];
const OPEN: &[&str] = &[
    "open up ",
    "open ",
    "launch ",
    "start ",
    "ouvre ",
    "lance ",
    "démarre ",
];
const ARTICLES: &[&str] = &[
    "the app ",
    "l'app ",
    "l'application ",
    "the ",
    "my ",
    "le ",
    "la ",
    "les ",
    "l'",
    "mon ",
    "ma ",
    "mes ",
];

/// What was said without its capitals, end mark and polite words.
fn spoken(task: &str) -> String {
    let mut said = normalize(task).replace('’', "'");
    let bare = |text: &str| {
        text.trim()
            .trim_matches([',', '.', '!', '?', '…'])
            .trim()
            .to_string()
    };
    said = bare(&said);
    for end in [" please", " s'il te plaît", " s'il vous plaît", " stp"] {
        if let Some(rest) = said.strip_suffix(end) {
            said = bare(rest);
        }
    }
    for start in ["please ", "can you ", "could you ", "peux-tu ", "tu peux "] {
        if let Some(rest) = said.strip_prefix(start) {
            said = bare(rest);
        }
    }
    said
}

fn after<'a>(said: &'a str, starts: &[&str]) -> Option<&'a str> {
    starts
        .iter()
        .find_map(|start| said.strip_prefix(start))
        .map(str::trim)
        .filter(|rest| !rest.is_empty())
}

fn without_article(name: &str) -> &str {
    let name = after(name, ARTICLES).unwrap_or(name);
    name.strip_suffix(" app").unwrap_or(name)
}

fn phrase_line(said: &str, context: &PlanContext) -> Option<String> {
    for (phrases, key, way) in [(SCROLL_DOWN, "pagedown", 1), (SCROLL_UP, "pageup", -1)] {
        if phrases.contains(&said) {
            // Most of a page, in the middle of the screen.
            return Some(match (context.frame_width, context.frame_height) {
                (Some(width), Some(height)) if width > 1 && height > 1 => format!(
                    "scroll {} {} 0 {}",
                    width / 2,
                    height / 2,
                    way * i64::from(height) * 3 / 4
                ),
                _ => format!("press {key}"),
            });
        }
    }
    PHRASES
        .iter()
        .find(|(_, phrases)| phrases.contains(&said))
        .map(|(line, _)| line.to_string())
}

/// True for words that are a command to Echo even without its name first.
pub fn is_command(text: &str) -> bool {
    let said = spoken(text);
    if phrase_line(&said, &PlanContext::default()).is_some() {
        return true;
    }
    // Paths, saved setups and "start ..." belong to JARVIS.
    after(&said, &["open ", "launch ", "ouvre ", "lance "]).is_some_and(|name| {
        !name.contains(['\\', '/', ':'])
            && !name.split(' ').any(|word| {
                ["setup", "project", "workspace", "projet", "espace", "macro"].contains(&word)
            })
    })
}

/// The name on screen that a misheard one stands for.
fn closest_on_screen(target: &str, context: &PlanContext) -> Option<String> {
    let table = context.elements.as_ref()?;
    let names = table.elements.iter().flat_map(|(_, element)| {
        ["title", "label", "placeholder"]
            .into_iter()
            .filter_map(|key| element.get(key).and_then(|name| name.as_str()))
    });
    apps::closest(target, names).map(str::to_string)
}

fn validate_target(target: &str) -> Result<(), String> {
    if target.is_empty()
        || target.trim() != target
        || target.chars().count() > 256
        || target.chars().any(|ch| ch.is_control())
    {
        return Err("instant UIA target must be printable text of at most 256 characters".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_phrase_is_one_valid_line_and_only_closing_asks() {
        let mut seen = std::collections::HashSet::new();
        for (line, phrases) in PHRASES {
            let checked = check_lines_with_context(line, None);
            assert_eq!(checked.len(), 1, "{line}");
            let asks = ["press ctrl+w", "press alt+f4"].contains(line);
            let expected = if asks { "confirm" } else { "allow" };
            assert_eq!(
                checked[0].verdict, expected,
                "{line}: {}",
                checked[0].reason
            );
            for phrase in *phrases {
                assert!(seen.insert(phrase), "{phrase:?} is listed twice");
                assert_eq!(spoken(phrase), *phrase, "{phrase:?} can never match");
            }
        }
    }

    #[test]
    fn polite_words_and_punctuation_do_not_matter() {
        for text in [
            "Copy that.",
            "Please copy that!",
            "Can you copy that, please?",
        ] {
            assert_eq!(spoken(text), "copy that", "{text}");
        }
        assert_eq!(spoken("Ferme l’onglet, s'il te plaît."), "ferme l'onglet");
    }

    #[test]
    fn commands_are_told_apart_from_talk_and_from_jarvis_requests() {
        for text in ["Scroll down.", "Open Spotify", "ouvre Obsidian", "Copie ça"] {
            assert!(is_command(text), "{text}");
        }
        for text in [
            "What time is it?",
            "open setup coding",
            "ouvre le projet lyfe",
            r"open C:\Users",
            "start echo",
        ] {
            assert!(!is_command(text), "{text}");
        }
    }
}
