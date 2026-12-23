mod apps;
mod config;
mod core_adapter;
mod desktop_agent;
mod host;
mod hotkey;
mod notes;
mod resource;
mod supervision;

pub use apps::{VoiceApp, VoiceAppDefinition, VoiceAppRoot, VoiceAppTable, VOICE_APP_DEFINITIONS};
pub use config::{load_host_settings, HostSettings};
pub use core_adapter::HostCoreAdapter;
pub use desktop_agent::{DesktopAgentPort, DesktopTask};
pub use host::{run_host, FakeAudioInput, HostControl, HostRenderer, VoiceHost};
#[cfg(windows)]
pub use hotkey::WindowsHotkey;
pub use hotkey::{platform_hotkey, HotkeyBackend, NoopHotkey};
pub use notes::{NoteReading, NoteVault, MAX_NOTE_CHARS};
pub use resource::{ActivityPoll, FixedActivity, ResourceEngineActivity, WithSession};
pub use supervision::{RestartingAsrProvider, RestartingTtsProvider};
