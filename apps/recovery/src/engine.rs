use crate::journal::{Journal, JournalEntry, JournalError, JOURNAL_FORMAT};
use crate::model::{ChangeKind, Expected, Observation};
use crate::plan::{Action, Confirmation, Plan, PlanError, RecoveryRequest, Step};
use crate::report::{
    InterruptedCheck, RecoveryReport, Refusal, RunStatus, StepOutcome, StepReport,
};
use crate::scan::{Finding, HealthReport};
use crate::sources::{ConfigHistory, PrivilegeConsent, ReleaseStore, SourceError};
use std::collections::BTreeSet;

/// The recovery engine. It only knows the [`ConfigHistory`] and
/// [`ReleaseStore`] traits, so it never touches another app's files.
pub struct Recovery<J: Journal> {
    configs: Vec<Box<dyn ConfigHistory>>,
    releases: Vec<Box<dyn ReleaseStore>>,
    journal: J,
}

impl<J: Journal> Recovery<J> {
    pub fn new(journal: J) -> Self {
        Self {
            configs: Vec::new(),
            releases: Vec::new(),
            journal,
        }
    }

    pub fn add_config(&mut self, source: Box<dyn ConfigHistory>) {
        self.configs.push(source);
    }

    pub fn add_release_store(&mut self, store: Box<dyn ReleaseStore>) {
        self.releases.push(store);
    }

    pub fn with_config(mut self, source: Box<dyn ConfigHistory>) -> Self {
        self.add_config(source);
        self
    }

    pub fn with_release_store(mut self, store: Box<dyn ReleaseStore>) -> Self {
        self.add_release_store(store);
        self
    }

    pub fn journal(&self) -> &J {
        &self.journal
    }

    pub fn journal_mut(&mut self) -> &mut J {
        &mut self.journal
    }

    fn config(&mut self, name: &str) -> Option<&mut Box<dyn ConfigHistory>> {
        self.configs.iter_mut().find(|source| source.name() == name)
    }

    fn store(&mut self, application: &str) -> Option<&mut Box<dyn ReleaseStore>> {
        self.releases
            .iter_mut()
            .find(|store| store.application() == application)
    }

    /// Integrity check of every source and of the journal. Read-only.
    pub fn scan(&mut self) -> HealthReport {
        let mut report = HealthReport::default();
        for source in &mut self.configs {
            scan_config(source.as_mut(), &mut report);
        }
        for store in &mut self.releases {
            scan_releases(store.as_mut(), &mut report);
        }
        match self.journal.read() {
            Ok(contents) => {
                for (line, error) in &contents.corrupt {
                    report.findings.push(Finding::JournalCorrupt {
                        line: *line,
                        error: error.clone(),
                    });
                }
                for (plan, step, action, expected) in contents.interrupted() {
                    report.findings.push(Finding::InterruptedStep {
                        plan,
                        step,
                        action,
                        expected,
                    });
                }
            }
            Err(error) => report.findings.push(Finding::JournalUnreadable {
                error: error.to_string(),
            }),
        }
        report
    }

    /// Build a plan from the current state. Read-only.
    pub fn plan(&mut self, requests: &[RecoveryRequest]) -> Result<Plan, PlanError> {
        if requests.is_empty() {
            return Err(PlanError::Empty);
        }
        let mut steps = Vec::new();
        let mut subjects = BTreeSet::new();
        for request in requests {
            let step = self.plan_one(request)?;
            let (is_config, owner, key) = step.action.subject();
            let subject = if is_config {
                format!("{owner} {key}")
            } else {
                owner.to_owned()
            };
            if !subjects.insert(subject.clone()) {
                return Err(PlanError::DuplicateSubject(subject));
            }
            steps.push(step);
        }
        Ok(Plan::new(steps))
    }

