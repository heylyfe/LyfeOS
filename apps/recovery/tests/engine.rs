mod support;

use recovery::{
    Confirmation, FileJournal, Finding, Journal, JournalEntry, MemoryJournal, Observation,
    PlanError, Recovery, RecoveryRequest, Refusal, RunStatus, StepOutcome, Value,
};
use support::{id, ActivateMode, FakeConfig, FakeReleases, WriteMode};

const APP: &str = "Explorer";

fn config() -> FakeConfig {
    FakeConfig::new("settings")
        .key("appearance.theme", Value::Text("paper".into()))
        .key("search.max_results", Value::Integer(20))
        .key("clipboard.enabled", Value::Bool(true))
}

fn engine(config: &FakeConfig, releases: &FakeReleases) -> Recovery<MemoryJournal> {
    Recovery::new(MemoryJournal::new())
        .with_config(Box::new(config.clone()))
        .with_release_store(Box::new(releases.clone()))
}

fn releases() -> FakeReleases {
    FakeReleases::new(APP, &["1.0.0", "1.1.0", "1.2.0"])
}

fn revert(change_id: u64) -> RecoveryRequest {
    RecoveryRequest::RevertConfigChange {
        source: "settings".into(),
        change_id,
    }
}

fn reset(key: &str) -> RecoveryRequest {
    RecoveryRequest::ResetToDefault {
        source: "settings".into(),
        key: key.into(),
    }
}

fn rollback() -> RecoveryRequest {
    RecoveryRequest::RollbackRelease {
        application: APP.into(),
        to: None,
    }
}

fn repair() -> RecoveryRequest {
    RecoveryRequest::RepairRelease {
        application: APP.into(),
    }
}

// ---------------------------------------------------------------- scan

#[test]
fn healthy_system_scans_clean() {
    let config = config();
    config.change("appearance.theme", Value::Text("sky".into()));
    let releases = releases();
    let report = engine(&config, &releases).scan();
    assert!(report.is_healthy(), "{:?}", report.findings);
    assert_eq!(report.settings_checked, 3);
    assert_eq!(report.releases_checked, 1);
}

#[test]
fn scan_reports_every_kind_of_corrupted_state() {
    let config = config();
    config.change("appearance.theme", Value::Text("sky".into()));
    config.set_raw("appearance.theme", Value::Text("ink".into())); // drift
    config.set_raw("search.max_results", Value::Integer(500)); // invalid
    {
        // A change whose read-back differed from the request.
        let mut state = config.state.borrow_mut();
        state.history.push(recovery::ConfigChange {
            id: 2,
            key: "clipboard.enabled".into(),
            kind: recovery::ChangeKind::Set,
            previous: Value::Bool(true),
            requested: Value::Bool(false),
            applied: Value::Bool(true),
            undoes: None,
        });
    }
    let releases = releases();
    releases.corrupt(2);
    releases.unsign(0);
    let mut recovery = engine(&config, &releases);
    recovery
        .journal_mut()
        .push_raw_line("{\"entry\":\"intent\",\"format\":\"recov"); // truncated

    let report = recovery.scan();
    let has = |predicate: &dyn Fn(&Finding) -> bool| report.findings.iter().any(predicate);
    assert!(has(
        &|f| matches!(f, Finding::ConfigDrift { key, repair: Some(_), .. } if key == "appearance.theme")
    ));
    assert!(has(
        &|f| matches!(f, Finding::ConfigInvalid { key, repair: Some(_), .. } if key == "search.max_results")
    ));
    assert!(has(&|f| matches!(
        f,
        Finding::ConfigChangeNotApplied { change_id: 2, .. }
    )));
    assert!(has(&|f| matches!(
        f,
        Finding::ReleaseUnverified {
            repair: Some(RecoveryRequest::RepairRelease { .. }),
            ..
        }
    )));
    assert!(has(
        &|f| matches!(f, Finding::RetainedReleaseInvalid { release_id, .. } if *release_id == id("1"))
    ));
    assert!(has(&|f| matches!(
        f,
        Finding::JournalCorrupt { line: 1, .. }
    )));
    assert_eq!(report.findings.len(), 6, "{:#?}", report.findings);
    // Scanning never writes.
    assert_eq!(config.writes(), 0);
    assert_eq!(releases.activations(), 0);
}

