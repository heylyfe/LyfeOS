use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::model::{Plan, Trigger, UserTrigger, Value, MAX_ACTIONS};

use super::{idea_action, IdeaError, BACKUP_COPY_ACTION, BACKUP_PRUNE_ACTION};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupSchedule {
    Manual,
    Daily { hour: u8, minute: u8 },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct BackupSettings {
    pub enabled: bool,
    pub sources: Vec<String>,
    pub destination: String,
    pub schedule: BackupSchedule,
    pub keep_versions: usize,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            sources: Vec::new(),
            destination: String::new(),
            schedule: BackupSchedule::Manual,
            keep_versions: 3,
        }
    }
}

impl BackupSettings {
    pub fn validate(&self) -> Result<(), IdeaError> {
        if !(1..=32).contains(&self.keep_versions) {
            return Err(IdeaError::new("keep_versions must be between 1 and 32"));
        }
        if let BackupSchedule::Daily { hour, minute } = self.schedule {
            if hour > 23 || minute > 59 {
                return Err(IdeaError::new("daily backup time is invalid"));
            }
        }
        if !self.enabled {
            return Ok(());
        }
        if self.sources.is_empty() || self.sources.len() > 8 {
            return Err(IdeaError::new(
                "enabled backups need between 1 and 8 sources",
            ));
        }
        if self.destination.trim().is_empty() {
            return Err(IdeaError::new("enabled backups need a destination"));
        }
        if matches!(self.schedule, BackupSchedule::Manual) {
            return Err(IdeaError::new(
                "enabled scheduled backups need a daily schedule",
            ));
        }
        for source in &self.sources {
            if source.trim().is_empty() {
                return Err(IdeaError::new("backup sources must be non-empty"));
            }
            if paths_overlap(source, &self.destination) {
                return Err(IdeaError::new(
                    "backup source and destination must be distinct and non-overlapping",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackupVersion {
    pub id: String,
    pub path: String,
    pub created_unix_ms: u64,
}

pub trait BackupFingerprint: Send + Sync {
    fn sha256(&self, path: &str) -> Result<String, IdeaError>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackupCopy {
    pub source: String,
    pub destination: String,
    pub expected_source_sha256: String,
}

#[derive(Clone, Debug)]
pub struct BackupPlan {
    pub plan: Plan,
    pub copies: Vec<BackupCopy>,
    pub prune: Vec<BackupVersion>,
    pub preview: String,
    pub destination_hash_verification_required: bool,
}

#[derive(Clone, Debug)]
pub enum BackupPreview {
    Disabled { message: String },
    Ready(Box<BackupPlan>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettingsField {
    pub key: String,
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettingsMenuModel {
    pub title: String,
    pub default_enabled: bool,
    pub approval_required: bool,
    pub fields: Vec<SettingsField>,
    pub preview: String,
}

pub trait SettingsMenuAdapter: Send + Sync {
    fn present_backup_settings(&self, model: &SettingsMenuModel) -> Result<(), IdeaError>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BackupPlanner;

impl BackupPlanner {
    pub fn preview(
        &self,
        settings: &BackupSettings,
        version: &BackupVersion,
        existing: &[BackupVersion],
        fingerprints: &dyn BackupFingerprint,
    ) -> Result<BackupPreview, IdeaError> {
        settings.validate()?;
        if !settings.enabled {
            return Ok(BackupPreview::Disabled {
                message: "Scheduled backups are OFF by default. No folder will be copied, hashed, or pruned.".to_owned(),
            });
        }
        validate_version(version)?;
        if !path_within(&settings.destination, &version.path) {
            return Err(IdeaError::new(
                "new backup version must be inside the destination",
            ));
        }
        let mut existing = existing.to_vec();
        for item in &existing {
            validate_version(item)?;
            if !path_within(&settings.destination, &item.path) {
                return Err(IdeaError::new(
                    "every retained version must be inside the destination",
                ));
            }
            if item.id == version.id || normalize_path(&item.path) == normalize_path(&version.path)
            {
                return Err(IdeaError::new(
                    "new backup version duplicates an existing version",
                ));
            }
        }
        existing.sort_by(|left, right| {
            right
                .created_unix_ms
                .cmp(&left.created_unix_ms)
                .then_with(|| right.id.cmp(&left.id))
        });
        let prune = existing
            .iter()
            .skip(settings.keep_versions.saturating_sub(1))
            .cloned()
            .collect::<Vec<_>>();
        if settings.sources.len() + prune.len() > MAX_ACTIONS {
            return Err(IdeaError::new("backup preview exceeds the action limit"));
        }
        let mut copies = Vec::with_capacity(settings.sources.len());
        let mut actions = Vec::with_capacity(settings.sources.len() + prune.len());
        let mut destinations = BTreeSet::new();
        for source in &settings.sources {
            let expected_source_sha256 = fingerprints.sha256(source)?;
            if expected_source_sha256.len() != 64
                || !expected_source_sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit())
            {
                return Err(IdeaError::new(
                    "backup fingerprint must be a SHA-256 hex digest",
                ));
            }
            let source_name = source
                .trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .filter(|name| !name.is_empty())
                .ok_or_else(|| IdeaError::new("backup source needs a folder name"))?;
            let destination = format!(
                "{}/{}",
                version.path.trim_end_matches(['/', '\\']),
                source_name
            );
            if !destinations.insert(normalize_path(&destination)) {
                return Err(IdeaError::new(
                    "backup sources have colliding destination names",
                ));
            }
            let copy = BackupCopy {
                source: source.clone(),
                destination: destination.clone(),
                expected_source_sha256: expected_source_sha256.clone(),
            };
            let action = idea_action(
                format!("backup-copy-{}", copies.len() + 1),
                BACKUP_COPY_ACTION,
                "backup.folder.copy",
                format!("{} -> {}", source, destination),
                "Copy one explicitly chosen folder after separate run approval",
                format!("Copy {} to {} and verify SHA-256", source, destination),
                "Remove only the recorded destination copy after hash verification; never remove the source.",
            )
            .with_input("source", Value::Text(source.clone()))
            .with_input("destination", Value::Text(destination.clone()))
            .with_input("expected_sha256", Value::Text(expected_source_sha256))
            .with_input("verify_sha256", Value::Bool(true));
            actions.push(action);
            copies.push(copy);
        }
        for (index, item) in prune.iter().enumerate() {
            actions.push(
                idea_action(
                    format!("backup-prune-{}", index + 1),
                    BACKUP_PRUNE_ACTION,
                    "backup.version.prune",
                    item.path.clone(),
                    "Remove one exact expired backup version only after separate approval",
                    format!("Permanently prune expired backup version {}", item.path),
                    "Pruning is high risk and not automatically undoable; restore only from an independent verified copy.",
                )
                .with_input("version_id", Value::Text(item.id.clone()))
                .with_input("target", Value::Text(item.path.clone())),
            );
        }
        let mut preview = format!(
            "Backups were explicitly enabled. Preview {} copies with mandatory destination SHA-256 verification and {} exact prune candidates. No action has run; every scheduled run needs separate UI approval.",
            copies.len(),
            prune.len()
        );
        for copy in &copies {
            preview.push_str(&format!(
                " Copy {} to {}; expected source SHA-256 {}.",
                copy.source, copy.destination, copy.expected_source_sha256
            ));
        }
        for item in &prune {
            preview.push_str(&format!(" Prune only {}.", item.path));
        }
        preview.push_str(" Retention deletion is high risk and is not automatically undoable.");
        let trigger = Trigger::user_defined(
            "scheduled-backup",
            "Review scheduled backup",
            UserTrigger::new("automation-scheduler", schedule_name(&settings.schedule)),
        );
        Ok(BackupPreview::Ready(Box::new(BackupPlan {
            plan: Plan::new(
                "scheduled-backup",
                "Scheduled backup preview",
                trigger,
                actions,
            ),
            copies,
            prune,
            preview,
            destination_hash_verification_required: true,
        })))
    }

    pub fn settings_menu(
        &self,
        settings: &BackupSettings,
        preview: &str,
    ) -> Result<SettingsMenuModel, IdeaError> {
        settings.validate()?;
        Ok(SettingsMenuModel {
            title: "Scheduled backups (default off)".to_owned(),
            default_enabled: false,
            approval_required: true,
            fields: vec![
                SettingsField {
                    key: "enabled".to_owned(),
                    label: "Enable scheduled backups".to_owned(),
                    value: settings.enabled.to_string(),
                },
                SettingsField {
                    key: "sources".to_owned(),
                    label: "Folders to copy".to_owned(),
                    value: settings.sources.join(", "),
                },
                SettingsField {
                    key: "destination".to_owned(),
                    label: "Destination drive or folder".to_owned(),
                    value: settings.destination.clone(),
                },
                SettingsField {
                    key: "schedule".to_owned(),
                    label: "Schedule".to_owned(),
                    value: schedule_name(&settings.schedule),
                },
                SettingsField {
                    key: "keep_versions".to_owned(),
                    label: "Versions to keep".to_owned(),
                    value: settings.keep_versions.to_string(),
                },
            ],
            preview: preview.to_owned(),
        })
    }
}

fn validate_version(version: &BackupVersion) -> Result<(), IdeaError> {
    if version.id.trim().is_empty() || version.path.trim().is_empty() {
        return Err(IdeaError::new(
            "backup version id and path must be non-empty",
        ));
    }
    Ok(())
}

fn schedule_name(schedule: &BackupSchedule) -> String {
    match schedule {
        BackupSchedule::Manual => "manual".to_owned(),
        BackupSchedule::Daily { hour, minute } => format!("daily {hour:02}:{minute:02}"),
    }
}

fn normalize_path(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn path_within(root: &str, path: &str) -> bool {
    let root = normalize_path(root);
    let path = normalize_path(path);
    path.len() > root.len() && path.starts_with(&(root + "/"))
}

fn paths_overlap(left: &str, right: &str) -> bool {
    let left_normalized = normalize_path(left);
    let right_normalized = normalize_path(right);
    left_normalized == right_normalized || path_within(left, right) || path_within(right, left)
}
