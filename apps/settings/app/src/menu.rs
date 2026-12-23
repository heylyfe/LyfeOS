//! The rows of the menu that picks a model.

use crate::models::{has_address, Kind, Pick, Slot, Source};
use ai_cli::Model;

/// A long list shows this many until someone asks for all of them.
const FIRST: usize = 8;
/// And this many for each program while someone searches.
const FOUND: usize = 40;

/// How a source answered when it was asked for its models.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Ready,
    Asking,
    Missing,
    Failed(String),
}

pub struct Listed {
    pub source: Source,
    pub models: Vec<Model>,
    pub answer: Answer,
}

pub struct Menu {
    pub slot: Slot,
    pub now: Option<Pick>,
    pub listed: Vec<Listed>,
    pub starred: Vec<Pick>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// The heading of a program, and a word at its end.
    Head(Head),
    Model(Line),
    Note(String),
    /// Shows all models of the program with this key.
    More(String, usize),
    Remove(Source),
    Add,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub name: String,
    /// The program whose logo it has.
    pub of: Option<Pick>,
    pub end: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// `None` is the choice that is no model.
    pub pick: Option<Pick>,
    pub name: String,
    /// The program, on a row that is not under its heading.
    pub from: String,
    pub default: bool,
    pub now: bool,
    /// `None` where a star makes no sense.
    pub star: Option<bool>,
}

impl Row {
    /// What Narrator reads.
    pub fn words(&self) -> String {
        match self {
            Self::Head(head) => head.name.clone(),
            Self::Note(words) => words.clone(),
            Self::More(_, count) => format!("Show all {count} models"),
            Self::Remove(source) => format!("Remove {} from this list", source.name),
            Self::Add => "Add another CLI".into(),
            Self::Model(line) => {
                let mut words = line.name.clone();
                if !line.from.is_empty() {
                    words += &format!(", {}", line.from);
                }
                for (is, word) in [
                    (line.default, ", default"),
                    (line.now, ", in use"),
                    (line.star == Some(true), ", starred"),
                ] {
                    words += if is { word } else { "" };
                }
                words
            }
        }
    }

    pub fn can_press(&self) -> bool {
        !matches!(self, Self::Head(_) | Self::Note(_))
    }
}

impl Menu {
    fn line(&self, source: &Source, model: &Model, starred_part: bool) -> Line {
        let pick = source.pick(&model.id);
        Line {
            name: model.name.clone(),
            from: if starred_part {
                source.name.clone()
            } else {
                String::new()
            },
            default: model.default && !starred_part,
            now: self.now.as_ref() == Some(&pick),
            star: Some(self.starred.contains(&pick)),
            pick: Some(pick),
        }
    }

