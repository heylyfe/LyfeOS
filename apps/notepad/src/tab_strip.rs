//! The parts of the tab strip that need no window.

use std::path::Path;

/// Widest and narrowest tab, at 96 DPI. Past the narrowest the strip scrolls.
const WIDEST: i32 = 220;
const NARROWEST: i32 = 56;

/// What a screen reader is told; the unsaved dot alone says nothing to it.
pub fn accessible_name(title: &str, dirty: bool) -> String {
    if dirty {
        format!("{title} (unsaved)")
    } else {
        title.to_string()
    }
}

/// The full path, or the title of a tab that has none yet.
pub fn tooltip(path: Option<&Path>, title: &str) -> String {
    path.map_or_else(|| title.to_string(), |path| path.display().to_string())
}

/// All tabs are as wide as each other and share the room there is.
pub fn item_width(room: i32, tabs: usize, dpi: u32) -> i32 {
    let scaled = |value: i32| value * dpi as i32 / 96;
    let tabs = i32::try_from(tabs.max(1)).unwrap_or(i32::MAX);
    (room / tabs).clamp(scaled(NARROWEST), scaled(WIDEST))
}

/// The place a tab dragged to `x` belongs, `first` being the left edge of the
/// first tab.
pub fn drop_index(x: i32, first: i32, width: i32, tabs: usize) -> usize {
    let index = (x - first).max(0) / width.max(1);
    (index as usize).min(tabs.saturating_sub(1))
}
