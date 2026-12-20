mod idea_common;

use automation_core::ideas::*;
use automation_core::{Action, ActionError, ActionOutput, ActionReportStatus, RunStatus};
use idea_common::{calls, core, idea_output, run_approved, text_input, Calls, Handler};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct FakeFingerprint {
    calls: Calls,
}

impl BackupFingerprint for FakeFingerprint {
    fn sha256(&self, path: &str) -> Result<String, IdeaError> {
        self.calls.lock().unwrap().push(format!("hash:{path}"));
        let byte = if path.contains("docs") { b'a' } else { b'b' };
        Ok((0..64).map(|_| byte as char).collect())
    }
}

#[derive(Clone)]
struct FakeSettingsMenu {
    models: Arc<Mutex<Vec<SettingsMenuModel>>>,
}

impl SettingsMenuAdapter for FakeSettingsMenu {
    fn present_backup_settings(&self, model: &SettingsMenuModel) -> Result<(), IdeaError> {
        self.models.lock().unwrap().push(model.clone());
        Ok(())
    }
}

fn version(id: &str, created_unix_ms: u64) -> BackupVersion {
    BackupVersion {
        id: id.to_owned(),
        path: format!("/example/backup/{id}"),
        created_unix_ms,
    }
}

fn enabled_settings() -> BackupSettings {
    BackupSettings {
        enabled: true,
        sources: vec!["/example/docs".to_owned(), "/example/photos".to_owned()],
        destination: "/example/backup".to_owned(),
        schedule: BackupSchedule::Daily {
            hour: 18,
            minute: 30,
        },
        keep_versions: 2,
    }
}

#[test]
fn scheduled_backups_are_default_off_and_settings_preview_is_explicit() {
    let settings = BackupSettings::default();
    assert!(!settings.enabled);
    let fingerprint_calls = calls();
    let fingerprints = FakeFingerprint {
        calls: Arc::clone(&fingerprint_calls),
    };
    let preview = BackupPlanner
        .preview(&settings, &version("new", 4), &[], &fingerprints)
        .unwrap();
    let message = match preview {
        BackupPreview::Disabled { message } => message,
        BackupPreview::Ready(_) => panic!("default settings must not produce a runnable plan"),
    };
    assert!(message.contains("OFF by default"));
    assert!(fingerprint_calls.lock().unwrap().is_empty());

    let menu = BackupPlanner.settings_menu(&settings, &message).unwrap();
    assert!(!menu.default_enabled);
    assert!(menu.approval_required);
    assert_eq!(menu.fields.len(), 5);
    assert_eq!(menu.fields[0].value, "false");
    assert!(menu.preview.contains("No folder will be copied"));
    let models = Arc::new(Mutex::new(Vec::new()));
    let adapter = FakeSettingsMenu {
        models: Arc::clone(&models),
    };
    adapter.present_backup_settings(&menu).unwrap();
    assert_eq!(models.lock().unwrap().as_slice(), &[menu]);
}

