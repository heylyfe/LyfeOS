//! LyfeOS Setup core (P5): modular per-user install and uninstall with
//! optional, reversible shell integration. Design: docs/setup/DESIGN.md.
//!
//! Flow: [`Setup::load_catalogue`] -> `plan_*` (a dry run, nothing written)
//! -> show the [`Plan`] -> [`Setup::apply`] with the plan's hash as the
//! confirmation. Every change is journalled before it happens, re-read after,
//! and undone from the journal on failure, uninstall or [`Setup::recover`].

mod catalogue;
mod check;
mod engine;
mod error;
mod host;
mod journal;
mod plan;
mod releases;
#[cfg(windows)]
mod running;
#[cfg(windows)]
mod system;
mod trial;
mod update;

pub use catalogue::{Catalogue, Component, Feature, FeatureKind, CATALOGUE_FORMAT, CORE};
pub use check::Finding;
pub use engine::{Broken, Installed, Phase, Progress, Report, Setup, LAUNCHER, LOGO_FILE, RENAMED};
pub use error::SetupError;
pub use host::{FakeHost, Host, RegValue};
pub use plan::{human_size, Action, Op, Paths, Plan, Source, Unit};
pub use releases::{ReleaseFileInfo, ReleaseInfo, Releases, UpdaterReleases};
#[cfg(windows)]
pub use running::{change_over, reopen, ChangeOver, Running};
#[cfg(windows)]
pub use system::{lock, SystemHost};
pub use trial::{Trial, TRIAL_APPS};
pub use update::UpdateRow;
