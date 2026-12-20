//! Workspaces core: FancyZones-inspired window layouts across monitors.
//!
//! Layouts are applied only on explicit user action. The engine moves
//! windows through the [`Desktop`] trait, re-reads every window afterwards
//! and reports what really happened. See docs/workspaces/DESIGN.md.

mod apply;
mod desktop;
mod fake;
mod geometry;
mod layout;
mod safety;
mod topology;
mod workspace;

#[cfg(windows)]
mod windows;

pub use apply::{apply, ApplyError, ApplyReport, Outcome, SkipReason, WindowResult, TOLERANCE_PX};
pub use desktop::{Desktop, DesktopError, Monitor, MoveError, Window, WindowId};
pub use fake::{FakeDesktop, FakeWindow};
pub use geometry::Rect;
pub use layout::{nearest_zone, Layout, LayoutError, ZoneFrac};
pub use safety::DenyList;
pub use topology::{resolve, Remap, Resolved};
pub use workspace::{Hotkey, MonitorSlot, Rule, Workspace, WorkspaceError};

#[cfg(windows)]
pub use windows::{register_hotkey, HotkeyGuard, WindowsDesktop};
