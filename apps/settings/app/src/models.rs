//! What Echo's models are picked from: the programs on this PC with their own
//! lists, services with a key, and local engines.

use crate::Store;
use ai_cli::{command_words, Cli, Model, KNOWN};
use settings::{
    cloud_models, default_cloud_model, find_cloud_model, model_for_engine, SettingValue,
    ECHO_BIG_ENGINE, ECHO_BIG_ENGINE_OFF, ECHO_BIG_MODEL, ECHO_BIG_URL, ECHO_CLIS, ECHO_ENGINE,
    ECHO_ENGINE_FROM_FILE, ECHO_ENGINE_URL, ECHO_FAVORITES, ECHO_MODEL,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One of the two models Echo thinks with, as three settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Quick,
    Bigger,
}

impl Slot {
    /// The engine, its address and its model.
    pub fn keys(self) -> [&'static str; 3] {
        match self {
            Self::Quick => [ECHO_ENGINE, ECHO_ENGINE_URL, ECHO_MODEL],
            Self::Bigger => [ECHO_BIG_ENGINE, ECHO_BIG_URL, ECHO_BIG_MODEL],
        }
    }

    pub fn of(key: &str) -> Option<Self> {
        [Self::Quick, Self::Bigger]
            .into_iter()
            .find(|slot| slot.keys().contains(&key))
    }

    /// The choice that is no engine, and what it means.
    pub fn none(self) -> (&'static str, &'static str) {
        match self {
            Self::Quick => (ECHO_ENGINE_FROM_FILE, "As in Echo's own file"),
            Self::Bigger => (ECHO_BIG_ENGINE_OFF, "Off"),
        }
    }
}

/// A model, and what runs it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pick {
    pub engine: String,
    /// The command of a program, or the address of another engine.
    pub address: String,
    pub model: String,
}

/// Where models come from: one heading in the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub engine: String,
    pub address: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A program that tells its own models.
    Program,
    /// The same, added by the person.
    Added,
    /// A service that needs an API key.
    Key,
    /// An engine on this PC: which model it runs is typed.
    Local,
}

/// Engines whose address and model are typed. The last one is not on this PC.
const LOCAL: &[(&str, &str)] = &[
    ("llama.cpp", "llama.cpp"),
    ("Unsloth", "unsloth"),
    ("Strata", "strata"),
    ("Radiance", "radiance"),
    ("Another local engine", "other"),
    ("Another service", "other api"),
];

impl Source {
    fn new(name: &str, engine: &str, address: &str, kind: Kind) -> Self {
        Self {
            name: name.into(),
            engine: engine.into(),
            address: address.into(),
            kind,
        }
    }

    pub fn cli(&self) -> Option<Cli> {
        match &*self.engine {
            "claude code" => Some(Cli::ClaudeCode),
            "codex" => Some(Cli::Codex),
            "cli" => Some(Cli::Acp(self.address.clone())),
            _ => None,
        }
    }

    pub fn pick(&self, model: &str) -> Pick {
        Pick {
            engine: self.engine.clone(),
            address: self.address.clone(),
            model: model.into(),
        }
    }

    /// The name its list is kept under.
    pub fn key(&self) -> String {
        list_key(&self.engine, &self.address)
    }
}

fn list_key(engine: &str, address: &str) -> String {
    if engine == "cli" {
        format!("cli {address}")
    } else {
        engine.into()
    }
}

/// The programs a person added, as name and command.
pub fn added(store: &mut Store) -> Vec<(String, String)> {
    strings(store, ECHO_CLIS)
        .iter()
        .filter_map(|line| line.split_once(" = "))
        .map(|(name, command)| (name.trim().into(), command.trim().into()))
        .collect()
}

fn strings(store: &mut Store, key: &str) -> Vec<String> {
    match store.get(key) {
        Ok(SettingValue::StringList(items)) => items,
        _ => Vec::new(),
    }
}

