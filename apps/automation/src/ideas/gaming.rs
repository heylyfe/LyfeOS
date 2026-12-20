use serde::{Deserialize, Serialize};

use crate::model::{Plan, Trigger, UserTrigger, Value};

use super::{idea_action, IdeaError, GAMING_PAUSE_ACTION, GAMING_RESUME_ACTION};

pub const OWN_GAMING_RESOURCE: &str = "lyfeos-own:updates,backups,indexing";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnedJob {
    AutomationUpdate,
    AutomationBackup,
    AutomationIndexing,
}

impl OwnedJob {
    pub const ALL: [Self; 3] = [
        Self::AutomationUpdate,
        Self::AutomationBackup,
        Self::AutomationIndexing,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AutomationUpdate => "automation-update",
            Self::AutomationBackup => "automation-backup",
            Self::AutomationIndexing => "automation-indexing",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameSession {
    pub id: String,
    pub name: String,
}

pub trait GameDetector: Send + Sync {
    fn current_game(&self) -> Result<Option<GameSession>, IdeaError>;
}

pub trait OwnJobController: Send + Sync {
    fn pause_own_jobs(&self, jobs: &[OwnedJob]) -> Result<(), IdeaError>;
    fn resume_own_jobs(&self, jobs: &[OwnedJob]) -> Result<(), IdeaError>;
}

pub trait ResourceEngineAdapter: Send + Sync {
    fn set_gaming_mode(&self, active: bool) -> Result<(), IdeaError>;
}

#[derive(Clone, Debug)]
pub struct GamingDetection {
    pub playing: bool,
    pub plan: Option<Plan>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GamingModePlanner;

impl GamingModePlanner {
    pub fn detect(
        &self,
        detector: &dyn GameDetector,
        was_playing: bool,
    ) -> Result<GamingDetection, IdeaError> {
        let current = detector.current_game()?;
        if let Some(game) = &current {
            if game.id.trim().is_empty() || game.name.trim().is_empty() {
                return Err(IdeaError::new("game id and name must be non-empty"));
            }
        }
        let playing = current.is_some();
        let plan = match (was_playing, current) {
            (false, Some(game)) => Some(self.transition_plan(true, &game)),
            (true, None) => Some(self.transition_plan(
                false,
                &GameSession {
                    id: "exited".to_owned(),
                    name: "previous game".to_owned(),
                },
            )),
            _ => None,
        };
        Ok(GamingDetection { playing, plan })
    }

    pub fn transition_plan(&self, pause: bool, game: &GameSession) -> Plan {
        let (kind, event, summary, undo) = if pause {
            (
                GAMING_PAUSE_ACTION,
                "started",
                "Pause only LyfeOS automation updates, backups, and indexing",
                "Resume only the same LyfeOS-owned jobs from the receipt; protected system services are never included.",
            )
        } else {
            (
                GAMING_RESUME_ACTION,
                "exited",
                "Restore only LyfeOS automation updates, backups, and indexing",
                "Pause only the same LyfeOS-owned jobs if explicitly requested; protected system services are never included.",
            )
        };
        let action = idea_action(
            format!("gaming-{event}"),
            kind,
            "automation.own_jobs.gaming_mode",
            OWN_GAMING_RESOURCE,
            format!(
                "Game {event}: {}; review the owned-job transition",
                game.name
            ),
            summary,
            undo,
        )
        .with_input("mode", Value::Text(event.to_owned()))
        .with_input("game_id", Value::Text(game.id.clone()))
        .with_input(
            "jobs",
            Value::List(
                OwnedJob::ALL
                    .iter()
                    .map(|job| Value::Text(job.as_str().to_owned()))
                    .collect(),
            ),
        );
        Plan::new(
            format!("gaming-mode-{event}"),
            format!("Gaming mode {event}"),
            Trigger::user_defined(
                format!("game-{event}"),
                format!("Game {event}"),
                UserTrigger::new("game-detector", event),
            ),
            vec![action],
        )
    }
}