    fn plan_one(&mut self, request: &RecoveryRequest) -> Result<Step, PlanError> {
        match request {
            RecoveryRequest::RevertConfigChange { source, change_id } => {
                let name = source.clone();
                let config = self
                    .config(source)
                    .ok_or_else(|| PlanError::UnknownSource(name.clone()))?;
                let wrap = |error| PlanError::Source {
                    source: name.clone(),
                    error,
                };
                let changes = config.changes().map_err(wrap)?;
                let change = changes
                    .iter()
                    .find(|change| change.id == *change_id)
                    .cloned()
                    .ok_or_else(|| PlanError::UnknownChange {
                        source: name.clone(),
                        change_id: *change_id,
                    })?;
                let undone = changes.iter().any(|other| {
                    other.kind == ChangeKind::Undo
                        && other.undoes == Some(change.id)
                        && other.applied == other.requested
                });
                if undone {
                    return Err(PlanError::AlreadyUndone {
                        source: name,
                        change_id: *change_id,
                    });
                }
                let now = config.read(&change.key).map_err(wrap)?;
                if now.value != change.applied {
                    return Err(PlanError::Conflict {
                        source: name,
                        key: change.key,
                        expected: change.applied,
                        actual: now.value,
                    });
                }
                if now.problem.is_some() && !config.can_overwrite_invalid() {
                    return Err(not_overwritable(&name, &change.key));
                }
                if now.problem.is_none() && now.value == change.previous {
                    return Err(PlanError::NothingToDo(format!(
                        "{name} {} is already {}",
                        change.key, change.previous
                    )));
                }
                let privileged = config.requires_privilege(&change.key).map_err(wrap)?;
                Ok(Step {
                    undo: format!("set {} back to {} in {name}", change.key, now.value),
                    precondition: Observation::from_config(&now),
                    expected: Expected::Config {
                        source: name.clone(),
                        key: change.key.clone(),
                        value: change.previous.clone(),
                    },
                    privileged,
                    action: Action::RevertConfigChange {
                        source: name,
                        change_id: change.id,
                        key: change.key,
                        restore: change.previous,
                    },
                })
            }
            RecoveryRequest::ReapplyRecorded { source, key } => {
                let name = source.clone();
                let config = self
                    .config(source)
                    .ok_or_else(|| PlanError::UnknownSource(name.clone()))?;
                let wrap = |error| PlanError::Source {
                    source: name.clone(),
                    error,
                };
                let recorded = config.recorded(key).map_err(wrap)?.ok_or_else(|| {
                    PlanError::NothingToDo(format!("{name} has no recorded value for {key}"))
                })?;
                let now = config.read(key).map_err(wrap)?;
                if now.problem.is_none() && now.value == recorded {
                    return Err(PlanError::NothingToDo(format!(
                        "{name} {key} already matches its recorded value"
                    )));
                }
                if now.problem.is_some() && !config.can_overwrite_invalid() {
                    return Err(not_overwritable(&name, key));
                }
                let privileged = config.requires_privilege(key).map_err(wrap)?;
                Ok(Step {
                    undo: format!("set {key} back to {} in {name}", now.value),
                    precondition: Observation::from_config(&now),
                    expected: Expected::Config {
                        source: name.clone(),
                        key: key.clone(),
                        value: recorded.clone(),
                    },
                    privileged,
                    action: Action::ReapplyRecorded {
                        source: name,
                        key: key.clone(),
                        value: recorded,
                    },
                })
            }
            RecoveryRequest::ResetToDefault { source, key } => {
                let name = source.clone();
                let config = self
                    .config(source)
                    .ok_or_else(|| PlanError::UnknownSource(name.clone()))?;
                let wrap = |error| PlanError::Source {
                    source: name.clone(),
                    error,
                };
                let default = config.default_value(key).map_err(wrap)?;
                let now = config.read(key).map_err(wrap)?;
                if now.problem.is_none() && now.value == default {
                    return Err(PlanError::NothingToDo(format!(
                        "{name} {key} is already at its default"
                    )));
                }
                if now.problem.is_some() && !config.can_reset_invalid() {
                    return Err(not_overwritable(&name, key));
                }
                let privileged = config.requires_privilege(key).map_err(wrap)?;
                Ok(Step {
                    undo: format!("set {key} back to {} in {name}", now.value),
                    precondition: Observation::from_config(&now),
                    expected: Expected::Config {
                        source: name.clone(),
                        key: key.clone(),
                        value: default.clone(),
                    },
                    privileged,
                    action: Action::ResetToDefault {
                        source: name,
                        key: key.clone(),
                        value: default,
                    },
                })
            }
            RecoveryRequest::RollbackRelease { application, to } => {
                let app = application.clone();
                let store = self
                    .store(application)
                    .ok_or_else(|| PlanError::UnknownSource(app.clone()))?;
                let active = store.active().map_err(|error| {
                    PlanError::NotSupported(format!(
                        "{app} active release does not verify ({error}); ask for a repair instead"
                    ))
                })?;
                let retained = store.retained().map_err(|error| PlanError::Source {
                    source: app.clone(),
                    error,
                })?;
                let target = match to {
                    Some(release_id) => {
                        let entry = retained
                            .iter()
                            .find(|release| &release.release_id == release_id)
                            .ok_or_else(|| {
                                PlanError::NoCandidate(format!(
                                    "{app} has no retained release {release_id}"
                                ))
                            })?;
                        let target = entry.signed().ok_or_else(|| {
                            PlanError::NoCandidate(format!(
                                "{app} release {release_id} is not usable: {}",
                                entry.problem.clone().unwrap_or_default()
                            ))
                        })?;
                        if target.release_id == active.release_id {
                            return Err(PlanError::NothingToDo(format!(
                                "{app} release {target} is already active"
                            )));
                        }
                        target
                    }
                    None => {
                        let position = retained
                            .iter()
                            .position(|release| release.release_id == active.release_id)
                            .ok_or_else(|| {
                                PlanError::NoCandidate(format!(
                                    "{app} active release is not among the retained releases"
                                ))
                            })?;
                        retained[..position]
                            .iter()
                            .rev()
                            .find_map(|release| release.signed())
                            .ok_or_else(|| {
                                PlanError::NoCandidate(format!(
                                    "{app} has no older signed release retained"
                                ))
                            })?
                    }
                };
                Ok(Step {
                    undo: format!("roll {app} forward again to {active}"),
                    precondition: Observation::ActiveRelease(active),
                    expected: Expected::ActiveRelease {
                        application: app.clone(),
                        one_of: vec![target.clone()],
                    },
                    privileged: false,
                    action: Action::RollbackRelease {
                        application: app,
                        target,
                    },
                })
            }
            RecoveryRequest::RepairRelease { application } => {
                let app = application.clone();
                let store = self
                    .store(application)
                    .ok_or_else(|| PlanError::UnknownSource(app.clone()))?;
                let error = match store.active() {
                    Ok(active) => {
                        return Err(PlanError::NothingToDo(format!(
                            "{app} active release {active} verifies; nothing to repair"
                        )))
                    }
                    Err(error) => error,
                };
                let retained = store.retained().map_err(|error| PlanError::Source {
                    source: app.clone(),
                    error,
                })?;
                let candidates: Vec<_> = retained
                    .iter()
                    .rev()
                    .filter_map(|release| release.signed())
                    .collect();
                if candidates.is_empty() {
                    return Err(PlanError::NoCandidate(format!(
                        "{app} has no retained signed release to repair from"
                    )));
                }
                Ok(Step {
                    undo: "the broken release stays on disk; nothing is deleted".to_owned(),
                    precondition: Observation::ReleaseUnverified(error.message),
                    expected: Expected::ActiveRelease {
                        application: app.clone(),
                        one_of: candidates.clone(),
                    },
                    privileged: false,
                    action: Action::RepairRelease {
                        application: app,
                        candidates,
                    },
                })
            }
        }
    }

