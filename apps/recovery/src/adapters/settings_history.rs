use crate::model::{ChangeKind, ConfigChange, ConfigRead, Value};
use crate::sources::{ConfigHistory, PrivilegeConsent, SourceError};
use settings::{
    Consent, Persistence, Privilege, SettingValue, SettingsBackend, SettingsError, SettingsStore,
};

/// Recovery view of the Settings store (apps/settings). Uses only its public
/// API, so Settings' own validation, safety classes and consent rules apply.
pub struct SettingsHistory<B, P> {
    name: String,
    store: SettingsStore<B, P>,
}

impl<B: SettingsBackend, P: Persistence> SettingsHistory<B, P> {
    pub fn new(store: SettingsStore<B, P>) -> Self {
        Self::named("settings", store)
    }

    pub fn named(name: impl Into<String>, store: SettingsStore<B, P>) -> Self {
        Self {
            name: name.into(),
            store,
        }
    }

    pub fn store(&self) -> &SettingsStore<B, P> {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut SettingsStore<B, P> {
        &mut self.store
    }

    pub fn into_store(self) -> SettingsStore<B, P> {
        self.store
    }

    /// The newest `Set` change that has not been undone successfully, which
    /// is the one `SettingsStore::undo_last` would undo.
    fn undo_last_target(&self) -> Option<u64> {
        let history = self.store.history();
        let undone: Vec<u64> = history
            .iter()
            .filter(|change| {
                change.kind == settings::ChangeKind::Undo
                    && change.actual_matches_request
                    && change.actual_valid
            })
            .filter_map(|change| change.undoes)
            .collect();
        history
            .iter()
            .rev()
            .find(|change| change.kind == settings::ChangeKind::Set && !undone.contains(&change.id))
            .map(|change| change.id)
    }
}

fn to_value(value: &SettingValue) -> Value {
    match value {
        SettingValue::Bool(value) => Value::Bool(*value),
        SettingValue::Integer(value) => Value::Integer(*value),
        SettingValue::String(value) => Value::Text(value.clone()),
        SettingValue::StringList(values) => Value::TextList(values.clone()),
    }
}

fn from_value(value: &Value) -> SettingValue {
    match value {
        Value::Bool(value) => SettingValue::Bool(*value),
        Value::Integer(value) => SettingValue::Integer(*value),
        Value::Text(value) => SettingValue::String(value.clone()),
        Value::TextList(values) => SettingValue::StringList(values.clone()),
    }
}

fn consent(privilege: PrivilegeConsent) -> Consent {
    match privilege {
        PrivilegeConsent::Granted => Consent::Granted,
        PrivilegeConsent::NotGranted => Consent::NotGranted,
    }
}

fn error(error: SettingsError) -> SourceError {
    SourceError::new(error.to_string())
}

impl<B: SettingsBackend, P: Persistence> ConfigHistory for SettingsHistory<B, P> {
    fn name(&self) -> &str {
        &self.name
    }

    fn keys(&mut self) -> Result<Vec<String>, SourceError> {
        Ok(self
            .store
            .registry()
            .schemas()
            .map(|schema| schema.key().to_owned())
            .collect())
    }

    fn changes(&mut self) -> Result<Vec<ConfigChange>, SourceError> {
        Ok(self
            .store
            .history()
            .iter()
            .map(|record| ConfigChange {
                id: record.id,
                key: record.key.clone(),
                kind: match record.kind {
                    settings::ChangeKind::Set => ChangeKind::Set,
                    settings::ChangeKind::Undo => ChangeKind::Undo,
                },
                previous: to_value(&record.previous_value),
                requested: to_value(&record.requested_value),
                applied: to_value(&record.actual_value),
                undoes: record.undoes,
            })
            .collect())
    }

    fn read(&mut self, key: &str) -> Result<ConfigRead, SourceError> {
        match self.store.get(key) {
            Ok(value) => Ok(ConfigRead::valid(to_value(&value))),
            Err(SettingsError::InvalidBackendValue { value, error, .. }) => {
                Ok(ConfigRead::invalid(to_value(&value), error.message))
            }
            Err(other) => Err(error(other)),
        }
    }

    fn recorded(&mut self, key: &str) -> Result<Option<Value>, SourceError> {
        Ok(self.store.state().values.get(key).map(to_value))
    }

    fn default_value(&mut self, key: &str) -> Result<Value, SourceError> {
        self.store
            .registry()
            .schema(key)
            .map(|schema| to_value(schema.default_value()))
            .ok_or_else(|| SourceError::new(format!("unknown setting: {key}")))
    }

    fn requires_privilege(&mut self, key: &str) -> Result<bool, SourceError> {
        self.store
            .registry()
            .schema(key)
            .map(|schema| schema.privilege() == Privilege::Required)
            .ok_or_else(|| SourceError::new(format!("unknown setting: {key}")))
    }

    /// `SettingsStore::set` refuses to run when the current value already
    /// fails validation, so only `reset_to_default` can repair one.
    fn can_overwrite_invalid(&self) -> bool {
        false
    }

    fn can_reset_invalid(&self) -> bool {
        true
    }

    fn reset_to_default(
        &mut self,
        key: &str,
        privilege: PrivilegeConsent,
    ) -> Result<(), SourceError> {
        // The apply report is deliberately ignored: Recovery re-reads.
        self.store
            .reset_to_default(key, consent(privilege))
            .map(|_| ())
            .map_err(error)
    }

    fn write(
        &mut self,
        key: &str,
        value: &Value,
        privilege: PrivilegeConsent,
    ) -> Result<(), SourceError> {
        // The apply report is deliberately ignored: Recovery re-reads.
        self.store
            .set(key, from_value(value), consent(privilege))
            .map(|_| ())
            .map_err(error)
    }

    fn revert(
        &mut self,
        change: &ConfigChange,
        privilege: PrivilegeConsent,
    ) -> Result<(), SourceError> {
        if self.undo_last_target() == Some(change.id) {
            // Keeps Settings' own "undoes #id" link in its history.
            return match self.store.undo_last(consent(privilege)) {
                Ok(Some(_)) => Ok(()),
                Ok(None) => Err(SourceError::new("Settings found nothing to undo")),
                Err(other) => Err(error(other)),
            };
        }
        self.write(&change.key, &change.previous, privilege)
    }
}

#[cfg(test)]
mod value_mapping_tests {
    use super::*;

    #[test]
    fn every_setting_value_round_trips_through_recovery_values() {
        for value in [
            SettingValue::Bool(true),
            SettingValue::Integer(-7),
            SettingValue::String("paper".to_owned()),
            SettingValue::StringList(vec!["notepad.exe".to_owned(), "keepass.exe".to_owned()]),
        ] {
            assert_eq!(from_value(&to_value(&value)), value);
        }
    }
}
