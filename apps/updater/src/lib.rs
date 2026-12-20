mod error;
mod layout;
mod manifest;
mod swap;
mod updater;

#[cfg(test)]
mod tests;

pub use error::{DownloadError, UpdateError};
pub use layout::Layout;
pub use manifest::{
    verify_release, ReleaseFile, ReleaseManifest, SignedRelease, VerifiedRelease, MANIFEST_FORMAT,
    MAX_MANIFEST_BYTES,
};
pub use swap::{AtomicSwap, OsAtomicSwap};
pub use updater::{
    InstallState, NoopReporter, ReleaseSource, UpdateEvent, UpdateReport, UpdateReporter,
    UpdateStage, UpdateStatus, Updater,
};