    /// `all_of` are the keys of programs whose long list is shown whole.
    pub fn rows(&self, query: &str, all_of: &[String]) -> Vec<Row> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let fits = |text: String| {
            let text = text.to_lowercase();
            words.iter().all(|word| text.contains(word))
        };
        let searching = !words.is_empty();
        let mut rows = Vec::new();
        if !searching {
            let (_, name) = self.slot.none();
            rows.push(Row::Model(Line {
                pick: None,
                name: name.into(),
                from: String::new(),
                default: false,
                now: self.now.is_none(),
                star: None,
            }));
            self.starred_rows(&mut rows);
        }
        let mut local = false;
        for listed in &self.listed {
            let source = &listed.source;
            if has_address(&source.engine) {
                if !fits(source.name.clone()) {
                    continue;
                }
                let on_pc = source.kind == Kind::Local;
                if !on_pc || !std::mem::replace(&mut local, true) {
                    rows.push(Row::Head(Head {
                        name: if on_pc { "On this PC" } else { &*source.name }.into(),
                        of: (!on_pc).then(|| source.pick("")),
                        end: String::new(),
                    }));
                }
                let name = if on_pc {
                    &*source.name
                } else {
                    "Type its address and model"
                };
                rows.push(Row::Model(Line {
                    pick: Some(source.pick("")),
                    name: name.into(),
                    from: String::new(),
                    default: false,
                    now: self.now.as_ref().is_some_and(|n| n.engine == source.engine),
                    star: None,
                }));
                continue;
            }
            self.program_rows(listed, searching, all_of, &fits, &mut rows);
        }
        if searching && rows.is_empty() {
            rows.push(Row::Note("No model has these words.".into()));
        }
        rows.push(Row::Add);
        rows
    }

    fn starred_rows(&self, rows: &mut Vec<Row>) {
        let found = self.starred.iter().filter_map(|pick| {
            let listed = self.listed.iter().find(|listed| {
                (&listed.source.engine, &listed.source.address) == (&pick.engine, &pick.address)
            })?;
            let model = listed.models.iter().find(|model| model.id == pick.model)?;
            Some(Row::Model(self.line(&listed.source, model, true)))
        });
        let found: Vec<Row> = found.collect();
        if !found.is_empty() {
            rows.push(Row::Head(Head {
                name: "Starred".into(),
                of: None,
                end: String::new(),
            }));
            rows.extend(found);
        }
    }

    fn program_rows(
        &self,
        listed: &Listed,
        searching: bool,
        all_of: &[String],
        fits: &dyn Fn(String) -> bool,
        rows: &mut Vec<Row>,
    ) {
        let source = &listed.source;
        let missing = listed.answer == Answer::Missing;
        let models: Vec<&Model> = listed
            .models
            .iter()
            .filter(|_| !missing)
            .filter(|model| fits(format!("{} {} {}", source.name, model.name, model.id)))
            .collect();
        if searching && models.is_empty() {
            return;
        }
        rows.push(Row::Head(Head {
            name: source.name.clone(),
            of: Some(source.pick("")),
            end: match (&listed.answer, source.kind) {
                (Answer::Asking, _) => "Looking for models",
                (Answer::Missing, _) => "Not on this PC",
                (_, Kind::Key) => "With an API key",
                _ => "",
            }
            .into(),
        }));
        let most = match searching {
            true => FOUND,
            false if all_of.contains(&source.key()) => usize::MAX,
            // Not for the sake of two more rows.
            false if models.len() <= FIRST + 2 => usize::MAX,
            false => FIRST,
        };
        // The one in use and the default stay in sight.
        let first =
            |model: &&&Model| model.default || self.now.as_ref() == Some(&source.pick(&model.id));
        let mut order: Vec<&&Model> = models.iter().filter(first).collect();
        if most < models.len() {
            order.extend(models.iter().filter(|model| !first(model)));
        } else {
            order = models.iter().collect();
        }
        let shown = order.iter().take(most);
        rows.extend(shown.map(|model| Row::Model(self.line(source, model, false))));
        if most < models.len() {
            rows.push(Row::More(source.key(), models.len()));
        }
        if let Answer::Failed(why) = &listed.answer {
            rows.push(Row::Note(format!("It did not answer: {why}")));
        } else if models.is_empty() && listed.answer == Answer::Ready {
            // It works, but has nothing to choose.
            let model = Model {
                id: String::new(),
                name: "Its own model".into(),
                default: false,
            };
            rows.push(Row::Model(self.line(source, &model, false)));
        }
        if source.kind == Kind::Added && !searching {
            rows.push(Row::Remove(source.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(name: &str, engine: &str, address: &str, kind: Kind) -> Source {
        Source {
            name: name.into(),
            engine: engine.into(),
            address: address.into(),
            kind,
        }
    }

    fn model(id: &str, default: bool) -> Model {
        Model {
            id: id.into(),
            name: id.to_uppercase(),
            default,
        }
    }

    fn menu() -> Menu {
        let many = (0..30).map(|n| model(&format!("m{n}"), n == 20)).collect();
        let tool = source("Tool", "cli", "tool acp", Kind::Added);
        let claude = source("Claude Code", "claude code", "", Kind::Program);
        let codex = source("Codex", "codex", "", Kind::Program);
        let listed = |source, models, answer| Listed {
            source,
            models,
            answer,
        };
        Menu {
            slot: Slot::Bigger,
            now: Some(tool.pick("m25")),
            starred: vec![claude.pick("opus"), claude.pick("gone")],
            listed: vec![
                listed(claude, vec![model("opus", true)], Answer::Ready),
                listed(codex, vec![model("luna", false)], Answer::Missing),
                listed(tool, many, Answer::Ready),
                listed(
                    source("Unsloth", "unsloth", "", Kind::Local),
                    vec![],
                    Answer::Ready,
                ),
            ],
        }
    }

    fn words(rows: &[Row]) -> Vec<String> {
        rows.iter().map(Row::words).collect()
    }

    #[test]
    fn stars_come_first_and_a_long_list_is_cut_short() {
        let rows = menu().rows("", &[]);
        let expected = "Off|Starred|OPUS, Claude Code, starred|Claude Code|OPUS, default, starred\
            |Codex|Tool|M20, default|M25, in use|M0|M1|M2|M3|M4|M5|Show all 30 models\
            |Remove Tool from this list|On this PC|Unsloth|Add another CLI";
        assert_eq!(words(&rows).join("|"), expected);
        let all = menu().rows("", &["cli tool acp".into()]);
        assert_eq!(all.len(), rows.len() + 30 - FIRST - 1);
    }

    #[test]
    fn a_search_looks_at_programs_and_models() {
        let search = |query: &str| words(&menu().rows(query, &[])).join("|");
        assert_eq!(
            search("tool m2 5"),
            "Tool|M25, in use|Add another CLI",
            "every word has to fit"
        );
        assert_eq!(search("uns"), "On this PC|Unsloth|Add another CLI");
        assert_eq!(search("luna"), "No model has these words.|Add another CLI");
    }

    #[test]
    fn trouble_is_said_and_a_program_without_a_list_still_works() {
        let mut menu = menu();
        menu.listed.truncate(1);
        menu.listed[0].models.clear();
        menu.starred.clear();
        assert!(words(&menu.rows("", &[])).contains(&"Its own model".into()));
        menu.listed[0].answer = Answer::Failed("no".into());
        let rows = words(&menu.rows("", &[]));
        assert_eq!(rows[2], "It did not answer: no");
        assert!(!rows.contains(&"Its own model".into()));
    }
}
