use design_tokens::pets;
use design_tokens::ui::win32::panel::{self, End, Event, Field, Item, Mark, Panel, Spec, View};
use design_tokens::ui::win32::IconKind;
use settings::{
    find_cloud_model, ApplyReport, PerUserConfigBackend, SettingRule, SettingSchema, SettingValue,
    ECHO_BIG_MODEL, ECHO_MODEL, JARVIS_PILL_COMPANION, JARVIS_PILL_MY_PETS,
};
use settings_app::{
    adopt, describe, model_name, model_names, next_model, next_pet, next_value, open_store, parse,
    pet_name, pick_model, schemas, search, show, Found, Page, Store,
};
use std::path::PathBuf;

static SPEC: Spec = Spec {
    class: "LyfeOS.Settings.Window",
    title: "Settings",
    icon: IconKind::Settings,
    size: (640, 720),
    intro: "Every LyfeOS setting, and the pages of Windows Settings.",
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
            Event::Start => {
                view.set_form(VALUE, MAIN);
                self.refresh(view, None);
            }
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
        let mut items: Vec<Item> = Vec::new();
        self.rows.clear();
        if self.changes {
            for change in store.open_changes() {
                let from = short(&change.key, &change.previous_value);
                let to = short(&change.key, &change.actual_value);
                let from = format!("Was {}", or_empty(&from));
                items.push(item(
                    &describe(&change.key).name,
                    &from,
                    End::Text(or_empty(&to).into()),
                ));
                self.rows.push(Row::Change(change.id));
            }
        } else {
            for found in search(&view.field(SEARCH), &self.schemas) {
                match found {
                    Found::Setting(schema) => {
                        let model = model_name(&mut store, schema.key());
                        let value = match store.get(schema.key()) {
                            Ok(_) if model.is_some() => End::Text(model.unwrap_or_default()),
                            Ok(SettingValue::Bool(on)) => End::Switch(on),
                            Ok(value) => End::Text(short(schema.key(), &value)),
                            Err(_) => End::Text("unreadable, use default".into()),
                        };
                        let pet = match store.get(schema.key()) {
                            Ok(SettingValue::String(id))
                                if schema.key() == JARVIS_PILL_COMPANION =>
                            {
                                pets::find(&id)
                            }
                            _ => None,
                        };
                        let mut row = item(&describe(schema.key()).name, "", value);
                        if let Some(pet) = pet {
                            row.badge = Some(("sky", Mark::Pet(pet)));
                        }
                        items.push(row);
                        self.rows.push(Row::Setting(schema.clone()));
                    }
                    Found::Page(page) => {
                        items.push(Item {
                            title: page.name.into(),
                            detail: "Windows Settings".into(),
                            badge: Some(("lilac", Mark::Text("W".into()))),
                            end: End::Text("Open".into()),
                        });
                        self.rows.push(Row::Page(page));
                    }
                }
            }
        }
        let (title, hint) = if self.changes {
            (
                "Nothing has changed",
                "Every setting is as LyfeOS came with it.",
            )
        } else {
            (
                "Nothing found",
                "Try another word, such as sound or clipboard.",
            )
        };
        view.set_empty(title, hint, false);
        view.set_items(items);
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
        }
    }

    fn selected(&mut self, view: &View) {
        let row = self.chosen(view);
        view.set_field(VALUE, "");
        // A switch needs no box to type in, and a page has nothing to type.
        let typed = matches!(&row, Some(Row::Setting(schema))
            if !matches!(schema.rule(), SettingRule::Boolean));
        view.show_field(VALUE, typed);
        let page = matches!(row, Some(Row::Page(_)));
        view.show_button(MAIN, typed || page);
        view.set_button(MAIN, if page { "Open page" } else { "Save" });
        view.enable(DEFAULT, matches!(row, Some(Row::Setting(_))));
        view.enable(MAIN, matches!(row, Some(Row::Setting(_) | Row::Page(_))));
        view.say("");
        if let Some(Row::Setting(schema)) = row {
            let mut models = Vec::new();
            let mut model = None;
            let value = open_store(&self.config).and_then(|mut store| {
                models = model_names(&mut store, schema.key());
                model = model_name(&mut store, schema.key());
                store.get(schema.key()).map_err(|e| e.to_string())
            });
            match value {
                // Left empty to paste into: the row already names the pet.
                Ok(_) if schema.key() == JARVIS_PILL_COMPANION => {}
                Ok(value) => {
                    let shown = model.unwrap_or_else(|| show(schema.key(), &value));
                    view.set_field(VALUE, &shown)
                }
                Err(error) => return view.say(&error),
            }
            match schema.rule() {
                _ if !models.is_empty() => view.say(&format!(
                    "{}. Double-click for the next, or type another model's name.",
                    models.join(", ")
                )),
                SettingRule::String { .. } if schema.key() == JARVIS_PILL_COMPANION => {
                    view.say("Double-click it for the next one, or paste a pet code below.")
                }
                SettingRule::Choice { options } => view.say(&format!(
                    "Double-click for the next. One of: {}.",
                    options.join(", ")
                )),
                SettingRule::StringList { .. } if schema.key() == JARVIS_PILL_MY_PETS => {
                    view.say("One code for each pet. Delete a code to remove that pet.")
                }
                SettingRule::StringList { .. } => view.say("Put ; between items."),
                _ => {}
            }
        }
    }

    fn main(&mut self, view: &View) {
        match self.chosen(view) {
            Some(Row::Page(page)) => open(view, page),
            Some(Row::Setting(schema)) if schema.key() == JARVIS_PILL_COMPANION => {
                let typed = view.field(VALUE);
                self.change(view, |store| adopt(store, &typed));
            }
            Some(Row::Setting(schema)) if is_model(schema.key()) => {
                let typed = view.field(VALUE);
                self.change(view, |store| pick_model(store, schema.key(), &typed));
            }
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
            Some(Row::Setting(schema)) if schema.key() == JARVIS_PILL_COMPANION => {
                self.change(view, next_pet)
            }
            Some(Row::Setting(schema)) if self.has_models(schema.key()) => {
                self.change(view, |store| next_model(store, schema.key()))
            }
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

    fn has_models(&self, key: &str) -> bool {
        is_model(key)
            && open_store(&self.config)
                .is_ok_and(|mut store| !model_names(&mut store, key).is_empty())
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

    fn change<E: ToString>(
        &mut self,
        view: &View,
        work: impl FnOnce(&mut Store) -> Result<ApplyReport, E>,
    ) {
        let result = open_store(&self.config)
            .and_then(|mut store| work(&mut store).map_err(|error| error.to_string()));
        self.refresh(view, view.selected());
        view.say(&match result {
            Err(error) => format!("Nothing changed: {error}"),
            Ok(report) if report.is_success() => {
                let value = short(&report.key, &report.actual_value);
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

fn is_model(key: &str) -> bool {
    matches!(key, ECHO_MODEL | ECHO_BIG_MODEL)
}

/// A row for a setting. `Clipboard: shortcut` is Shortcut, in Clipboard.
fn item(name: &str, detail: &str, end: End) -> Item {
    let (section, title) = name.split_once(": ").unwrap_or(("LyfeOS", name));
    let mut letters = title.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    let color = match section {
        "LyfeOS" => "sky",
        "Clipboard" => "mint",
        "Notifications" => "butter",
        "Screenshot" => "sakura",
        _ => "peach",
    };
    Item {
        title: first.chain(letters).collect(),
        detail: if detail.is_empty() { section } else { detail }.into(),
        badge: Some((color, Mark::Text(section.chars().take(1).collect()))),
        end,
    }
}

/// A value that leaves room for the name beside it.
fn short(key: &str, value: &SettingValue) -> String {
    if let SettingValue::StringList(items) = value {
        return format!("{} items", items.len());
    }
    let text = match value {
        SettingValue::String(id) if key == JARVIS_PILL_COMPANION => pet_name(id),
        SettingValue::String(id) if is_model(key) => {
            find_cloud_model(id).map_or_else(|| id.clone(), |model| model.name.into())
        }
        _ => show(key, value),
    };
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
