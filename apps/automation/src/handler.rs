use crate::{Action, ActionGrant, ActionOutput, Value};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    pub(crate) fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn check(&self) -> Result<(), ActionError> {
        if self.is_cancelled() {
            Err(ActionError::new("Action cancellation requested"))
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionError {
    message: String,
}

impl ActionError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ActionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ActionError {}

pub struct ActionContext<'a> {
    pub(crate) action: &'a Action,
    pub(crate) grant: &'a ActionGrant,
    pub(crate) cancellation: &'a CancellationToken,
}

impl<'a> ActionContext<'a> {
    pub fn action(&self) -> &Action {
        self.action
    }

    pub fn grant(&self) -> &ActionGrant {
        self.grant
    }

    pub fn cancellation(&self) -> &CancellationToken {
        self.cancellation
    }

    pub fn input(&self, key: &str) -> Option<&Value> {
        self.action.input.get(key)
    }
}

pub trait ActionHandler: Send + Sync {
    fn execute(&self, context: ActionContext<'_>) -> Result<ActionOutput, ActionError>;
}
