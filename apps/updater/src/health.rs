use crate::InstallState;

pub trait HealthCheck: Send + Sync {
    fn check(&self, candidate: &InstallState) -> Result<(), String>;
}

#[derive(Debug, Default)]
pub struct PayloadHealth;

impl HealthCheck for PayloadHealth {
    fn check(&self, _candidate: &InstallState) -> Result<(), String> {
        Ok(())
    }
}
