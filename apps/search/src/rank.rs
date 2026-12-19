//! Ranking helpers shared by every file provider and the app catalog.
//!
//! Two problems this solves:
//! - machine-internal paths (build caches, VCS metadata, T3 worktrees) are
//!   noisy in a launcher; they are *downranked*, never hidden, so an explicit
//!   search can still reach them;
//! - Start Menu shortcuts often describe the same app several times; titles
//!   are normalized before deduplication.

use std::path::Path;

/// True when a path contains a component that is machine-internal rather than
/// user content.
pub fn is_internal_path(path: &Path) -> bool {
    let _ = path;
    todo!("Worker C implements internal-path detection")
}

/// Score penalty (>= 0) for a result at `path`. Callers subtract it; they
/// never drop the result. Capped so deeply nested internals do not sink an
/// explicit match below every unrelated item.
pub fn path_penalty(path: &Path) -> i64 {
    let _ = path;
    todo!("Worker C implements the path penalty")
}

/// Normalize an app title for shortcut deduplication: case-fold, trim,
/// collapse whitespace, drop a trailing "- Shortcut" and surrounding quotes.
/// Must not merge genuinely distinct editions (e.g. "Nightly" vs stable).
pub fn normalize_app_title(title: &str) -> String {
    let _ = title;
    todo!("Worker C implements app title normalization")
}
