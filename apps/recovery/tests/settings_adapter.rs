//! Recovery against the real Settings store (apps/settings) with a fake
//! backend that can drift, lie and refuse.
#![cfg(feature = "settings")]

use recovery::adapters::SettingsHistory;
use recovery::{
    ConfigHistory, Confirmation, Finding, MemoryJournal, PlanError, PrivilegeConsent, Recovery,
    RecoveryRequest, RunStatus, StepOutcome, Value,
};
use settings::{
    BackendError, BackendKind, ChangeKind, Consent, MemoryPersistence, Privilege, Registry,
    SettingRule, SettingSchema, SettingValue, SettingsBackend, SettingsStore,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Default)]
struct BackendState {
    values: BTreeMap<String, SettingValue>,
    ignore_writes: bool,
    writes: usize,
}

#[derive(Clone, Default)]
struct SharedBackend(Rc<RefCell<BackendState>>);

impl SettingsBackend for SharedBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::AppPreferences
    }

    fn read(&mut self, key: &str) -> Result<Option<SettingValue>, BackendError> {
        Ok(self.0.borrow().values.get(key).cloned())
    }

    fn write(
        &mut self,
        key: &str,
        value: &SettingValue,
        _privileged: bool,
    ) -> Result<(), BackendError> {
        let mut state = self.0.borrow_mut();
        state.writes += 1;
        if !state.ignore_writes {
            state.values.insert(key.to_owned(), value.clone());
        }
        Ok(())
    }
}

fn registry() -> Registry {
    let mut registry = Registry::new();
    registry
        .register(
            SettingSchema::new(
                "appearance.theme",
                SettingValue::String("paper".into()),
                SettingRule::Choice {
                    options: vec!["paper".into(), "sky".into(), "ink".into()],
                },
            )
            .unwrap(),
        )
        .unwrap();
    registry
        .register(
            SettingSchema::new(
                "search.max_results",
                SettingValue::Integer(20),
                SettingRule::Integer {
                    min: Some(1),
                    max: Some(100),
                },
            )
            .unwrap(),
        )
        .unwrap();
    registry
        .register(
            SettingSchema::new(
                "monitor.sample_ms",
                SettingValue::Integer(1000),
                SettingRule::Integer {
                    min: Some(250),
                    max: Some(10_000),
                },
            )
            .unwrap()
            .with_privilege(Privilege::Required),
        )
        .unwrap();
    registry
}

fn setup() -> (
    SharedBackend,
    SettingsStore<SharedBackend, MemoryPersistence>,
) {
    let backend = SharedBackend::default();
    let store = SettingsStore::open(registry(), backend.clone(), MemoryPersistence::new()).unwrap();
    (backend, store)
}

fn engine(store: SettingsStore<SharedBackend, MemoryPersistence>) -> Recovery<MemoryJournal> {
    Recovery::new(MemoryJournal::new()).with_config(Box::new(SettingsHistory::new(store)))
}

fn revert(change_id: u64) -> RecoveryRequest {
    RecoveryRequest::RevertConfigChange {
        source: "settings".into(),
        change_id,
    }
}

fn theme(backend: &SharedBackend) -> Option<SettingValue> {
    backend.0.borrow().values.get("appearance.theme").cloned()
}

#[test]
fn reverting_the_latest_change_uses_settings_undo() {
    let (backend, mut store) = setup();
    let report = store
        .set("appearance.theme", "sky".into(), Consent::NotGranted)
        .unwrap();
    let change_id = report.change_id.unwrap();
    let mut recovery = engine(store);

    let plan = recovery.plan(&[revert(change_id)]).unwrap();
    let result = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(result.status, RunStatus::Verified, "{result}");
    assert_eq!(theme(&backend), Some(SettingValue::String("paper".into())));

    // Settings recorded it as an undo of the change, and Recovery now
    // refuses to revert the same change twice.
    assert!(matches!(
        recovery.plan(&[revert(change_id)]),
        Err(PlanError::AlreadyUndone { .. })
    ));
}

#[test]
fn reverting_an_older_change_writes_its_previous_value() {
    let (backend, mut store) = setup();
    let theme_change = store
        .set("appearance.theme", "ink".into(), Consent::NotGranted)
        .unwrap()
        .change_id
        .unwrap();
    store
        .set(
            "search.max_results",
            SettingValue::Integer(50),
            Consent::NotGranted,
        )
        .unwrap();
    let mut recovery = engine(store);
    let plan = recovery.plan(&[revert(theme_change)]).unwrap();
    let result = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(result.status, RunStatus::Verified, "{result}");
    assert_eq!(theme(&backend), Some(SettingValue::String("paper".into())));
    assert_eq!(
        backend.0.borrow().values.get("search.max_results"),
        Some(&SettingValue::Integer(50)),
        "the unrelated later change is kept"
    );
}

#[test]
fn drift_is_found_and_reapplied() {
    let (backend, mut store) = setup();
    store
        .set("appearance.theme", "sky".into(), Consent::NotGranted)
        .unwrap();
    backend
        .0
        .borrow_mut()
        .values
        .insert("appearance.theme".into(), "ink".into());
    let mut recovery = engine(store);
    let scan = recovery.scan();
    let repair = scan
        .findings
        .iter()
        .find_map(|finding| match finding {
            Finding::ConfigDrift { repair, .. } => repair.clone(),
            _ => None,
        })
        .expect("drift finding with a repair");
    let plan = recovery.plan(&[repair]).unwrap();
    let result = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(result.status, RunStatus::Verified, "{result}");
    assert_eq!(theme(&backend), Some(SettingValue::String("sky".into())));
    assert!(recovery.scan().is_healthy());
}

