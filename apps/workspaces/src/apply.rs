use crate::desktop::{Desktop, DesktopError, MoveError, WindowId};
use crate::geometry::Rect;
use crate::layout::LayoutError;
use crate::safety::DenyList;
use crate::topology::{resolve, Remap};
use crate::workspace::Workspace;

/// How far (per edge, physical pixels) a window may land from its zone and
/// still count as placed. Covers rounding in apps that snap to a grid.
pub const TOLERANCE_PX: i32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// On the shipped deny list (anti-cheat, launcher, game folder).
    DenyList,
    Fullscreen,
    /// Elevated window; UIPI would refuse the move.
    Elevated,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Re-read frame matches the zone.
    Placed {
        frame: Rect,
    },
    /// The move ran but the window is somewhere else (minimum size, the app
    /// moved itself, the monitor went away).
    Elsewhere {
        wanted: Rect,
        actual: Rect,
    },
    Skipped(SkipReason),
    /// Windows said no (access denied).
    Refused,
    WindowClosed,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowResult {
    pub id: WindowId,
    pub exe: String,
    pub title: String,
    pub rule: usize,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplyReport {
    /// Nothing was moved because a game holds exclusive fullscreen.
    pub blocked_by_fullscreen_game: bool,
    pub remaps: Vec<Remap>,
    /// Only windows that matched a rule. Others are never touched.
    pub windows: Vec<WindowResult>,
    /// Monitors were added or removed while applying; apply again.
    pub topology_changed: bool,
}

impl ApplyReport {
    pub fn all_placed(&self) -> bool {
        !self.blocked_by_fullscreen_game
            && self
                .windows
                .iter()
                .all(|w| matches!(w.outcome, Outcome::Placed { .. }))
    }
}

#[derive(Debug)]
pub enum ApplyError {
    Desktop(DesktopError),
    NoMonitors,
    Layout { slot: String, error: LayoutError },
}

impl std::fmt::Display for ApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Desktop(e) => e.fmt(f),
            Self::NoMonitors => write!(f, "no monitor is connected"),
            Self::Layout { slot, error } => write!(f, "monitor {slot:?}: {error}"),
        }
    }
}
impl std::error::Error for ApplyError {}
impl From<DesktopError> for ApplyError {
    fn from(e: DesktopError) -> Self {
        Self::Desktop(e)
    }
}

/// Move every window that matches a rule into its zone, then re-read where
/// it really is. Call only on explicit user action.
pub fn apply(
    ws: &Workspace,
    desk: &mut dyn Desktop,
    deny: &DenyList,
) -> Result<ApplyReport, ApplyError> {
    let mut report = ApplyReport::default();
    if desk.exclusive_fullscreen_active()? {
        report.blocked_by_fullscreen_game = true;
        return Ok(report);
    }
    let monitors = desk.monitors()?;
    let resolved = resolve(ws, &monitors).ok_or(ApplyError::NoMonitors)?;
    let zones = ws
        .monitors
        .iter()
        .zip(&resolved.targets)
        .map(|(slot, m)| {
            slot.layout
                .rects(m.work_area, m.dpi)
                .map_err(|error| ApplyError::Layout {
                    slot: slot.id.clone(),
                    error,
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    report.remaps = resolved.remaps;

    for w in desk.windows()? {
        let Some(rule_ix) = ws.rule_for(&w) else {
            continue;
        };
        let rule = &ws.rules[rule_ix];
        let slot_ix = ws
            .monitors
            .iter()
            .position(|m| m.id == rule.monitor)
            .expect("validated");
        let target = zones[slot_ix][rule.zone];
        let outcome = if deny.denies(&w.exe) {
            Outcome::Skipped(SkipReason::DenyList)
        } else if w.fullscreen {
            Outcome::Skipped(SkipReason::Fullscreen)
        } else if w.elevated {
            Outcome::Skipped(SkipReason::Elevated)
        } else {
            place(desk, w.id, target)
        };
        report.windows.push(WindowResult {
            id: w.id,
            exe: w.exe,
            title: w.title,
            rule: rule_ix,
            outcome,
        });
    }

    let paths = |ms: &[crate::Monitor]| {
        let mut v: Vec<String> = ms.iter().map(|m| m.device_path.to_lowercase()).collect();
        v.sort();
        v
    };
    report.topology_changed = desk
        .monitors()
        .map(|now| paths(&now) != paths(&monitors))
        .unwrap_or(true);
    Ok(report)
}

/// Move, re-read, and try once more if it missed: a window crossing to a
/// monitor with another DPI rescales itself after the first move.
fn place(desk: &mut dyn Desktop, id: WindowId, target: Rect) -> Outcome {
    let mut actual = target;
    for _ in 0..2 {
        if let Err(e) = desk.move_window(id, target) {
            return match e {
                MoveError::Gone => Outcome::WindowClosed,
                MoveError::AccessDenied => Outcome::Refused,
                MoveError::Other(m) => Outcome::Failed(m),
            };
        }
        actual = match desk.frame(id) {
            Ok(r) => r,
            Err(MoveError::Gone) => return Outcome::WindowClosed,
            Err(e) => return Outcome::Failed(format!("could not re-read the window: {e:?}")),
        };
        if actual.close_to(&target, TOLERANCE_PX) {
            return Outcome::Placed { frame: actual };
        }
    }
    Outcome::Elsewhere {
        wanted: target,
        actual,
    }
}
