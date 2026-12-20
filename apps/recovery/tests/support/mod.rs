//! Fakes with failure injection for the Recovery engine tests.
#![allow(dead_code)]

use recovery::{
    ChangeKind, ConfigChange, ConfigHistory, ConfigRead, PrivilegeConsent, ReleaseRef,
    ReleaseStore, RetainedRelease, SourceError, Value,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteMode {
    Honest,
    /// Returns Ok but changes nothing.
    LieOk,
    /// Returns Ok but stores this value instead.
    Clamp(Value),
    /// Applies the value but returns an error.
    ErrorButApply,
    /// Returns an error and changes nothing.
    ErrorNoApply,
    /// Applies the value, then every later read fails.
    BreakReads,
}

#[derive(Debug)]
pub struct ConfigState {
    pub values: BTreeMap<String, Value>,
    pub recorded: BTreeMap<String, Value>,
    pub defaults: BTreeMap<String, Value>,
    pub privileged: BTreeSet<String>,
    pub history: Vec<ConfigChange>,
    pub writes: Vec<(String, Value, PrivilegeConsent)>,
    pub modes: BTreeMap<String, WriteMode>,
    pub unreadable: BTreeSet<String>,
    pub can_overwrite_invalid: bool,
}

/// Integers must be 0..=100 and text must not be "CORRUPT".
pub fn problem(value: &Value) -> Option<String> {
    match value {
        Value::Integer(number) if !(0..=100).contains(number) => {
            Some(format!("{number} is outside 0..=100"))
        }
        Value::Text(text) if text == "CORRUPT" => Some("unreadable text".to_owned()),
        _ => None,
    }
}

#[derive(Clone)]
pub struct FakeConfig {
    pub name: String,
    pub state: Rc<RefCell<ConfigState>>,
}

impl FakeConfig {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            state: Rc::new(RefCell::new(ConfigState {
                values: BTreeMap::new(),
                recorded: BTreeMap::new(),
                defaults: BTreeMap::new(),
                privileged: BTreeSet::new(),
                history: Vec::new(),
                writes: Vec::new(),
                modes: BTreeMap::new(),
                unreadable: BTreeSet::new(),
                can_overwrite_invalid: true,
            })),
        }
    }

    pub fn key(self, key: &str, default: Value) -> Self {
        {
            let mut state = self.state.borrow_mut();
            state.defaults.insert(key.to_owned(), default.clone());
            state.values.insert(key.to_owned(), default);
        }
        self
    }

    /// Record a change the way a well-behaved source would.
    pub fn change(&self, key: &str, value: Value) -> u64 {
        let mut state = self.state.borrow_mut();
        let previous = state.values[key].clone();
        let id = state.history.len() as u64 + 1;
        state.values.insert(key.to_owned(), value.clone());
        state.recorded.insert(key.to_owned(), value.clone());
        state.history.push(ConfigChange {
            id,
            key: key.to_owned(),
            kind: ChangeKind::Set,
            previous,
            requested: value.clone(),
            applied: value,
            undoes: None,
        });
        id
    }

    pub fn set_raw(&self, key: &str, value: Value) {
        self.state.borrow_mut().values.insert(key.to_owned(), value);
    }

    pub fn mode(&self, key: &str, mode: WriteMode) {
        self.state.borrow_mut().modes.insert(key.to_owned(), mode);
    }

    pub fn value(&self, key: &str) -> Value {
        self.state.borrow().values[key].clone()
    }

    pub fn writes(&self) -> usize {
        self.state.borrow().writes.len()
    }
}

impl ConfigHistory for FakeConfig {
    fn name(&self) -> &str {
        &self.name
    }

    fn keys(&mut self) -> Result<Vec<String>, SourceError> {
        Ok(self.state.borrow().defaults.keys().cloned().collect())
    }

    fn changes(&mut self) -> Result<Vec<ConfigChange>, SourceError> {
        Ok(self.state.borrow().history.clone())
    }

    fn read(&mut self, key: &str) -> Result<ConfigRead, SourceError> {
        let state = self.state.borrow();
        if state.unreadable.contains(key) {
            return Err(SourceError::new(format!("injected read failure for {key}")));
        }
        let value = state
            .values
            .get(key)
            .cloned()
            .ok_or_else(|| SourceError::new(format!("unknown key {key}")))?;
        Ok(match problem(&value) {
            Some(problem) => ConfigRead::invalid(value, problem),
            None => ConfigRead::valid(value),
        })
    }

    fn recorded(&mut self, key: &str) -> Result<Option<Value>, SourceError> {
        Ok(self.state.borrow().recorded.get(key).cloned())
    }

    fn default_value(&mut self, key: &str) -> Result<Value, SourceError> {
        self.state
            .borrow()
            .defaults
            .get(key)
            .cloned()
            .ok_or_else(|| SourceError::new(format!("unknown key {key}")))
    }

    fn requires_privilege(&mut self, key: &str) -> Result<bool, SourceError> {
        Ok(self.state.borrow().privileged.contains(key))
    }

    fn can_overwrite_invalid(&self) -> bool {
        self.state.borrow().can_overwrite_invalid
    }

