//! Adapters to other LyfeOS crates. They only use those crates' public APIs.

#[cfg(feature = "settings")]
mod settings_history;
#[cfg(feature = "updater")]
mod updater_releases;

#[cfg(feature = "settings")]
pub use settings_history::SettingsHistory;
#[cfg(feature = "updater")]
pub use updater_releases::UpdaterReleases;
