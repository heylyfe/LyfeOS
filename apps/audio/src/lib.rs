mod backend;
mod error;
mod fake;
mod model;

#[cfg(windows)]
mod windows;

pub use backend::{AudioBackend, EventListener, EventSubscription};
pub use error::{AudioError, AudioResult, IdentityError, VolumeError};
pub use fake::FakeBackend;
pub use model::{
    ApplicationId, ApplicationVolume, AudioEvent, DeviceId, DeviceSnapshot, DeviceState,
    OutputDevice, Volume,
};

#[cfg(windows)]
pub use windows::WindowsAudioBackend;
