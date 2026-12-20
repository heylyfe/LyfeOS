use crate::error::SetupError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const CATALOGUE_FORMAT: &str = "lyfeos-catalogue-v1";
/// The Setup component itself. Always installed first, removed last, and owns
/// the Apps & Features entry.
pub const CORE: &str = "setup";

/// The list of installable components. It ships as `catalogue.json` inside
/// the signed `setup` release, so it is covered by the release signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalogue {
    pub format: String,
    pub components: Vec<Component>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    /// Also the Updater application name and the install folder name.
    pub id: String,
    /// Display name, also the Start menu shortcut name.
    pub name: String,
    #[serde(default)]
    pub depends: Vec<String>,
    /// Main executable, a path inside the signed release payload. Gets a
    /// Start menu shortcut.
    #[serde(default)]
    pub exe: Option<String>,
    /// Optional shell integration. Every feature is off until the user turns
    /// it on, and each one is turned on and off on its own.
    #[serde(default)]
    pub features: Vec<Feature>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    pub id: String,
    pub label: String,
    pub kind: FeatureKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureKind {
    /// Context-menu verb. Targets: `*`, `Directory`, `Directory\Background`
    /// or a file extension such as `.txt`.
    ContextMenu { targets: Vec<String> },
    /// Adds the app to "Open with" for these extensions. Never takes over the
    /// default app (Windows protects that choice; the user sets it).
    OpenWith { extensions: Vec<String> },
    /// Start with Windows (HKCU Run value). Off unless the user ticks it.
    Startup,
}

impl Catalogue {
    pub fn from_json(bytes: &[u8]) -> Result<Self, SetupError> {
        let catalogue: Self =
            serde_json::from_slice(bytes).map_err(|e| SetupError::Catalogue(e.to_string()))?;
        catalogue.validate()?;
        Ok(catalogue)
    }

    pub fn get(&self, id: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.id == id)
    }

    fn component(&self, id: &str) -> Result<&Component, SetupError> {
        self.get(id)
            .ok_or_else(|| SetupError::UnknownComponent(id.to_owned()))
    }

    /// Dependency closure of `selection` plus [`CORE`], dependencies first.
    pub fn resolve(&self, selection: &[&str]) -> Result<Vec<&Component>, SetupError> {
        let mut order = Vec::new();
        let mut state = BTreeMap::new();
        for id in std::iter::once(CORE).chain(selection.iter().copied()) {
            self.visit(id, &mut state, &mut Vec::new(), &mut order)?;
        }
        Ok(order)
    }

    fn visit<'a>(
        &'a self,
        id: &str,
        state: &mut BTreeMap<String, bool>,
        path: &mut Vec<String>,
        order: &mut Vec<&'a Component>,
    ) -> Result<(), SetupError> {
        match state.get(id) {
            Some(true) => return Ok(()),
            Some(false) => {
                path.push(id.to_owned());
                return Err(SetupError::DependencyCycle(path.clone()));
            }
            None => {}
        }
        let component = self.component(id)?;
        state.insert(id.to_owned(), false);
        path.push(id.to_owned());
        for dep in &component.depends {
            self.visit(dep, state, path, order)?;
        }
        path.pop();
        state.insert(id.to_owned(), true);
        order.push(component);
        Ok(())
    }

    /// Installed components that directly need `id`. Every component needs
    /// [`CORE`].
    pub fn dependents(&self, id: &str, installed: &BTreeSet<String>) -> Vec<String> {
        installed
            .iter()
            .filter(|other| other.as_str() != id)
            .filter(|other| {
                id == CORE
                    || self
                        .get(other)
                        .is_some_and(|c| c.depends.iter().any(|d| d == id))
            })
            .cloned()
            .collect()
    }

    fn validate(&self) -> Result<(), SetupError> {
        let bad = |m: String| Err(SetupError::Catalogue(m));
        if self.format != CATALOGUE_FORMAT {
            return bad(format!("format must be {CATALOGUE_FORMAT}"));
        }
        let mut ids = BTreeSet::new();
        for c in &self.components {
            if !valid_id(&c.id) || !ids.insert(c.id.as_str()) {
                return bad(format!("invalid or duplicate component id '{}'", c.id));
            }
            if !valid_file_name(&c.name)
                || c.name
                    .contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
            {
                return bad(format!("{}: invalid name", c.id));
            }
            if c.depends.iter().any(|d| d == &c.id || d == CORE) {
                return bad(format!(
                    "{}: must not list itself or '{CORE}' as a dependency",
                    c.id
                ));
            }
            if let Some(exe) = &c.exe {
                let ok = exe.ends_with(".exe")
                    && !exe.starts_with('/')
                    && exe
                        .split('/')
                        .all(|p| !p.is_empty() && p != "." && p != "..")
                    && !exe.contains(['\\', ':']);
                if !ok {
                    return bad(format!("{}: invalid exe path '{exe}'", c.id));
                }
            }
            let mut features = BTreeSet::new();
            let mut open_with = 0;
            for f in &c.features {
                if !valid_id(&f.id) || !features.insert(f.id.as_str()) || !valid_label(&f.label) {
                    return bad(format!("{}: invalid or duplicate feature '{}'", c.id, f.id));
                }
                if c.exe.is_none() {
                    return bad(format!("{}: features need an exe", c.id));
                }
                let targets_ok = match &f.kind {
                    FeatureKind::ContextMenu { targets } => {
                        !targets.is_empty()
                            && targets.iter().all(|t| {
                                matches!(t.as_str(), "*" | "Directory" | "Directory\\Background")
                                    || valid_extension(t)
                            })
                    }
                    FeatureKind::OpenWith { extensions } => {
                        open_with += 1;
                        !extensions.is_empty() && extensions.iter().all(|e| valid_extension(e))
                    }
                    FeatureKind::Startup => true,
                };
                if !targets_ok || open_with > 1 {
                    return bad(format!("{}/{}: invalid targets", c.id, f.id));
                }
            }
        }
        match self.get(CORE) {
            Some(core) if core.exe.is_some() => {}
            _ => return bad(format!("component '{CORE}' with an exe is required")),
        }
        // Unknown dependencies and cycles.
        let all: Vec<&str> = self.components.iter().map(|c| c.id.as_str()).collect();
        self.resolve(&all).map(|_| ())
    }
}

fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

fn valid_label(label: &str) -> bool {
    !label.trim().is_empty() && label.chars().count() <= 64 && !label.chars().any(char::is_control)
}

/// Usable as `<name>.lnk` on Windows.
fn valid_file_name(name: &str) -> bool {
    const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "COM", "LPT"];
    let upper = name.to_ascii_uppercase();
    let device = DEVICES.iter().any(|d| {
        upper == *d
            || (upper.len() == 4 && upper.starts_with(d) && upper.as_bytes()[3].is_ascii_digit())
    });
    valid_label(name) && !device && !name.ends_with(['.', ' '])
}

fn valid_extension(ext: &str) -> bool {
    ext.strip_prefix('.').is_some_and(|rest| {
        (1..=16).contains(&rest.len())
            && rest
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}