/// Everything to pick from. Claude Code and Codex are listed even when they
/// are missing, so that it is clear they would work.
pub fn sources(store: &mut Store, installed: impl Fn(&Cli) -> bool) -> Vec<Source> {
    let mine = added(store);
    let mut all = vec![
        Source::new("Claude Code", "claude code", "", Kind::Program),
        Source::new("Codex", "codex", "", Kind::Program),
    ];
    all.extend(
        KNOWN
            .iter()
            .filter(|known| mine.iter().all(|(_, command)| command != known.command))
            .filter(|known| installed(&Cli::Acp(known.command.into())))
            .map(|known| Source::new(known.name, "cli", known.command, Kind::Program)),
    );
    all.extend(
        mine.iter()
            .map(|(name, command)| Source::new(name, "cli", command, Kind::Added)),
    );
    let (local, service) = LOCAL.split_at(LOCAL.len() - 1);
    let sources = |list: &[(&str, &str)], kind| {
        let list = list.iter();
        list.map(|(name, engine)| Source::new(name, engine, "", kind))
            .collect::<Vec<_>>()
    };
    all.extend(sources(local, Kind::Local));
    for (name, engine) in [
        ("Claude API", "claude api"),
        ("OpenAI API", "openai api"),
        ("Mistral API", "mistral api"),
    ] {
        all.push(Source::new(name, engine, "", Kind::Key));
    }
    all.extend(sources(service, Kind::Key));
    all
}

/// What the programs said their models are, kept beside the settings so that
/// the menu is there at once.
#[derive(Default)]
pub struct Lists {
    file: PathBuf,
    lists: BTreeMap<String, Vec<Model>>,
}

impl Lists {
    pub fn open(config: &Path) -> Self {
        let file = config.with_file_name("models.txt");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let mut lists = BTreeMap::<String, Vec<Model>>::new();
        for line in text.lines() {
            // Anything else is an old or broken line: the program is asked again.
            if let [key, id, name, default] = *line.split('\t').collect::<Vec<_>>() {
                lists.entry(key.into()).or_default().push(Model {
                    id: id.into(),
                    name: name.into(),
                    default: default == "default",
                });
            }
        }
        Self { file, lists }
    }

    pub fn keep(&mut self, source: &Source, models: Vec<Model>) {
        self.lists.insert(source.key(), models);
        let clean = |text: &str| text.replace(['\t', '\n', '\r'], " ");
        let mut text = String::new();
        for (key, models) in &self.lists {
            for model in models {
                let default = if model.default { "default" } else { "" };
                let (key, id, name) = (clean(key), clean(&model.id), clean(&model.name));
                text += &format!("{key}\t{id}\t{name}\t{default}\n");
            }
        }
        // Only a copy: the programs are asked again next time.
        let _ = std::fs::write(&self.file, text);
    }

    /// The models of a source. The ones built in stand in until its program
    /// has answered once.
    pub fn of(&self, engine: &str, address: &str) -> Vec<Model> {
        if let Some(list) = self.lists.get(&list_key(engine, address)) {
            return list.clone();
        }
        let default = default_cloud_model(engine);
        cloud_models(engine)
            .iter()
            .map(|model| Model {
                id: model.id.into(),
                name: full_name(model.id),
                default: default == Some(*model),
            })
            .collect()
    }

    /// The model Echo uses now, as a person calls it.
    pub fn name_of(&self, pick: &Pick) -> String {
        let models = self.of(&pick.engine, &pick.address);
        let listed = models.iter().find(|model| model.id == pick.model);
        if let Some(model) = listed {
            return model.name.clone();
        }
        if !pick.model.is_empty() {
            return full_name(&pick.model);
        }
        // Echo's own default for this engine, or else the program's.
        let own = default_cloud_model(&pick.engine).map(|model| model.id);
        let own = models.iter().find(|model| Some(&*model.id) == own);
        match own.or(models.iter().find(|model| model.default)) {
            Some(model) => model.name.clone(),
            None => source_name(&pick.engine, &pick.address),
        }
    }
}

fn source_name(engine: &str, address: &str) -> String {
    let known = KNOWN.iter().find(|known| known.command == address);
    match (engine, known) {
        ("cli", Some(known)) => known.name.into(),
        ("cli", None) => command_words(address)
            .into_iter()
            .next()
            .unwrap_or_default(),
        _ => match LOCAL.iter().find(|(_, id)| *id == engine) {
            Some((name, _)) => (*name).into(),
            None => crate::choice_name("", engine),
        },
    }
}