#[test]
fn invalid_value_gets_no_repair_when_source_cannot_overwrite_it() {
    let config = config();
    config.state.borrow_mut().can_overwrite_invalid = false;
    config.set_raw("search.max_results", Value::Integer(-4));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let report = recovery.scan();
    assert!(report
        .findings
        .iter()
        .any(|finding| matches!(finding, Finding::ConfigInvalid { repair: None, .. })));
    assert!(matches!(
        recovery.plan(&[reset("search.max_results")]),
        Err(PlanError::NotSupported(_))
    ));
}

#[test]
fn unreadable_sources_are_reported_not_skipped() {
    let config = config();
    config
        .state
        .borrow_mut()
        .unreadable
        .insert("clipboard.enabled".into());
    let releases = releases();
    releases.state.borrow_mut().list_fails = true;
    let report = engine(&config, &releases).scan();
    assert_eq!(
        report
            .findings
            .iter()
            .filter(|finding| matches!(finding, Finding::SourceUnavailable { .. }))
            .count(),
        2
    );
}

// ---------------------------------------------------------------- happy paths

#[test]
fn revert_change_is_verified_and_journaled() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    let releases = releases();
    let mut recovery = engine(&config, &releases);

    let plan = recovery.plan(&[revert(change)]).unwrap();
    assert!(plan.summary().contains("Revert settings change #1"));
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));

    assert_eq!(report.status, RunStatus::Verified, "{report}");
    assert_eq!(
        config.value("appearance.theme"),
        Value::Text("paper".into())
    );
    let lines = recovery.journal().lines();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("\"entry\":\"intent\""));
    assert!(lines[1].contains("\"outcome\":\"verified\""));
    assert!(recovery.scan().is_healthy());
}

#[test]
fn rollback_to_previous_release_is_verified() {
    let config = config();
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[rollback()]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Verified, "{report}");
    assert_eq!(releases.active_id(), releases.reference(1).release_id);
}

#[test]
fn rollback_skips_unsigned_releases_and_honours_explicit_target() {
    let config = config();
    let releases = releases();
    releases.unsign(1);
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[rollback()]).unwrap();
    assert!(plan.steps()[0].expected.to_string().contains("1.0.0"));

    let explicit = RecoveryRequest::RollbackRelease {
        application: APP.into(),
        to: Some(releases.reference(1).release_id),
    };
    assert!(matches!(
        recovery.plan(&[explicit]),
        Err(PlanError::NoCandidate(_))
    ));
}

#[test]
fn repair_tries_candidates_newest_first_and_skips_broken_ones() {
    let config = config();
    let releases = releases();
    releases.corrupt(2); // active is broken
    releases.corrupt(1); // newest fallback is broken too
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[repair()]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Verified, "{report}");
    assert_eq!(releases.active_id(), id("1"));
    assert_eq!(report.steps[0].attempts.len(), 3, "{report}");
    assert!(report.steps[0].attempts[0].contains("refused"));
}

// ---------------------------------------------------------------- confirmation

#[test]
fn confirmation_for_another_plan_is_refused_without_writes() {
    let config = config();
    let first = config.change("appearance.theme", Value::Text("sky".into()));
    let second = config.change("search.max_results", Value::Integer(50));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let shown = recovery.plan(&[revert(first)]).unwrap();
    let other = recovery.plan(&[revert(second)]).unwrap();

    let report = recovery.execute(&other, &Confirmation::for_plan(&shown));
    assert_eq!(report.status, RunStatus::Refused);
    assert_eq!(report.refusal, Some(Refusal::ConfirmationMismatch));
    assert_eq!(config.writes(), 0);
    assert!(recovery.journal().lines().is_empty());
}

#[test]
fn confirmation_round_trips_as_hex_and_rejects_garbage() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[revert(change)]).unwrap();
    assert!(Confirmation::from_fingerprint_hex("zz").is_none());
    assert!(Confirmation::from_fingerprint_hex(&"g".repeat(64)).is_none());
    let mut tampered = plan.fingerprint_hex();
    tampered.replace_range(0..1, if tampered.starts_with('0') { "1" } else { "0" });
    let report = recovery.execute(
        &plan,
        &Confirmation::from_fingerprint_hex(&tampered).unwrap(),
    );
    assert_eq!(report.refusal, Some(Refusal::ConfirmationMismatch));

    let confirmation = Confirmation::from_fingerprint_hex(&plan.fingerprint_hex()).unwrap();
    assert_eq!(
        recovery.execute(&plan, &confirmation).status,
        RunStatus::Verified
    );
}