    /// Fresh read of a step's subject. Release verification failures are an
    /// observation (`ReleaseUnverified`), not a read error.
    fn observe(&mut self, expected: &Expected) -> Result<Observation, String> {
        match expected {
            Expected::Config { source, key, .. } => {
                let config = self
                    .config(source)
                    .ok_or_else(|| format!("unknown source {source}"))?;
                config
                    .read(key)
                    .map(|read| Observation::from_config(&read))
                    .map_err(|error| error.to_string())
            }
            Expected::ActiveRelease { application, .. } => {
                let store = self
                    .store(application)
                    .ok_or_else(|| format!("unknown application {application}"))?;
                Ok(observe_release(store.as_mut()))
            }
        }
    }

    /// Execute a confirmed plan, verifying every step by a fresh read.
    pub fn execute(&mut self, plan: &Plan, confirmation: &Confirmation) -> RecoveryReport {
        let fingerprint = plan.fingerprint_hex();
        let mut steps: Vec<StepReport> = plan
            .steps()
            .iter()
            .map(|step| StepReport {
                description: step.action.to_string(),
                expected: step.expected.clone(),
                outcome: StepOutcome::NotAttempted,
                attempts: Vec::new(),
            })
            .collect();
        let refuse = |refusal: Refusal, steps: Vec<StepReport>| RecoveryReport {
            plan: fingerprint.clone(),
            status: RunStatus::Refused,
            refusal: Some(refusal),
            steps,
            journal_errors: Vec::new(),
        };

        if !plan.is_intact() {
            return refuse(Refusal::PlanAltered, steps);
        }
        if !confirmation.matches(plan) {
            return refuse(Refusal::ConfirmationMismatch, steps);
        }
        if plan.needs_privilege() && confirmation.privilege() != PrivilegeConsent::Granted {
            return refuse(Refusal::PrivilegeNotGranted, steps);
        }
        for step in plan.steps() {
            let known = match &step.expected {
                Expected::Config { source, .. } => self.config(source).is_some(),
                Expected::ActiveRelease { application, .. } => self.store(application).is_some(),
            };
            if !known {
                let (_, owner, _) = step.action.subject();
                return refuse(Refusal::UnknownSource(owner.to_owned()), steps);
            }
        }
        for (index, step) in plan.steps().iter().enumerate() {
            let now = self.observe(&step.expected);
            let same =
                matches!(&now, Ok(observation) if observation.same_state(&step.precondition));
            if !same {
                return refuse(
                    Refusal::StalePlan {
                        step: index,
                        planned: step.precondition.clone(),
                        now,
                    },
                    steps,
                );
            }
        }

        let mut journal_errors = Vec::new();
        let mut journal_refusal = None;
        for (index, step) in plan.steps().iter().enumerate() {
            let intent = JournalEntry::Intent {
                format: JOURNAL_FORMAT.to_owned(),
                plan: fingerprint.clone(),
                step: index,
                action: step.action.to_string(),
                expected: step.expected.clone(),
            };
            if let Err(error) = self.journal.append(&intent) {
                if index == 0 {
                    journal_refusal = Some(Refusal::JournalUnavailable(error.to_string()));
                }
                journal_errors.push(format!(
                    "could not record step {} before acting, so it was not attempted: {error}",
                    index + 1
                ));
                break;
            }
            let (outcome, attempts) = self.run_step(step, confirmation.privilege());
            let record = JournalEntry::Outcome {
                format: JOURNAL_FORMAT.to_owned(),
                plan: fingerprint.clone(),
                step: index,
                outcome: outcome.label().to_owned(),
                observed: outcome.observed().map(ToString::to_string),
            };
            if let Err(error) = self.journal.append(&record) {
                journal_errors.push(format!(
                    "could not record the result of step {}: {error}",
                    index + 1
                ));
            }
            let verified = outcome.is_verified();
            steps[index].outcome = outcome;
            steps[index].attempts = attempts;
            if !verified {
                break;
            }
        }

        let verified = steps
            .iter()
            .filter(|step| step.outcome.is_verified())
            .count();
        let status = if steps
            .iter()
            .any(|step| matches!(step.outcome, StepOutcome::StateUnknown { .. }))
        {
            RunStatus::StateUnknown
        } else if verified == steps.len() {
            RunStatus::Verified
        } else if verified > 0 {
            RunStatus::Partial
        } else if journal_refusal.is_some() {
            RunStatus::Refused
        } else {
            RunStatus::Failed
        };
        RecoveryReport {
            plan: fingerprint,
            status,
            refusal: journal_refusal,
            steps,
            journal_errors,
        }
    }

