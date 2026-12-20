use std::sync::Arc;

use crate::{
    ApplicationId, ApplicationVolume, AudioEvent, AudioResult, DeviceId, DeviceSnapshot, Volume,
};

pub type EventListener = Arc<dyn Fn(AudioEvent) + Send + Sync + 'static>;

pub trait EventSubscription {}

pub trait AudioBackend {
    fn output_devices(&self) -> AudioResult<DeviceSnapshot>;

    fn applications(&self, device_id: &DeviceId) -> AudioResult<Vec<ApplicationVolume>>;

    fn set_application_volume(
        &self,
        application_id: &ApplicationId,
        volume: Volume,
    ) -> AudioResult<()>;

    fn set_application_mute(&self, application_id: &ApplicationId, muted: bool) -> AudioResult<()>;

    fn set_default_output(&self, device_id: &DeviceId) -> AudioResult<()>;

    fn subscribe(&self, listener: EventListener) -> AudioResult<Box<dyn EventSubscription>>;
}