#[test]
fn plans_are_deterministic_and_differ_when_state_differs() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let first = recovery.plan(&[revert(change)]).unwrap();
    let again = recovery.plan(&[revert(change)]).unwrap();
    assert_eq!(first.fingerprint(), again.fingerprint());
    let both = recovery.plan(&[revert(change), rollback()]).unwrap();
    assert_ne!(first.fingerprint(), both.fingerprint());
}

#[test]
fn privileged_step_needs_privilege_consent() {
    let config = config();
    config
        .state
        .borrow_mut()
        .privileged
        .insert("clipboard.enabled".into());
    let change = config.change("clipboard.enabled", Value::Bool(false));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[revert(change)]).unwrap();
    assert!(plan.needs_privilege());
    assert!(plan.summary().contains("administrator"));

    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.refusal, Some(Refusal::PrivilegeNotGranted));
    assert_eq!(config.writes(), 0);

    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan).with_privilege());
    assert_eq!(report.status, RunStatus::Verified, "{report}");
}

#[test]
fn stale_plan_is_refused_before_any_write() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[rollback(), revert(change)]).unwrap();
    config.set_raw("appearance.theme", Value::Text("lavender".into()));

    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Refused);
    assert!(matches!(
        report.refusal,
        Some(Refusal::StalePlan { step: 1, .. })
    ));
    assert_eq!(releases.activations(), 0, "step 1 must not run either");
    assert_eq!(config.writes(), 0);
}

// ---------------------------------------------------------------- failure injection

#[test]
fn source_that_claims_success_but_changes_nothing_is_not_verified() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    config.mode("appearance.theme", WriteMode::LieOk);
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[revert(change)]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));

    assert_eq!(report.status, RunStatus::Failed);
    match &report.steps[0].outcome {
        StepOutcome::NotVerified { note, observed, .. } => {
            assert!(note.contains("reported success but nothing changed"));
            assert_eq!(
                observed,
                &Observation::Config {
                    value: Value::Text("sky".into()),
                    valid: true
                }
            );
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(report.to_string().contains("NOT VERIFIED"));
    assert!(recovery.journal().lines()[1].contains("not_verified"));
}

#[test]
fn rollback_that_does_not_restore_is_not_verified() {
    let config = config();
    let releases = releases();
    releases.mode(ActivateMode::LieOk);
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[rollback()]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Failed);
    assert!(matches!(
        report.steps[0].outcome,
        StepOutcome::NotVerified { .. }
    ));
    assert!(report.to_string().contains("1.2.0"), "{report}");
}

#[test]
fn rollback_that_lands_on_the_wrong_release_is_not_verified() {
    let config = config();
    let releases = releases();
    releases.mode(ActivateMode::Wrong(id("1")));
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[rollback()]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    match &report.steps[0].outcome {
        StepOutcome::NotVerified { observed, note, .. } => {
            assert!(note.contains("not what the plan expected"));
            assert_eq!(observed, &Observation::ActiveRelease(releases.reference(0)));
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn clamped_write_reports_the_value_really_stored() {
    let config = config();
    config.set_raw("search.max_results", Value::Integer(500));
    config.mode("search.max_results", WriteMode::Clamp(Value::Integer(100)));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[reset("search.max_results")]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    match &report.steps[0].outcome {
        StepOutcome::NotVerified { observed, .. } => assert_eq!(
            observed,
            &Observation::Config {
                value: Value::Integer(100),
                valid: true
            }
        ),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn error_after_applying_is_verified_and_keeps_the_error() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    config.mode("appearance.theme", WriteMode::ErrorButApply);
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[revert(change)]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Verified);
    match &report.steps[0].outcome {
        StepOutcome::Verified { source_error, .. } => {
            assert_eq!(
                source_error.as_deref(),
                Some("injected error after applying")
            )
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn refused_write_is_a_safe_failure() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    config.mode("appearance.theme", WriteMode::ErrorNoApply);
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[revert(change)]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Failed);
    assert!(matches!(
        report.steps[0].outcome,
        StepOutcome::Unchanged { .. }
    ));
    assert!(report.to_string().contains("FAILED SAFELY"));
}

#[test]
fn failed_re_read_means_state_unknown() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    config.mode("appearance.theme", WriteMode::BreakReads);
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[revert(change)]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::StateUnknown);
    assert!(matches!(
        report.steps[0].outcome,
        StepOutcome::StateUnknown { .. }
    ));
    assert!(report.to_string().contains("STATE UNKNOWN"));
}

#[test]
fn partial_repair_stops_at_the_first_unverified_step() {
    let config = config();
    let theme = config.change("appearance.theme", Value::Text("sky".into()));
    let results = config.change("search.max_results", Value::Integer(50));
    config.mode("search.max_results", WriteMode::LieOk);
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery
        .plan(&[revert(theme), revert(results), rollback()])
        .unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));

    assert_eq!(report.status, RunStatus::Partial, "{report}");
    assert!(report.steps[0].outcome.is_verified());
    assert!(matches!(
        report.steps[1].outcome,
        StepOutcome::NotVerified { .. }
    ));
    assert_eq!(report.steps[2].outcome, StepOutcome::NotAttempted);
    assert_eq!(releases.activations(), 0);
    // Step 1 is not undone behind the user's back.
    assert_eq!(
        config.value("appearance.theme"),
        Value::Text("paper".into())
    );
    let text = report.to_string();
    assert!(text.contains("PARTIAL") && text.contains("not attempted"));
}

