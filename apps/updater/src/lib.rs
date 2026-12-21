mod channel;
mod chunk;
mod delta;
mod error;
mod health;
mod keyring;
mod layout;
mod manifest;
mod notes;
mod retention;
mod schedule;
mod swap;
mod updater;

#[cfg(test)]
mod tests;

pub use channel::{
    render_channel_menu, save_channel_preference, verify_release_index, ChannelError, ChannelKind,
    ChannelMenuEntry, ChannelSettings, ReleaseCandidate, ReleaseIndex, SettingsChannel,
    SignedReleaseIndex, UpdateChannel, VerifiedReleaseIndex, CHANNEL_MENU, MAX_RELEASE_INDEX_BYTES,
    RELEASE_INDEX_FORMAT,
};
pub use chunk::{chunk_bytes, ChunkDescriptor, ChunkError, ChunkParams, CHUNK_ALGORITHM};
pub use delta::{
    delta_manifest_url, download_files, plan_delta, verify_delta, DeltaChunk, DeltaError,
    DeltaFile, DeltaManifest, DeltaPlan, DownloadOptions, DownloadReport, FilePlan, OldFile,
    PlannedChunk, SignedDelta, VerifiedDelta, DELTA_FORMAT, DELTA_URL_SUFFIX, MAX_DELTA_BYTES,
    MAX_DELTA_CHUNKS,
};
pub use error::{DownloadError, UpdateError};
pub use health::{HealthCheck, PayloadHealth};
pub use keyring::{
    key_id, KeyRecord, KeyRing, KeyRingError, KeyRingVerifier, KeyStatus, SignedKeyRing,
    KEY_RING_FORMAT, MAX_KEY_RING_BYTES,
};
pub use layout::Layout;
pub use manifest::{
    verify_release, ReleaseFile, ReleaseManifest, SignedRelease, VerifiedRelease, MANIFEST_FORMAT,
    MAX_MANIFEST_BYTES,
};
pub use notes::{
    NoopConsent, ReleaseNotes, ReleaseNotesError, UpdateConsent, MAX_RELEASE_NOTES_BYTES,
    RELEASE_NOTES_PATH,
};
pub use retention::{
    ReleaseUsage, RetentionError, RetentionPlan, RetentionPolicy, RetentionReport,
};
pub use schedule::{GamingMode, MeteredNetwork, ScheduleBlock, ScheduleDecision, UpdateScheduler};
pub use swap::{AtomicSwap, OsAtomicSwap};
pub use updater::{
    InstallState, NoopReporter, ReleaseSource, UpdateEvent, UpdateReport, UpdateReporter,
    UpdateStage, UpdateStatus, Updater,
};
