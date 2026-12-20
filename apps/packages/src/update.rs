use crate::cache::{CacheStatus, CachedSource};
use crate::consent::{verify_consent, ConsentDecision, ConsentError, ConsentPrompt};
use crate::error::SourceError;
use crate::fake::FakeSource;
use crate::model::PackageDetails;
use crate::pins::PinStore;
use crate::process::CommandRunner;
use crate::source::SourceAdapter;
use crate::winget::WingetAdapter;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PinStatus {
    NotPinned,
    Pinned {
        version: String,
        update_allowed: bool,
    },
}

impl PinStatus {
    pub fn is_pinned(&self) -> bool {
        matches!(self, Self::Pinned { .. })
    }

    pub fn update_allowed(&self) -> bool {
        match self {
            Self::NotPinned => true,
            Self::Pinned { update_allowed, .. } => *update_allowed,
        }
    }

    pub fn pinned_version(&self) -> Option<&str> {
        match self {
            Self::NotPinned => None,
            Self::Pinned { version, .. } => Some(version),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UpdateRisk {
    pub pinned: bool,
    pub major_version: bool,
    pub unknown_publisher: bool,
    pub unknown_current_version: bool,
}

impl UpdateRisk {
    pub const fn score(&self) -> u16 {
        self.pinned as u16 * 100
            + self.major_version as u16 * 40
            + self.unknown_publisher as u16 * 20
            + self.unknown_current_version as u16 * 10
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UpdateCandidate {
    pub id: String,
    pub name: String,
    pub publisher: Option<String>,
    pub source: String,
    pub current_version: Option<String>,
    pub available_version: String,
    pub pin_status: PinStatus,
    pub risk: UpdateRisk,
    pub cache_status: CacheStatus,
    pub details: PackageDetails,
}

impl UpdateCandidate {
    pub fn key(&self) -> String {
        format!("{}/{}", self.source, self.id)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandPlan {
    program: String,
    args: Vec<String>,
}

impl CommandPlan {
    pub fn new(program: String, args: Vec<String>) -> Self {
        Self { program, args }
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    pub fn args(&self) -> &[String] {
        &self.args
    }

    pub fn render(&self) -> String {
        let mut parts = Vec::with_capacity(self.args.len() + 1);
        parts.push(display_argument(&self.program));
        parts.extend(self.args.iter().map(|argument| display_argument(argument)));
        parts.join(" ")
    }
}

pub trait UpdateCommandPlanner {
    fn update_command(&self, candidate: &UpdateCandidate) -> Result<CommandPlan, SourceError>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlannedUpdate {
    candidate: UpdateCandidate,
    command: CommandPlan,
    consent_prompt: ConsentPrompt,
}

impl PlannedUpdate {
    pub fn candidate(&self) -> &UpdateCandidate {
        &self.candidate
    }

    pub fn command(&self) -> &CommandPlan {
        &self.command
    }

    pub fn consent_prompt(&self) -> &ConsentPrompt {
        &self.consent_prompt
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SkipReason {
    StaleCache,
    PinBlocked { version: String },
    UnknownCurrentVersion,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkippedUpdate {
    candidate: UpdateCandidate,
    reason: SkipReason,
}

impl SkippedUpdate {
    pub fn candidate(&self) -> &UpdateCandidate {
        &self.candidate
    }

    pub fn reason(&self) -> &SkipReason {
        &self.reason
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BatchUpdatePlan {
    planned: Vec<PlannedUpdate>,
    skipped: Vec<SkippedUpdate>,
}

impl BatchUpdatePlan {
    pub fn planned(&self) -> &[PlannedUpdate] {
        &self.planned
    }

    pub fn skipped(&self) -> &[SkippedUpdate] {
        &self.skipped
    }

    pub fn is_empty(&self) -> bool {
        self.planned.is_empty()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorizedUpdateCommand {
    candidate_key: String,
    command: CommandPlan,
    consent_prompt: ConsentPrompt,
}

impl AuthorizedUpdateCommand {
    pub fn candidate_key(&self) -> &str {
        &self.candidate_key
    }

    pub fn command(&self) -> &CommandPlan {
        &self.command
    }

    pub fn consent_prompt(&self) -> &ConsentPrompt {
        &self.consent_prompt
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorizedBatchUpdate {
    commands: Vec<AuthorizedUpdateCommand>,
}

impl AuthorizedBatchUpdate {
    pub fn commands(&self) -> &[AuthorizedUpdateCommand] {
        &self.commands
    }
}

pub fn check_updates<A: SourceAdapter>(
    source: &mut CachedSource<A>,
    pins: &PinStore,
) -> Result<Vec<UpdateCandidate>, SourceError> {
    let packages = source.list()?;
    let list_status = source.last_read_status();
    let mut candidates = Vec::new();
    for package in packages {
        let current_version = package.version.clone();
        let listed_available = package.available_version.clone();
        if current_version.is_some() && current_version == listed_available {
            continue;
        }
        let details = source.show(&package.id)?;
        let details_status = source.last_read_status();
        if !details.package.id.eq_ignore_ascii_case(&package.id)
            || details.package.source != package.source
        {
            return Err(SourceError::Parse(format!(
                "details identity did not match {} from {}",
                package.id, package.source
            )));
        }
        let available_version = listed_available
            .or(details.package.available_version.clone())
            .or(details.package.version.clone());
        let Some(available_version) = available_version else {
            continue;
        };
        if current_version.as_ref() == Some(&available_version) {
            continue;
        }
        let publisher = details
            .package
            .publisher
            .clone()
            .or_else(|| package.publisher.clone());
        let pin_status = read_pin_status(
            pins,
            &package.source,
            &package.id,
            current_version.as_deref(),
            &available_version,
        );
        let risk = UpdateRisk {
            pinned: pin_status.is_pinned(),
            major_version: is_major_update(current_version.as_deref(), &available_version),
            unknown_publisher: publisher.as_ref().is_none_or(|publisher| {
                let publisher = publisher.trim();
                publisher.is_empty() || publisher.eq_ignore_ascii_case("not reported")
            }),
            unknown_current_version: current_version.is_none(),
        };
        let cache_status = combine_cache_status(list_status, details_status);
        let name = if details.package.name.trim().is_empty() {
            package.name.clone()
        } else {
            details.package.name.clone()
        };
        let mut details = details;
        details.package.id = package.id.clone();
        details.package.name = name;
        details.package.publisher = publisher.clone();
        details.package.source = package.source.clone();
        details.package.version = current_version.clone();
        details.package.available_version = Some(available_version.clone());
        candidates.push(UpdateCandidate {
            id: package.id,
            name: details.package.name.clone(),
            publisher,
            source: package.source,
            current_version,
            available_version,
            pin_status,
            risk,
            cache_status,
            details,
        });
    }
    candidates.sort_by(|left, right| {
        right
            .risk
            .score()
            .cmp(&left.risk.score())
            .then_with(|| left.source.cmp(&right.source))
            .then_with(|| left.id.cmp(&right.id))
            .then_with(|| left.available_version.cmp(&right.available_version))
    });
    Ok(candidates)
}

pub fn plan_batch_update<A>(
    source: &CachedSource<A>,
    candidates: &[UpdateCandidate],
) -> Result<BatchUpdatePlan, SourceError>
where
    A: SourceAdapter + UpdateCommandPlanner,
{
    let mut planned = Vec::new();
    let mut skipped = Vec::new();
    for candidate in candidates {
        if matches!(
            candidate.cache_status,
            CacheStatus::StaleFallback | CacheStatus::Error
        ) {
            skipped.push(SkippedUpdate {
                candidate: candidate.clone(),
                reason: SkipReason::StaleCache,
            });
            continue;
        }
        if !candidate.pin_status.update_allowed() {
            skipped.push(SkippedUpdate {
                candidate: candidate.clone(),
                reason: SkipReason::PinBlocked {
                    version: candidate
                        .pin_status
                        .pinned_version()
                        .unwrap_or("unknown")
                        .to_owned(),
                },
            });
            continue;
        }
        if candidate.current_version.is_none() {
            skipped.push(SkippedUpdate {
                candidate: candidate.clone(),
                reason: SkipReason::UnknownCurrentVersion,
            });
            continue;
        }
        let command = source.inner().update_command(candidate)?;
        let consent_prompt =
            ConsentPrompt::for_update(&candidate.details, &candidate.available_version)?;
        planned.push(PlannedUpdate {
            candidate: candidate.clone(),
            command,
            consent_prompt,
        });
    }
    Ok(BatchUpdatePlan { planned, skipped })
}

pub fn plan_updates<A>(
    source: &mut CachedSource<A>,
    pins: &PinStore,
) -> Result<BatchUpdatePlan, SourceError>
where
    A: SourceAdapter + UpdateCommandPlanner,
{
    let candidates = check_updates(source, pins)?;
    plan_batch_update(source, &candidates)
}

pub fn authorize_batch_update(
    plan: &BatchUpdatePlan,
    pins: &PinStore,
    decisions: &BTreeMap<String, ConsentDecision>,
) -> Result<AuthorizedBatchUpdate, SourceError> {
    let planned_keys: BTreeSet<String> = plan
        .planned
        .iter()
        .map(|planned| planned.candidate.key())
        .collect();
    if let Some(extra) = decisions.keys().find(|key| !planned_keys.contains(*key)) {
        return Err(SourceError::InvalidInput(format!(
            "consent decision was supplied for unplanned package {extra}"
        )));
    }
    let mut commands = Vec::with_capacity(plan.planned.len());
    for planned in &plan.planned {
        let candidate = &planned.candidate;
        let key = candidate.key();
        let current_pin = read_pin_status(
            pins,
            &candidate.source,
            &candidate.id,
            candidate.current_version.as_deref(),
            &candidate.available_version,
        );
        if !current_pin.update_allowed() {
            return Err(ConsentError::PinBlocked(key).into());
        }
        let decision = decisions
            .get(&key)
            .ok_or_else(|| ConsentError::MissingDecision(key.clone()))?;
        verify_consent(&planned.consent_prompt, decision)?;
        commands.push(AuthorizedUpdateCommand {
            candidate_key: key,
            command: planned.command.clone(),
            consent_prompt: planned.consent_prompt.clone(),
        });
    }
    Ok(AuthorizedBatchUpdate { commands })
}

fn read_pin_status(
    pins: &PinStore,
    source: &str,
    id: &str,
    current_version: Option<&str>,
    available_version: &str,
) -> PinStatus {
    let Some(pin) = pins.get(source, id) else {
        return PinStatus::NotPinned;
    };
    let update_allowed = current_version
        .is_some_and(|current| pins.update_allowed(source, id, current, available_version));
    PinStatus::Pinned {
        version: pin.version.clone(),
        update_allowed,
    }
}

fn combine_cache_status(list: CacheStatus, details: CacheStatus) -> CacheStatus {
    if matches!(
        (list, details),
        (CacheStatus::StaleFallback, _) | (_, CacheStatus::StaleFallback)
    ) {
        CacheStatus::StaleFallback
    } else if matches!(
        (list, details),
        (CacheStatus::Error, _) | (_, CacheStatus::Error)
    ) {
        CacheStatus::Error
    } else if list == CacheStatus::Refreshed || details == CacheStatus::Refreshed {
        CacheStatus::Refreshed
    } else {
        CacheStatus::Fresh
    }
}

fn is_major_update(current: Option<&str>, available: &str) -> bool {
    match (current.and_then(leading_major), leading_major(available)) {
        (Some(current), Some(available)) => available > current,
        _ => false,
    }
}

fn leading_major(version: &str) -> Option<u64> {
    let version = version.trim();
    let version = version
        .strip_prefix('v')
        .or_else(|| version.strip_prefix('V'))
        .unwrap_or(version);
    let digits: String = version
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn build_update_command(
    program: &str,
    candidate: &UpdateCandidate,
) -> Result<CommandPlan, SourceError> {
    validate_component(&candidate.id, "package ID")?;
    validate_component(&candidate.available_version, "available version")?;
    validate_component(&candidate.source, "source")?;
    Ok(CommandPlan::new(
        program.to_owned(),
        vec![
            "upgrade".to_owned(),
            "--id".to_owned(),
            candidate.id.clone(),
            "--exact".to_owned(),
            "--version".to_owned(),
            candidate.available_version.clone(),
            "--source".to_owned(),
            candidate.source.clone(),
            "--disable-interactivity".to_owned(),
        ],
    ))
}

fn validate_component(value: &str, name: &str) -> Result<(), SourceError> {
    if value.trim().is_empty() || value.starts_with('-') || value.chars().any(char::is_control) {
        return Err(SourceError::InvalidInput(format!(
            "{name} contains unsupported characters"
        )));
    }
    Ok(())
}

fn display_argument(argument: &str) -> String {
    if argument.is_empty() {
        return "\"\"".to_owned();
    }
    if argument.chars().any(char::is_whitespace) || argument.contains('"') {
        format!(
            "\"{}\"",
            argument.replace('\\', "\\\\").replace('"', "\\\"")
        )
    } else {
        argument.to_owned()
    }
}

impl UpdateCommandPlanner for FakeSource {
    fn update_command(&self, candidate: &UpdateCandidate) -> Result<CommandPlan, SourceError> {
        if candidate.source != "fake" {
            return Err(SourceError::InvalidInput(
                "fake update commands require the fake source".to_owned(),
            ));
        }
        build_update_command("fake", candidate)
    }
}

impl<R: CommandRunner> UpdateCommandPlanner for WingetAdapter<R> {
    fn update_command(&self, candidate: &UpdateCandidate) -> Result<CommandPlan, SourceError> {
        if !candidate.source.eq_ignore_ascii_case("winget") {
            return Err(SourceError::InvalidInput(
                "WinGet update commands require the winget source".to_owned(),
            ));
        }
        build_update_command("winget", candidate)
    }
}