#[test]
fn repair_with_every_candidate_broken_fails_safely() {
    let config = config();
    let releases = releases();
    for index in 0..3 {
        releases.corrupt(index);
    }
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[repair()]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Failed);
    assert!(matches!(
        report.steps[0].outcome,
        StepOutcome::Unchanged { .. }
    ));
    assert_eq!(report.steps[0].attempts.len(), 3);
}

#[test]
fn repair_with_a_lying_store_is_not_verified() {
    let config = config();
    let releases = releases();
    releases.corrupt(2);
    releases.mode(ActivateMode::LieOk);
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[repair()]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    match &report.steps[0].outcome {
        StepOutcome::NotVerified { note, .. } => assert!(note.contains("no candidate verified")),
        other => panic!("unexpected {other:?}"),
    }
}

// ---------------------------------------------------------------- planning rules

#[test]
fn conflicting_later_change_blocks_revert() {
    let config = config();
    let first = config.change("appearance.theme", Value::Text("sky".into()));
    config.change("appearance.theme", Value::Text("ink".into()));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    match recovery.plan(&[revert(first)]) {
        Err(PlanError::Conflict {
            expected, actual, ..
        }) => {
            assert_eq!(expected, Value::Text("sky".into()));
            assert_eq!(actual, Value::Text("ink".into()));
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn already_undone_and_unknown_changes_are_refused() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    config
        .state
        .borrow_mut()
        .history
        .push(recovery::ConfigChange {
            id: 2,
            key: "appearance.theme".into(),
            kind: recovery::ChangeKind::Undo,
            previous: Value::Text("sky".into()),
            requested: Value::Text("paper".into()),
            applied: Value::Text("paper".into()),
            undoes: Some(change),
        });
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    assert!(matches!(
        recovery.plan(&[revert(change)]),
        Err(PlanError::AlreadyUndone { .. })
    ));
    assert!(matches!(
        recovery.plan(&[revert(99)]),
        Err(PlanError::UnknownChange { .. })
    ));
    assert!(matches!(
        recovery.plan(&[RecoveryRequest::RevertConfigChange {
            source: "nope".into(),
            change_id: 1
        }]),
        Err(PlanError::UnknownSource(_))
    ));
    assert!(matches!(recovery.plan(&[]), Err(PlanError::Empty)));
}

#[test]
fn a_plan_touches_each_subject_once() {
    let config = config();
    config.set_raw("search.max_results", Value::Integer(500));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    assert!(matches!(
        recovery.plan(&[reset("search.max_results"), reset("search.max_results")]),
        Err(PlanError::DuplicateSubject(_))
    ));
    releases.corrupt(2);
    assert!(matches!(
        recovery.plan(&[rollback()]),
        Err(PlanError::NotSupported(_))
    ));
}

#[test]
fn nothing_to_do_is_not_a_plan() {
    let config = config();
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    assert!(matches!(
        recovery.plan(&[reset("appearance.theme")]),
        Err(PlanError::NothingToDo(_))
    ));
    assert!(matches!(
        recovery.plan(&[repair()]),
        Err(PlanError::NothingToDo(_))
    ));
}

// ---------------------------------------------------------------- journal

#[test]
fn journal_failure_before_acting_refuses_the_plan() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    recovery.journal_mut().fail_appends_after(0);
    let plan = recovery.plan(&[revert(change)]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Refused);
    assert!(matches!(
        report.refusal,
        Some(Refusal::JournalUnavailable(_))
    ));
    assert_eq!(config.writes(), 0);
}

#[test]
fn journal_failure_after_acting_is_reported_but_result_still_checked() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    recovery.journal_mut().fail_appends_after(1);
    let plan = recovery.plan(&[revert(change)]).unwrap();
    let report = recovery.execute(&plan, &Confirmation::for_plan(&plan));
    assert_eq!(report.status, RunStatus::Verified);
    assert_eq!(report.journal_errors.len(), 1);
    assert!(report.to_string().contains("Journal problem"));
}