#[test]
fn enabled_backup_previews_hashes_and_exact_retention_before_approval() {
    let settings = enabled_settings();
    let existing = vec![version("v1", 1), version("v2", 2), version("v3", 3)];
    let fingerprint_calls = calls();
    let fingerprints = FakeFingerprint {
        calls: Arc::clone(&fingerprint_calls),
    };
    let ready = match BackupPlanner
        .preview(&settings, &version("new", 4), &existing, &fingerprints)
        .unwrap()
    {
        BackupPreview::Ready(ready) => ready,
        BackupPreview::Disabled { .. } => panic!("enabled settings produced disabled preview"),
    };
    assert_eq!(ready.copies.len(), 2);
    assert_eq!(
        ready
            .prune
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec!["v2", "v1"]
    );
    assert!(ready.destination_hash_verification_required);
    assert_eq!(ready.plan.actions.len(), 4);
    assert!(ready.preview.contains("No action has run"));
    assert!(ready.preview.contains("SHA-256"));
    assert!(ready.preview.contains("/example/backup/v2"));
    assert!(ready.preview.contains("/example/backup/v1"));
    assert_eq!(fingerprint_calls.lock().unwrap().len(), 2);

    let menu = BackupPlanner
        .settings_menu(&settings, &ready.preview)
        .unwrap();
    assert_eq!(menu.fields[1].value, "/example/docs, /example/photos");
    assert_eq!(menu.fields[2].value, "/example/backup");
    assert_eq!(menu.fields[3].value, "daily 18:30");
    assert_eq!(menu.fields[4].value, "2");

    let effect_calls = calls();
    let handler_calls = Arc::clone(&effect_calls);
    let handler: Arc<Handler> = Arc::new(move |action: Action| {
        match action.kind.as_str() {
            BACKUP_COPY_ACTION => {
                let source = text_input(&action, "source");
                let destination = text_input(&action, "destination");
                let expected = text_input(&action, "expected_sha256");
                handler_calls
                    .lock()
                    .unwrap()
                    .push(format!("copy:{source}:{destination}:verified"));
                return Ok(
                    ActionOutput::new("copy and destination hash verified").with_idea_undo(
                        receipt_for(&action, "backup copy verified")
                            .with_state("destination_sha256", expected),
                    ),
                );
            }
            BACKUP_PRUNE_ACTION => {
                let target = text_input(&action, "target");
                handler_calls
                    .lock()
                    .unwrap()
                    .push(format!("prune:{target}"));
            }
            _ => return Err(ActionError::new("unexpected backup action")),
        }
        Ok(idea_output(&action, "exact prune candidate approved"))
    });
    let core = core(&[BACKUP_COPY_ACTION, BACKUP_PRUNE_ACTION], handler);
    assert!(core.api().dry_run(&ready.plan).unwrap().is_executable());
    assert!(effect_calls.lock().unwrap().is_empty());

    let report = run_approved(&core, &ready.plan);

    assert_eq!(report.status, RunStatus::Succeeded);
    assert_eq!(
        *effect_calls.lock().unwrap(),
        vec![
            "copy:/example/docs:/example/backup/new/docs:verified",
            "copy:/example/photos:/example/backup/new/photos:verified",
            "prune:/example/backup/v2",
            "prune:/example/backup/v1"
        ]
    );
    assert!(report.actions.iter().all(|action| action
        .output
        .as_ref()
        .unwrap()
        .idea_undo
        .is_some()));
    assert!(report.actions[0]
        .output
        .as_ref()
        .unwrap()
        .idea_undo
        .as_ref()
        .unwrap()
        .state
        .contains_key("destination_sha256"));
}

#[test]
fn destination_hash_mismatch_stops_before_any_prune() {
    let settings = BackupSettings {
        enabled: true,
        sources: vec!["/example/docs".to_owned()],
        destination: "/example/backup".to_owned(),
        schedule: BackupSchedule::Daily {
            hour: 18,
            minute: 30,
        },
        keep_versions: 1,
    };
    let fingerprints = FakeFingerprint { calls: calls() };
    let ready = match BackupPlanner
        .preview(
            &settings,
            &version("new", 2),
            &[version("old", 1)],
            &fingerprints,
        )
        .unwrap()
    {
        BackupPreview::Ready(ready) => ready,
        BackupPreview::Disabled { .. } => unreachable!(),
    };
    assert_eq!(ready.plan.actions.len(), 2);
    let effect_calls = calls();
    let handler_calls = Arc::clone(&effect_calls);
    let handler: Arc<Handler> = Arc::new(move |action: Action| match action.kind.as_str() {
        BACKUP_COPY_ACTION => {
            handler_calls
                .lock()
                .unwrap()
                .push("copy-attempt".to_owned());
            Err(ActionError::new("destination SHA-256 mismatch"))
        }
        BACKUP_PRUNE_ACTION => {
            handler_calls.lock().unwrap().push("prune".to_owned());
            Ok(idea_output(&action, "must not run"))
        }
        _ => Err(ActionError::new("unexpected backup action")),
    });
    let core = core(&[BACKUP_COPY_ACTION, BACKUP_PRUNE_ACTION], handler);

    let report = run_approved(&core, &ready.plan);

    assert_eq!(report.status, RunStatus::Failed);
    assert_eq!(report.actions[0].status, ActionReportStatus::Failed);
    assert_eq!(report.actions[1].status, ActionReportStatus::NotRun);
    assert_eq!(*effect_calls.lock().unwrap(), vec!["copy-attempt"]);
}

#[test]
fn overlapping_backup_paths_are_rejected_before_reading_or_running() {
    let mut settings = enabled_settings();
    settings.destination = "/example/docs/backup".to_owned();
    let fingerprint_calls = calls();
    let fingerprints = FakeFingerprint {
        calls: Arc::clone(&fingerprint_calls),
    };
    assert!(BackupPlanner
        .preview(&settings, &version("new", 4), &[], &fingerprints)
        .is_err());
    assert!(fingerprint_calls.lock().unwrap().is_empty());
}
