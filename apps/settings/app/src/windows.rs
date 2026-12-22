use design_tokens::ui::win32::panel::{self, Event, Field, Panel, Spec, View};
use design_tokens::ui::win32::IconKind;
use settings::{
    ApplyReport, PerUserConfigBackend, SettingRule, SettingSchema, SettingValue, SettingsError,
};
use settings_app::{
    describe, next_value, open_store, parse, schemas, search, show, Found, Page, Store,
};
use std::path::PathBuf;

static SPEC: Spec = Spec {
    class: "LyfeOS.Settings.Window",
    title: "Settings",
    icon: IconKind::Settings,
    size: (680, 560),
    intro: "Finds LyfeOS settings and the pages of Windows Settings.",
    fields: &[
        Field {
            label: "Search",
            secret: false,
        },
        Field {
            label: "Value",
            secret: false,
        },
    ],
    list: "Settings",
    buttons: &["Save", "Use default", "What changed", "Undo last"],
    single: true,
};
const SEARCH: usize = 0;
const VALUE: usize = 1;
const MAIN: usize = 0;
const DEFAULT: usize = 1;
const CHANGES: usize = 2;
const UNDO: usize = 3;

#[derive(Clone)]
enum Row {
    Setting(SettingSchema),
    Page(&'static Page),
    Change(u64),
}

struct Window {
    config: PathBuf,
    schemas: Vec<SettingSchema>,
    rows: Vec<Row>,
    changes: bool,
}

pub fn run() -> Result<(), String> {
    let window = Window {
        config: PerUserConfigBackend::default_path().map_err(|error| error.to_string())?,
        schemas: schemas(),
        rows: Vec::new(),
        changes: false,
    };
    panel::run(&SPEC, Box::new(window))
}

impl Panel for Window {
    fn event(&mut self, view: &View, event: Event) {
        match event {
            Event::Start => self.refresh(view, None),
            Event::Typed(SEARCH) => {
                self.changes = false;
                self.refresh(view, None);
            }
            // Enter never switches a setting that a search happened to put first.
            Event::Submit(SEARCH) => match self.chosen(view) {
                Some(Row::Page(page)) => open(view, page),
                Some(_) => view.focus_field(VALUE),
                None => {}
            },
            Event::Open(_) => self.quick(view),
            Event::Selected => self.selected(view),
            Event::Button(MAIN) | Event::Submit(VALUE) => self.main(view),
            Event::Button(DEFAULT) => {
                if let Some(Row::Setting(schema)) = self.chosen(view) {
                    self.change(view, |store| {
                        store.reset_to_default(schema.key(), Default::default())
                    });
                }
            }
            Event::Button(CHANGES) => {
                self.changes = !self.changes;
                self.refresh(view, None);
            }
            Event::Button(UNDO) => self.undo(view),
            _ => {}
        }
    }
}

impl Window {
    fn chosen(&self, view: &View) -> Option<Row> {
        self.rows.get(view.selected()?).cloned()
    }

    /// Reads everything again: another app may have saved a setting meanwhile.
    fn refresh(&mut self, view: &View, select: Option<usize>) {
        let mut store = match open_store(&self.config) {
            Ok(store) => store,
            Err(error) => {
                view.set_rows([]);
                self.rows.clear();
                self.selected(view);
                return view.say(&format!("Could not read the settings: {error}"));
            }
        };
        let noticed = store.record_outside_changes();
        let mut texts: Vec<(String, String)> = Vec::new();
        self.rows.clear();
        if self.changes {
            for change in store.open_changes() {
                let from = short(&change.key, &change.previous_value);
                let to = short(&change.key, &change.actual_value);
                texts.push((
                    describe(&change.key).name,
                    format!("{} → {}", or_empty(&from), or_empty(&to)),
                ));
                self.rows.push(Row::Change(change.id));
            }
        } else {
            for found in search(&view.field(SEARCH), &self.schemas) {
                match found {
                    Found::Setting(schema) => {
                        let value = match store.get(schema.key()) {
                            Ok(value) => short(schema.key(), &value),
                            Err(_) => "unreadable, use default".to_owned(),
                        };
                        texts.push((describe(schema.key()).name, value));
                        self.rows.push(Row::Setting(schema.clone()));
                    }
                    Found::Page(page) => {
                        texts.push((page.name.to_owned(), "Windows Settings".to_owned()));
                        self.rows.push(Row::Page(page));
                    }
                }
            }
        }
        view.set_rows(texts.iter().map(|(a, b)| (a.as_str(), b.as_str())));
        if !self.rows.is_empty() {
            view.select(select.unwrap_or(0).min(self.rows.len() - 1));
        }
        view.set_button(
            CHANGES,
            if self.changes {
                "All settings"
            } else {
                "What changed"
            },
        );
        view.set_button(UNDO, if self.changes { "Undo" } else { "Undo last" });
        view.enable(UNDO, store.open_changes().next().is_some());
        self.selected(view);
        if let Err(error) = noticed {
            view.say(&format!("The list of changes was not saved: {error}"));
        } else if self.rows.is_empty() {
            view.say(if self.changes {
                "Nothing has changed."
            } else {
                "Nothing found."
            });
        }
    }