    fn run_step(&mut self, step: &Step, privilege: PrivilegeConsent) -> (StepOutcome, Vec<String>) {
        match &step.action {
            Action::RevertConfigChange {
                source,
                change_id,
                key,
                ..
            } => {
                let config = self.config(source).expect("checked before execution");
                let result = config
                    .changes()
                    .and_then(|changes| {
                        changes
                            .into_iter()
                            .find(|change| change.id == *change_id)
                            .ok_or_else(|| {
                                SourceError::new(format!(
                                    "change #{change_id} is no longer in the history"
                                ))
                            })
                    })
                    .and_then(|change| config.revert(&change, privilege));
                let observed = config
                    .read(key)
                    .map(|read| Observation::from_config(&read))
                    .map_err(|error| error.to_string());
                (judge(step, result.err(), observed), Vec::new())
            }
            Action::ReapplyRecorded { source, key, value } => {
                let config = self.config(source).expect("checked before execution");
                let result = config.write(key, value, privilege);
                let observed = config
                    .read(key)
                    .map(|read| Observation::from_config(&read))
                    .map_err(|error| error.to_string());
                (judge(step, result.err(), observed), Vec::new())
            }
            Action::ResetToDefault { source, key, .. } => {
                let config = self.config(source).expect("checked before execution");
                let result = config.reset_to_default(key, privilege);
                let observed = config
                    .read(key)
                    .map(|read| Observation::from_config(&read))
                    .map_err(|error| error.to_string());
                (judge(step, result.err(), observed), Vec::new())
            }
            Action::RollbackRelease {
                application,
                target,
            } => {
                let store = self.store(application).expect("checked before execution");
                let result = store.activate(&target.release_id);
                let observed = observe_release(store.as_mut());
                (judge(step, result.err(), Ok(observed)), Vec::new())
            }
            Action::RepairRelease {
                application,
                candidates,
            } => {
                let store = self.store(application).expect("checked before execution");
                repair_release(store.as_mut(), step, candidates)
            }
        }
    }

