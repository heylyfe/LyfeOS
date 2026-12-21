use crate::app::{Config, Daily, DailyError};
use notifications_core::settings::default_config;
use notifications_core::{FixedActivity, Notifier, PolicyState};

#[cfg(not(windows))]
use notifications_core::{FakeBackend, FixedPresence, SystemPresence};

#[cfg(not(windows))]
pub type SystemBackend = FakeBackend;

#[cfg(windows)]
pub type SystemBackend = notifications_core::windows::ToastBackend;

pub fn system_notifier() -> Result<Notifier<SystemBackend>, DailyError> {
    #[cfg(not(windows))]
    {
        Ok(Notifier::new(
            default_config(),
            FakeBackend::default(),
            Box::new(FixedActivity(PolicyState::Normal)),
            Box::new(FixedPresence(SystemPresence::Available)),
        ))
    }
    #[cfg(windows)]
    {
        let backend = notifications_core::windows::ToastBackend::new(
            notifications_core::windows::DEFAULT_AUMID,
        )
        .map_err(|error| DailyError(error.to_string()))?;
        Ok(Notifier::new(
            default_config(),
            backend,
            Box::new(FixedActivity(PolicyState::Normal)),
            Box::new(notifications_core::windows::WindowsPresence),
        ))
    }
}

pub fn system_app() -> Result<Daily<SystemBackend>, DailyError> {
    Daily::load(Config::for_user(), system_notifier()?)
}
