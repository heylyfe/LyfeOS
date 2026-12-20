use crate::{Action, ActionOutput, ActionPreview, Permission};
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

impl From<std::io::Error> for ActionError {
    fn from(error: std::io::Error) -> Self {
        Self::new(error.to_string())
    }
}

impl From<serde_json::Error> for ActionError {
    fn from(error: serde_json::Error) -> Self {
        Self::new(error.to_string())
    }
}

pub trait ActionPolicy: Send + Sync {
    fn required_permission(&self, action: &Action) -> Result<Permission, ActionError>;
    fn describe(&self, action: &Action) -> Result<ActionPreview, ActionError>;
}

pub trait WorkerLauncher: Send + Sync {
    fn launch(
        &self,
        action: Action,
        cancellation: &CancellationToken,
    ) -> Result<Box<dyn ActionWorker>, ActionError>;
}

pub trait ActionWorker: Send {
    fn wait(&mut self, cancellation: &CancellationToken) -> Result<ActionOutput, ActionError>;
}