    /// Re-read every step the journal shows as interrupted and append a
    /// closing line saying whether it took effect. Changes nothing else.
    pub fn verify_interrupted(&mut self) -> Result<Vec<InterruptedCheck>, JournalError> {
        let contents = self.journal.read()?;
        let mut checks = Vec::new();
        for (plan, step, action, expected) in contents.interrupted() {
            let observed = self.observe(&expected);
            let took_effect = observed
                .as_ref()
                .map(|observation| expected.is_met_by(observation))
                .map_err(Clone::clone);
            let label = match &took_effect {
                Ok(true) => "checked_after_interruption: took effect",
                Ok(false) => "checked_after_interruption: did not take effect",
                Err(_) => "checked_after_interruption: state unknown",
            };
            self.journal.append(&JournalEntry::Outcome {
                format: JOURNAL_FORMAT.to_owned(),
                plan: plan.clone(),
                step,
                outcome: label.to_owned(),
                observed: observed.as_ref().ok().map(ToString::to_string),
            })?;
            checks.push(InterruptedCheck {
                plan,
                step,
                action,
                expected,
                took_effect,
                observed: observed.ok(),
            });
        }
        Ok(checks)
    }
}

fn not_overwritable(source: &str, key: &str) -> PlanError {
    PlanError::NotSupported(format!(
        "{source} cannot write over the current invalid value of {key}; it has to be fixed in {source} itself"
    ))
}

fn observe_release(store: &mut dyn ReleaseStore) -> Observation {
    match store.active() {
        Ok(active) => Observation::ActiveRelease(active),
        Err(error) => Observation::ReleaseUnverified(error.message),
    }
}

/// Decide a step's outcome from a fresh read only.
fn judge(
    step: &Step,
    source_error: Option<SourceError>,
    observed: Result<Observation, String>,
) -> StepOutcome {
    let source_error = source_error.map(|error| error.message);
    match observed {
        Err(read_error) => StepOutcome::StateUnknown {
            read_error,
            source_error,
        },
        Ok(observed) if step.expected.is_met_by(&observed) => StepOutcome::Verified {
            observed,
            source_error,
        },
        Ok(observed) if observed.same_state(&step.precondition) => match source_error {
            Some(source_error) => StepOutcome::Unchanged {
                observed,
                source_error,
            },
            None => StepOutcome::NotVerified {
                observed,
                source_error: None,
                note: "the source reported success but nothing changed".to_owned(),
            },
        },
        Ok(observed) => StepOutcome::NotVerified {
            observed,
            source_error,
            note: "the result is not what the plan expected".to_owned(),
        },
    }
}