    fn write(
        &mut self,
        key: &str,
        value: &Value,
        privilege: PrivilegeConsent,
    ) -> Result<(), SourceError> {
        let mut state = self.state.borrow_mut();
        state
            .writes
            .push((key.to_owned(), value.clone(), privilege));
        if state.privileged.contains(key) && privilege != PrivilegeConsent::Granted {
            return Err(SourceError::new("privilege not granted"));
        }
        let mode = state.modes.get(key).cloned().unwrap_or(WriteMode::Honest);
        match mode {
            WriteMode::Honest => {
                state.values.insert(key.to_owned(), value.clone());
                state.recorded.insert(key.to_owned(), value.clone());
                Ok(())
            }
            WriteMode::LieOk => Ok(()),
            WriteMode::Clamp(other) => {
                state.values.insert(key.to_owned(), other);
                Ok(())
            }
            WriteMode::ErrorButApply => {
                state.values.insert(key.to_owned(), value.clone());
                Err(SourceError::new("injected error after applying"))
            }
            WriteMode::ErrorNoApply => Err(SourceError::new("injected refusal")),
            WriteMode::BreakReads => {
                state.values.insert(key.to_owned(), value.clone());
                state.unreadable.insert(key.to_owned());
                Ok(())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActivateMode {
    Honest,
    /// Returns Ok but changes nothing.
    LieOk,
    /// Returns Ok but activates this release instead.
    Wrong(String),
}

#[derive(Debug)]
pub struct ReleaseState {
    /// (id, version, signature ok), oldest first.
    pub retained: Vec<(String, String, bool)>,
    pub active: String,
    pub corrupt: BTreeSet<String>,
    pub mode: ActivateMode,
    pub activations: Vec<String>,
    pub list_fails: bool,
}

#[derive(Clone)]
pub struct FakeReleases {
    pub application: String,
    pub state: Rc<RefCell<ReleaseState>>,
}

pub fn id(label: &str) -> String {
    format!("{label:0>64}")
}

impl FakeReleases {
    /// Releases `versions` oldest first; the last one is active.
    pub fn new(application: &str, versions: &[&str]) -> Self {
        let retained: Vec<_> = versions
            .iter()
            .enumerate()
            .map(|(index, version)| (id(&format!("{}", index + 1)), version.to_string(), true))
            .collect();
        let active = retained.last().unwrap().0.clone();
        Self {
            application: application.to_owned(),
            state: Rc::new(RefCell::new(ReleaseState {
                retained,
                active,
                corrupt: BTreeSet::new(),
                mode: ActivateMode::Honest,
                activations: Vec::new(),
                list_fails: false,
            })),
        }
    }

    pub fn reference(&self, index: usize) -> ReleaseRef {
        let state = self.state.borrow();
        let (release_id, version, _) = &state.retained[index];
        ReleaseRef {
            release_id: release_id.clone(),
            version: version.clone(),
        }
    }

    pub fn active_id(&self) -> String {
        self.state.borrow().active.clone()
    }

    pub fn corrupt(&self, index: usize) {
        let mut state = self.state.borrow_mut();
        let release_id = state.retained[index].0.clone();
        state.corrupt.insert(release_id);
    }

    pub fn unsign(&self, index: usize) {
        self.state.borrow_mut().retained[index].2 = false;
    }

    pub fn mode(&self, mode: ActivateMode) {
        self.state.borrow_mut().mode = mode;
    }

    pub fn activations(&self) -> usize {
        self.state.borrow().activations.len()
    }
}

impl ReleaseStore for FakeReleases {
    fn application(&self) -> &str {
        &self.application
    }

    fn active(&mut self) -> Result<ReleaseRef, SourceError> {
        let state = self.state.borrow();
        if state.corrupt.contains(&state.active) {
            return Err(SourceError::new("payload hash mismatch for bin/app.exe"));
        }
        let (release_id, version, signed) = state
            .retained
            .iter()
            .find(|(release_id, _, _)| *release_id == state.active)
            .ok_or_else(|| SourceError::new("active release is missing"))?;
        if !signed {
            return Err(SourceError::new("release signature verification failed"));
        }
        Ok(ReleaseRef {
            release_id: release_id.clone(),
            version: version.clone(),
        })
    }

    fn retained(&mut self) -> Result<Vec<RetainedRelease>, SourceError> {
        let state = self.state.borrow();
        if state.list_fails {
            return Err(SourceError::new("injected listing failure"));
        }
        Ok(state
            .retained
            .iter()
            .map(|(release_id, version, signed)| RetainedRelease {
                release_id: release_id.clone(),
                version: signed.then(|| version.clone()),
                problem: (!signed).then(|| "release signature verification failed".to_owned()),
            })
            .collect())
    }

    fn activate(&mut self, release_id: &str) -> Result<(), SourceError> {
        let mut state = self.state.borrow_mut();
        state.activations.push(release_id.to_owned());
        match state.mode.clone() {
            ActivateMode::LieOk => Ok(()),
            ActivateMode::Wrong(other) => {
                state.active = other;
                Ok(())
            }
            ActivateMode::Honest => {
                let usable = state
                    .retained
                    .iter()
                    .any(|(candidate, _, signed)| candidate == release_id && *signed)
                    && !state.corrupt.contains(release_id);
                if !usable {
                    return Err(SourceError::new(format!(
                        "release {} does not verify",
                        &release_id[56..]
                    )));
                }
                state.active = release_id.to_owned();
                Ok(())
            }
        }
    }
}