#[test]
fn interrupted_step_is_found_and_checked_without_changing_anything() {
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    let plan = recovery.plan(&[revert(change)]).unwrap();
    // Simulate a crash: the intent was written, the change happened, the
    // outcome line never made it to disk.
    let step = &plan.steps()[0];
    recovery
        .journal_mut()
        .append(&JournalEntry::Intent {
            format: recovery::JOURNAL_FORMAT.into(),
            plan: plan.fingerprint_hex(),
            step: 0,
            action: step.action.to_string(),
            expected: step.expected.clone(),
        })
        .unwrap();
    config.set_raw("appearance.theme", Value::Text("paper".into()));
    config
        .state
        .borrow_mut()
        .recorded
        .insert("appearance.theme".into(), Value::Text("paper".into()));

    let scan = recovery.scan();
    assert!(scan
        .findings
        .iter()
        .any(|finding| matches!(finding, Finding::InterruptedStep { step: 0, .. })));
    let writes_before = config.writes();
    let checks = recovery.verify_interrupted().unwrap();
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0].took_effect, Ok(true));
    assert_eq!(config.writes(), writes_before);
    // The closing line clears the finding.
    assert!(recovery.scan().is_healthy());
}

#[test]
fn file_journal_survives_a_truncated_last_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recovery").join("journal.jsonl");
    let config = config();
    let change = config.change("appearance.theme", Value::Text("sky".into()));
    let releases = releases();
    let mut recovery = Recovery::new(FileJournal::new(&path))
        .with_config(Box::new(config.clone()))
        .with_release_store(Box::new(releases.clone()));
    let plan = recovery.plan(&[revert(change)]).unwrap();
    assert!(recovery
        .execute(&plan, &Confirmation::for_plan(&plan))
        .is_verified());

    let mut text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 2);
    text.push_str("{\"entry\":\"outcome\",\"form");
    std::fs::write(&path, text).unwrap();
    let mut journal = FileJournal::new(&path);
    let contents = journal.read().unwrap();
    assert_eq!(contents.entries.len(), 2);
    assert_eq!(contents.corrupt.len(), 1);
    assert_eq!(contents.corrupt[0].0, 3);
}

#[test]
fn unknown_journal_format_is_flagged() {
    let config = config();
    let releases = releases();
    let mut recovery = engine(&config, &releases);
    recovery.journal_mut().push_raw_line(
        r#"{"entry":"outcome","format":"recovery-journal-v9","plan":"x","step":0,"outcome":"verified","observed":null}"#,
    );
    let report = recovery.scan();
    assert!(matches!(
        report.findings.as_slice(),
        [Finding::JournalCorrupt { line: 1, .. }]
    ));
}

#[test]
fn file_journal_appends_after_a_torn_last_line_are_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    let mut journal = FileJournal::new(&path);
    let outcome = |step| JournalEntry::Outcome {
        format: recovery::JOURNAL_FORMAT.into(),
        plan: "p".into(),
        step,
        outcome: "verified".into(),
        observed: None,
    };
    journal.append(&outcome(0)).unwrap();
    // A crash mid-write leaves a line without its newline.
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("{\"entry\":\"outcome\",\"form");
    std::fs::write(&path, text).unwrap();

    journal.append(&outcome(1)).unwrap();
    let contents = journal.read().unwrap();
    assert_eq!(contents.entries, vec![outcome(0), outcome(1)]);
    assert_eq!(contents.corrupt.len(), 1);
}