fn repair_release(
    store: &mut dyn ReleaseStore,
    step: &Step,
    candidates: &[crate::model::ReleaseRef],
) -> (StepOutcome, Vec<String>) {
    let mut attempts = Vec::new();
    let mut refusals = Vec::new();
    let mut false_success = false;
    for candidate in candidates {
        let result = store.activate(&candidate.release_id);
        let observed = observe_release(store);
        if step.expected.is_met_by(&observed) {
            match &result {
                Ok(()) => attempts.push(format!("{candidate}: activated and verified")),
                Err(error) => attempts.push(format!(
                    "{candidate}: verified active, although the source reported: {error}"
                )),
            }
            return (
                StepOutcome::Verified {
                    observed,
                    source_error: result.err().map(|error| error.message),
                },
                attempts,
            );
        }
        match (&result, &observed) {
            (_, Observation::ActiveRelease(other)) => {
                attempts.push(format!(
                    "{candidate}: the active release became {other}, which is not a planned candidate"
                ));
                return (
                    StepOutcome::NotVerified {
                        observed,
                        source_error: result.err().map(|error| error.message),
                        note: "an unplanned release became active".to_owned(),
                    },
                    attempts,
                );
            }
            (Err(error), _) => {
                attempts.push(format!("{candidate}: refused ({error}); still unverified"));
                refusals.push(format!("{candidate}: {error}"));
            }
            (Ok(()), _) => {
                attempts.push(format!(
                    "{candidate}: reported success but the active release still does not verify"
                ));
                false_success = true;
            }
        }
    }
    let observed = observe_release(store);
    if false_success {
        (
            StepOutcome::NotVerified {
                observed,
                source_error: None,
                note: "the source reported success but no candidate verified afterwards".to_owned(),
            },
            attempts,
        )
    } else {
        (
            StepOutcome::Unchanged {
                observed,
                source_error: format!("no candidate could be activated: {}", refusals.join("; ")),
            },
            attempts,
        )
    }
}

fn scan_config(source: &mut dyn ConfigHistory, report: &mut HealthReport) {
    let name = source.name().to_owned();
    let keys = match source.keys() {
        Ok(keys) => keys,
        Err(error) => {
            report.findings.push(Finding::SourceUnavailable {
                source: name,
                error: error.message,
            });
            return;
        }
    };
    let can_reset = source.can_reset_invalid();
    for key in keys {
        let read = match source.read(&key) {
            Ok(read) => read,
            Err(error) => {
                report.findings.push(Finding::SourceUnavailable {
                    source: format!("{name} {key}"),
                    error: error.message,
                });
                continue;
            }
        };
        report.settings_checked += 1;
        if let Some(problem) = read.problem {
            report.findings.push(Finding::ConfigInvalid {
                source: name.clone(),
                key: key.clone(),
                value: read.value,
                problem,
                repair: can_reset.then(|| RecoveryRequest::ResetToDefault {
                    source: name.clone(),
                    key: key.clone(),
                }),
            });
            continue;
        }
        match source.recorded(&key) {
            Ok(Some(recorded)) if recorded != read.value => {
                report.findings.push(Finding::ConfigDrift {
                    source: name.clone(),
                    key: key.clone(),
                    recorded,
                    actual: read.value,
                    repair: Some(RecoveryRequest::ReapplyRecorded {
                        source: name.clone(),
                        key: key.clone(),
                    }),
                });
            }
            Ok(_) => {}
            Err(error) => report.findings.push(Finding::SourceUnavailable {
                source: format!("{name} {key}"),
                error: error.message,
            }),
        }
    }
    match source.changes() {
        Ok(changes) => {
            let mut latest: Vec<&crate::model::ConfigChange> = Vec::new();
            for change in &changes {
                latest.retain(|other| other.key != change.key);
                latest.push(change);
            }
            for change in latest {
                if change.applied != change.requested {
                    report.findings.push(Finding::ConfigChangeNotApplied {
                        source: name.clone(),
                        change_id: change.id,
                        key: change.key.clone(),
                        requested: change.requested.clone(),
                        applied: change.applied.clone(),
                    });
                }
            }
        }
        Err(error) => report.findings.push(Finding::SourceUnavailable {
            source: name,
            error: error.message,
        }),
    }
}

fn scan_releases(store: &mut dyn ReleaseStore, report: &mut HealthReport) {
    let application = store.application().to_owned();
    report.releases_checked += 1;
    let retained = match store.retained() {
        Ok(retained) => retained,
        Err(error) => {
            report.findings.push(Finding::SourceUnavailable {
                source: application.clone(),
                error: error.message,
            });
            Vec::new()
        }
    };
    for release in &retained {
        if release.signed().is_none() {
            report.findings.push(Finding::RetainedReleaseInvalid {
                application: application.clone(),
                release_id: release.release_id.clone(),
                problem: release
                    .problem
                    .clone()
                    .unwrap_or_else(|| "no verified version".to_owned()),
            });
        }
    }
    if let Err(error) = store.active() {
        let repairable = retained.iter().any(|release| release.signed().is_some());
        report.findings.push(Finding::ReleaseUnverified {
            application: application.clone(),
            error: error.message,
            repair: repairable.then_some(RecoveryRequest::RepairRelease { application }),
        });
    }
}