#[test]
fn invalid_value_is_repaired_with_settings_reset_and_verified() {
    let (backend, store) = setup();
    backend
        .0
        .borrow_mut()
        .values
        .insert("search.max_results".into(), SettingValue::Integer(9999));
    let mut recovery = engine(store);
    let scan = recovery.scan();
    let repair = scan
        .findings
        .iter()
        .find_map(|finding| match finding {
            Finding::ConfigInvalid { key, repair, .. } if key == "search.max_results" => {
                repair.clone()
            }
            _ => None,
        })
        .expect("invalid value with a reset repair");
    // No value was ever recorded for this key, so re-applying has nothing to offer.
    assert!(matches!(
        recovery.plan(&[RecoveryRequest::ReapplyRecorded {
            source: "settings".into(),
            key: "search.max_results".into(),
        }]),
        Err(PlanError::NothingToDo(_))
    ));
    let plan = recovery.plan(&[repair]).unwrap();
    assert_eq!(backend.0.borrow().writes, 0, "planning never writes");
    let result = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(result.status, RunStatus::Verified, "{result}");
    assert_eq!(
        backend.0.borrow().values.get("search.max_results"),
        Some(&SettingValue::Integer(20))
    );
    assert!(recovery.scan().is_healthy());
}

#[test]
fn reset_that_the_backend_ignores_is_not_verified() {
    let (backend, store) = setup();
    {
        let mut state = backend.0.borrow_mut();
        state
            .values
            .insert("search.max_results".into(), SettingValue::Integer(-3));
        state.ignore_writes = true;
    }
    let mut recovery = engine(store);
    let plan = recovery
        .plan(&[RecoveryRequest::ResetToDefault {
            source: "settings".into(),
            key: "search.max_results".into(),
        }])
        .unwrap();
    let result = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(result.status, RunStatus::Failed, "{result}");
    assert!(matches!(
        result.steps[0].outcome,
        StepOutcome::NotVerified { .. }
    ));
}

#[test]
fn privileged_reset_needs_privilege_consent() {
    let (backend, store) = setup();
    backend
        .0
        .borrow_mut()
        .values
        .insert("monitor.sample_ms".into(), SettingValue::Integer(5));
    let mut recovery = engine(store);
    let plan = recovery
        .plan(&[RecoveryRequest::ResetToDefault {
            source: "settings".into(),
            key: "monitor.sample_ms".into(),
        }])
        .unwrap();
    assert!(plan.needs_privilege());
    let refused = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(refused.status, RunStatus::Refused);
    assert_eq!(backend.0.borrow().writes, 0);
    let result = recovery.execute(&plan, &Confirmation::for_plan(&plan).with_privilege());
    assert_eq!(result.status, RunStatus::Verified, "{result}");
}

#[test]
fn backend_that_ignores_writes_is_caught() {
    let (backend, mut store) = setup();
    let change_id = store
        .set("appearance.theme", "sky".into(), Consent::NotGranted)
        .unwrap()
        .change_id
        .unwrap();
    backend.0.borrow_mut().ignore_writes = true;
    let mut recovery = engine(store);
    let plan = recovery.plan(&[revert(change_id)]).unwrap();
    let result = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(result.status, RunStatus::Failed, "{result}");
    assert!(matches!(
        result.steps[0].outcome,
        StepOutcome::NotVerified { .. }
    ));
    assert_eq!(theme(&backend), Some(SettingValue::String("sky".into())));
}

#[test]
fn privileged_setting_goes_through_settings_consent() {
    let (backend, mut store) = setup();
    let change_id = store
        .set(
            "monitor.sample_ms",
            SettingValue::Integer(500),
            Consent::Granted,
        )
        .unwrap()
        .change_id
        .unwrap();
    let mut recovery = engine(store);
    let plan = recovery.plan(&[revert(change_id)]).unwrap();
    assert!(plan.needs_privilege());
    let refused = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(refused.status, RunStatus::Refused);
    let writes = backend.0.borrow().writes;
    let result = recovery.execute(&plan, &Confirmation::for_plan(&plan).with_privilege());
    assert_eq!(result.status, RunStatus::Verified, "{result}");
    assert_eq!(backend.0.borrow().writes, writes + 1);
    assert_eq!(
        backend.0.borrow().values.get("monitor.sample_ms"),
        Some(&SettingValue::Integer(1000))
    );
}

#[test]
fn settings_history_records_recovery_as_an_undo() {
    let (_backend, mut store) = setup();
    let first = store
        .set("appearance.theme", "sky".into(), Consent::NotGranted)
        .unwrap()
        .change_id
        .unwrap();
    let mut history = SettingsHistory::new(store);
    let changes = history.changes().unwrap();
    history
        .revert(&changes[0], PrivilegeConsent::NotGranted)
        .unwrap();
    let records = history.store().history();
    assert_eq!(records.len(), 2);
    assert_eq!(records[1].kind, ChangeKind::Undo);
    assert_eq!(records[1].undoes, Some(first));
    assert_eq!(
        history.read("appearance.theme").unwrap().value,
        Value::Text("paper".into())
    );
}
