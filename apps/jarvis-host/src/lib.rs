mod apps;
mod config;
mod core_adapter;
mod desktop_agent;
mod downloaded;
mod early_speech;
mod engine_updates;
mod gemma;
mod gpu_answer;
mod host;
mod hotkey;
mod media_control;
mod model_keeper;
mod notes;
mod own_memory;
mod pc_control;
mod quick_answers;
mod resource;
mod sound_control;
mod supervision;
mod timers;
mod weather;

pub use apps::{VoiceApp, VoiceAppDefinition, VoiceAppRoot, VoiceAppTable, VOICE_APP_DEFINITIONS};
pub use config::{load_host_settings, HostSettings};
pub use core_adapter::HostCoreAdapter;
pub use desktop_agent::{DesktopAgentPort, DesktopTask};
pub use downloaded::{best_gpu, find_downloaded, Downloaded};
pub use engine_updates::look_for_engine_updates;
pub use host::{run_host, FakeAudioInput, HostControl, HostRenderer, VoiceHost};
#[cfg(windows)]
pub use hotkey::WindowsHotkey;
pub use hotkey::{platform_hotkey, HotkeyBackend, NoopHotkey};
pub use notes::{NoteReading, NoteVault, MAX_NOTE_CHARS};
#[cfg(windows)]
pub use own_memory::engines_memory;
pub use own_memory::{OwnEngines, SeenMemory};
pub use resource::{ActivityPoll, FixedActivity, ResourceEngineActivity, WithSession};
pub use supervision::RestartingTtsProvider;