/// `claude-opus-5-6` is Claude Opus 5.6, and `gpt-6-luna` is GPT-6-Luna.
fn full_name(id: &str) -> String {
    let capital = |word: &str| {
        let mut letters = word.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect::<String>()
    };
    if let Some(rest) = id.strip_prefix("claude-") {
        let (family, version) = rest.split_once('-').unwrap_or((rest, ""));
        let name = format!("Claude {} {}", capital(family), version.replace('-', "."));
        return name.trim_end().into();
    }
    if let Some(rest) = id.strip_prefix("gpt-") {
        let words: Vec<String> = rest.split('-').map(capital).collect();
        return format!("GPT-{}", words.join("-"));
    }
    match find_cloud_model(id) {
        Some(model) if model.id.starts_with("mistral") => model.name.into(),
        // Claude Code's short names.
        Some(model) => format!("Claude {}", model.name),
        None => id.into(),
    }
}

/// What a slot uses now. `None` when it uses no engine of its own.
pub fn picked(store: &mut Store, slot: Slot) -> Option<Pick> {
    let mut text = |key: &str| match store.get(key) {
        Ok(SettingValue::String(text)) => text,
        _ => String::new(),
    };
    let [engine, address, model] = slot.keys().map(&mut text);
    if engine.is_empty() || engine == slot.none().0 {
        return None;
    }
    let model = model_for_engine(&engine, &model);
    Some(Pick {
        // Left over from another engine, it means nothing to this one.
        address: if has_address(&engine) || engine == "cli" {
            address
        } else {
            String::new()
        },
        engine,
        model,
    })
}

/// Engines whose address and model are typed.
pub fn has_address(engine: &str) -> bool {
    LOCAL.iter().any(|(_, id)| *id == engine)
}

/// The settings to change for a pick, in order.
pub fn changes(
    store: &mut Store,
    slot: Slot,
    pick: Option<&Pick>,
) -> Vec<(&'static str, SettingValue)> {
    let [engine, address, model] = slot.keys();
    let now = picked(store, slot);
    let mut to = match pick {
        None => return vec![(engine, slot.none().0.into())],
        Some(pick) => pick.clone(),
    };
    // Picking the local engine that is used already keeps what was typed.
    if let Some(now) = now.filter(|now| has_address(&to.engine) && now.engine == to.engine) {
        to = now;
    }
    let all = [
        (address, to.address),
        (model, to.model),
        (engine, to.engine),
    ];
    all.into_iter()
        .map(|(key, value)| (key, SettingValue::from(value)))
        .filter(|(key, value)| store.get(key).ok().as_ref() != Some(value))
        .collect()
}

fn line(pick: &Pick) -> String {
    format!("{} | {} | {}", pick.engine, pick.address, pick.model)
}

pub fn favorites(store: &mut Store) -> Vec<Pick> {
    strings(store, ECHO_FAVORITES)
        .iter()
        .filter_map(|line| {
            let mut parts = line.splitn(3, " | ").map(str::to_owned);
            Some(Pick {
                engine: parts.next()?,
                address: parts.next()?,
                model: parts.next()?,
            })
        })
        .collect()
}

/// The list of starred models with this one put in or taken out.
pub fn star(store: &mut Store, pick: &Pick) -> SettingValue {
    let mut lines = strings(store, ECHO_FAVORITES);
    let this = line(pick);
    let before = lines.len();
    lines.retain(|line| *line != this);
    if lines.len() == before {
        lines.push(this);
    }
    SettingValue::StringList(lines)
}

/// The list of added programs with one more. A name is used once.
pub fn add(store: &mut Store, name: &str, command: &str) -> Result<SettingValue, String> {
    let (name, command) = (name.trim(), command.trim());
    if name.is_empty() || command.is_empty() {
        return Err("Type a name and a command.".into());
    }
    if name.contains('=') {
        return Err("A name cannot have = in it.".into());
    }
    let mine = added(store);
    if mine.iter().any(|(n, c)| n == name || c == command) {
        return Err("This one is in the list already.".into());
    }
    let mut lines = strings(store, ECHO_CLIS);
    lines.push(format!("{name} = {command}"));
    Ok(SettingValue::StringList(lines))
}

/// The list of added programs without this one.
pub fn remove(store: &mut Store, command: &str) -> SettingValue {
    let mut lines = strings(store, ECHO_CLIS);
    lines.retain(|line| {
        line.split_once(" = ")
            .is_none_or(|(_, c)| c.trim() != command)
    });
    SettingValue::StringList(lines)
}
