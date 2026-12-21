use crate::app::Daily;
use notifications_core::DeliveryBackend;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendError(pub String);

impl fmt::Display for FrontendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FrontendError {}

pub trait Frontend<B: DeliveryBackend> {
    fn run(&mut self, app: &mut Daily<B>) -> Result<(), FrontendError>;
}