    fn selected(&mut self, view: &View) {
        let row = self.chosen(view);
        view.set_field(VALUE, "");
        view.enable(DEFAULT, matches!(row, Some(Row::Setting(_))));
        view.enable(MAIN, matches!(row, Some(Row::Setting(_) | Row::Page(_))));
        view.say("");
        match row {
            Some(Row::Page(_)) => view.set_button(MAIN, "Open page"),
            Some(Row::Setting(schema)) => {
                view.set_button(MAIN, "Save");
                let value = open_store(&self.config)
                    .and_then(|mut store| store.get(schema.key()).map_err(|e| e.to_string()));
                match value {
                    Ok(value) => view.set_field(VALUE, &show(schema.key(), &value)),
                    Err(error) => return view.say(&error),
                }
                match schema.rule() {
                    SettingRule::Boolean => view.say("Double-click to switch it on or off."),
                    SettingRule::Choice { options } => view.say(&format!(
                        "One of: {}. Double-click for the next.",
                        options.join(", ")
                    )),
                    SettingRule::StringList { .. } => view.say("Put ; between items."),
                    _ => {}
                }
            }
            _ => view.set_button(MAIN, "Save"),
        }
    }

    fn main(&mut self, view: &View) {
        match self.chosen(view) {
            Some(Row::Page(page)) => open(view, page),
            Some(Row::Setting(schema)) => match parse(&schema, &view.field(VALUE)) {
                Ok(value) => self.change(view, |store| {
                    store.set(schema.key(), value, Default::default())
                }),
                Err(hint) => view.say(&hint),
            },
            _ => {}
        }
    }

    /// A double click, or Enter on a row.
    fn quick(&mut self, view: &View) {
        match self.chosen(view) {
            Some(Row::Page(page)) => open(view, page),
            Some(Row::Change(_)) => self.undo(view),
            Some(Row::Setting(schema)) => {
                let next = open_store(&self.config)
                    .ok()
                    .and_then(|mut store| store.get(schema.key()).ok())
                    .and_then(|value| next_value(&schema, &value));
                match next {
                    Some(value) => self.change(view, |store| {
                        store.set(schema.key(), value, Default::default())
                    }),
                    None => view.focus_field(VALUE),
                }
            }
            None => {}
        }
    }

    fn undo(&mut self, view: &View) {
        let chosen = match self.chosen(view) {
            Some(Row::Change(id)) => Some(id),
            _ => None,
        };
        self.change(view, |store| {
            let last = store.open_changes().next().map(|change| change.id);
            store.undo(chosen.or(last).unwrap_or(0), Default::default())
        });
    }

    fn change(
        &mut self,
        view: &View,
        work: impl FnOnce(&mut Store) -> Result<ApplyReport, SettingsError>,
    ) {
        let result = open_store(&self.config)
            .and_then(|mut store| work(&mut store).map_err(|error| error.to_string()));
        self.refresh(view, view.selected());
        view.say(&match result {
            Err(error) => format!("Nothing changed: {error}"),
            Ok(report) if report.is_success() => {
                let value = show(&report.key, &report.actual_value);
                format!(
                    "{} is now {}. An open app may need a restart to notice.",
                    describe(&report.key).name,
                    or_empty(&value)
                )
            }
            Ok(report) => report.to_string(),
        });
    }
}

/// A value that leaves room for the name beside it.
fn short(key: &str, value: &SettingValue) -> String {
    if let SettingValue::StringList(items) = value {
        return format!("{} items", items.len());
    }
    let text = show(key, value);
    match text.char_indices().nth(32) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

fn or_empty(value: &str) -> &str {
    if value.is_empty() {
        "empty"
    } else {
        value
    }
}

fn open(view: &View, page: &Page) {
    let opened = std::process::Command::new("explorer.exe")
        .arg(format!("ms-settings:{}", page.address))
        .spawn();
    view.say(&match opened {
        Ok(_) => format!("Opening {} in Windows Settings", page.name),
        Err(error) => format!("Could not open Windows Settings: {error}"),
    });
}
