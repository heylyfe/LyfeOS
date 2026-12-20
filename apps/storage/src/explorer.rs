//! UI-agnostic API for Explorer: cached folder sizes, treemap navigation,
//! largest files, scan/refresh events and Windows Explorer-style date groups.
//!
//! No windowing, GPUI, egui or shell types are used here. An Explorer front end
//! (GPUI, Win32, or anything else) consumes these structs.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use crate::engine::{CacheState, RefreshOutcome, ScanSummary, StorageEngine};
use crate::model::Metric;
use crate::treemap::{squarify, Rect};
use crate::usn::Journal;
use crate::walk::{Progress, WalkOptions};

/// Events an Explorer pane can subscribe to without knowing the engine.
#[derive(Debug, Clone)]
pub enum StorageEvent {
    CacheLoaded { root: PathBuf, state: CacheState },
    ScanStarted { root: PathBuf },
    ScanProgress { entries: u64, bytes: u64 },
    ScanFinished { summary: ScanSummary },
    ScanCancelled,
    ScanFailed { message: String },
    RefreshApplied { outcome: RefreshOutcome },
    CacheError { message: String },
}

#[derive(Debug, Clone)]
pub struct FolderSummary {
    pub path: PathBuf,
    pub logical: u64,
    pub allocated: u64,
    pub physical: u64,
    pub files: u32,
    pub folders: u32,
}

#[derive(Debug, Clone)]
pub struct FolderItem {
    pub id: u32,
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone)]
pub struct TreemapItem {
    pub id: u32,
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    pub rect: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DateGroup {
    Today,
    Yesterday,
    EarlierThisWeek,
    LastWeek,
    EarlierThisMonth,
    LastMonth,
    Older,
}

impl DateGroup {
    /// Canonical Explorer order, including groups that may be empty.
    pub const ALL: [DateGroup; 7] = [
        DateGroup::Today,
        DateGroup::Yesterday,
        DateGroup::EarlierThisWeek,
        DateGroup::LastWeek,
        DateGroup::EarlierThisMonth,
        DateGroup::LastMonth,
        DateGroup::Older,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DateGroup::Today => "Today",
            DateGroup::Yesterday => "Yesterday",
            DateGroup::EarlierThisWeek => "Earlier this week",
            DateGroup::LastWeek => "Last week",
            DateGroup::EarlierThisMonth => "Earlier this month",
            DateGroup::LastMonth => "Last month",
            DateGroup::Older => "Older",
        }
    }
}

const TICKS_PER_DAY: i64 = 864_000_000_000;
/// Days from 1601-01-01 to 1970-01-01.
const DAYS_1601_TO_1970: i64 = 134_774;

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = ((m as i64) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((y + (m <= 2) as i64) as i32, m as u32, d as u32)
}

/// FILETIME for a civil date/time. Used by tests and by callers that only have
/// a calendar date.
pub fn filetime_from_civil(y: i32, m: u32, d: u32, hh: u32, mm: u32, ss: u32) -> i64 {
    let days = days_from_civil(y, m, d) + DAYS_1601_TO_1970;
    days * TICKS_PER_DAY + (hh as i64 * 3600 + mm as i64 * 60 + ss as i64) * 10_000_000
}

/// Local calendar day of a FILETIME after applying a fixed UTC offset.
fn local_day(ft: i64, tz_offset_minutes: i32) -> i64 {
    let shifted = ft + tz_offset_minutes as i64 * 60 * 10_000_000;
    shifted.div_euclid(TICKS_PER_DAY)
}

fn weekday(filetime_day: i64) -> u32 {
    // filetime_day counts days since 1601; 1970-01-01 was a Thursday (4 with 0 = Sunday).
    let days_since_1970 = filetime_day - DAYS_1601_TO_1970;
    ((days_since_1970 + 4).rem_euclid(7)) as u32
}

/// Explorer-style group for a modification time.
///
/// `first_day_of_week` follows the Windows convention (0 = Sunday … 6 =
/// Saturday) so the caller can honour the user's locale. `tz_offset_minutes`
/// is the offset the caller has resolved for the date (the platform's time-zone
/// conversion handles DST; this helper is pure and deterministic).
pub fn date_group(
    modified_filetime: i64,
    now_filetime: i64,
    tz_offset_minutes: i32,
    first_day_of_week: u32,
) -> DateGroup {
    let today = local_day(now_filetime, tz_offset_minutes);
    let day = local_day(modified_filetime, tz_offset_minutes);
    if day >= today {
        return DateGroup::Today;
    }
    if day == today - 1 {
        return DateGroup::Yesterday;
    }
    let first = first_day_of_week.min(6);
    let week_start = today - ((weekday(today) + 7 - first) % 7) as i64;
    if day >= week_start {
        return DateGroup::EarlierThisWeek;
    }
    if day >= week_start - 7 {
        return DateGroup::LastWeek;
    }
    let (ty, tm, _) = civil_from_days(today);
    let (dy, dm, _) = civil_from_days(day);
    if dy == ty && dm == tm {
        return DateGroup::EarlierThisMonth;
    }
    let (py, pm) = if tm == 1 { (ty - 1, 12) } else { (ty, tm - 1) };
    if dy == py && dm == pm {
        return DateGroup::LastMonth;
    }
    DateGroup::Older
}

/// Explorer-facing facade over [`StorageEngine`]. Cloning a `StorageEngine`
/// tree is not cheap, so one instance is owned by the pane.
pub struct ExplorerStorage {
    engine: StorageEngine,
    cache_dir: PathBuf,
    listeners: Vec<Sender<StorageEvent>>,
}

impl ExplorerStorage {
    pub fn new(cache_dir: PathBuf) -> Self {
        ExplorerStorage {
            engine: StorageEngine::new(),
            cache_dir,
            listeners: Vec::new(),
        }
    }

    /// Takes an already scanned/loaded engine (used by demos and tests).
    pub fn from_engine(engine: StorageEngine, cache_dir: PathBuf) -> Self {
        ExplorerStorage {
            engine,
            cache_dir,
            listeners: Vec::new(),
        }
    }

    /// Subscribe to scan/cache events. The receiver is polled by the UI thread.
    pub fn subscribe(&mut self) -> Receiver<StorageEvent> {
        let (tx, rx) = channel();
        self.listeners.push(tx);
        rx
    }

    fn emit(&self, event: StorageEvent) {
        for l in &self.listeners {
            let _ = l.send(event.clone());
        }
    }

    pub fn engine(&self) -> &StorageEngine {
        &self.engine
    }

    pub fn engine_mut(&mut self) -> &mut StorageEngine {
        &mut self.engine
    }

    /// Deterministic per-root snapshot path inside the configured cache dir.
    pub fn cache_path_for(&self, root: &Path) -> PathBuf {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for b in root
            .to_string_lossy()
            .trim_end_matches('\\')
            .to_lowercase()
            .bytes()
        {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01B3);
        }
        self.cache_dir.join(format!("{h:016x}.snap"))
    }

    pub fn load_cache_for(&mut self, root: &Path) -> std::io::Result<bool> {
        let path = self.cache_path_for(root);
        if !path.exists() {
            return Ok(false);
        }
        match self.engine.load_cache(&path) {
            Ok(()) => {
                let state = self.engine.cache_state(root);
                self.emit(StorageEvent::CacheLoaded {
                    root: root.to_path_buf(),
                    state,
                });
                Ok(true)
            }
            // An old or corrupt snapshot is not an error for Explorer: it is
            // simply not a cache, and the caller rescans.
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub fn save_cache_for(&self, root: &Path) -> std::io::Result<()> {
        let path = self.cache_path_for(root);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        self.engine.save_cache(&path)
    }

    pub fn scan(
        &mut self,
        root: &Path,
        cancel: Arc<AtomicBool>,
        progress: Arc<Progress>,
        opts: WalkOptions,
    ) -> ScanSummary {
        self.emit(StorageEvent::ScanStarted {
            root: root.to_path_buf(),
        });
        let summary = self.engine.scan_path_opts(root, cancel, progress, opts);
        if summary.cancelled {
            self.emit(StorageEvent::ScanCancelled);
        } else {
            // The engine already recorded the journal position captured before
            // the walk; never re-stamp it here (that would skip changes made
            // during the scan).
            self.emit(StorageEvent::ScanProgress {
                entries: summary.entries,
                bytes: summary.bytes,
            });
            if let Err(e) = self.save_cache_for(root) {
                self.emit(StorageEvent::CacheError {
                    message: e.to_string(),
                });
            }
            self.emit(StorageEvent::ScanFinished { summary });
        }
        summary
    }

    /// Applies USN changes to the loaded snapshot (see
    /// [`StorageEngine::refresh_from_journal`]). The cache is rewritten on success.
    pub fn refresh(
        &mut self,
        root: &Path,
        cancel: Arc<AtomicBool>,
        progress: Arc<Progress>,
        opts: WalkOptions,
    ) -> RefreshOutcome {
        let outcome = self
            .engine
            .refresh_from_journal(root, cancel, progress, opts);
        if matches!(
            outcome,
            RefreshOutcome::Applied { .. } | RefreshOutcome::UpToDate
        ) {
            if let Err(e) = self.save_cache_for(root) {
                self.emit(StorageEvent::CacheError {
                    message: e.to_string(),
                });
            }
        }
        self.emit(StorageEvent::RefreshApplied {
            outcome: outcome.clone(),
        });
        outcome
    }

    pub fn journal_at(&self, path: &Path) -> Option<Journal> {
        crate::usn::query(path)
    }

    /// Instant cached size for the Explorer size column.
    pub fn folder_size(&self, path: &Path, metric: Metric) -> Option<u64> {
        self.engine.folder_size(path, metric)
    }

    pub fn folder_summary(&self, path: &Path) -> Option<FolderSummary> {
        let tree = self.engine.tree()?;
        let id = self.engine.index()?.get(path).or_else(|| tree.find(path))?;
        Some(FolderSummary {
            path: tree.path(id),
            logical: tree.weight(id, Metric::Logical),
            allocated: tree.weight(id, Metric::Allocated),
            physical: tree.weight(id, Metric::Physical),
            files: tree.files(id),
            folders: tree.dirs(id),
        })
    }

    /// Direct children with the selected metric, largest first.
    pub fn children(&self, path: &Path, metric: Metric) -> Vec<FolderItem> {
        let Some(tree) = self.engine.tree() else {
            return Vec::new();
        };
        let Some(id) = self
            .engine
            .index()
            .and_then(|i| i.get(path))
            .or_else(|| tree.find(path))
        else {
            return Vec::new();
        };
        let mut kids: Vec<u32> = tree.children(id).collect();
        kids.sort_unstable_by(|&a, &b| {
            tree.weight(b, metric)
                .cmp(&tree.weight(a, metric))
                .then_with(|| tree.name(a).cmp(&tree.name(b)))
        });
        kids.into_iter()
            .map(|c| FolderItem {
                id: c,
                path: tree.path(c),
                name: tree.name(c),
                size: tree.weight(c, metric),
                is_dir: tree.is_dir(c),
            })
            .collect()
    }

    /// Largest files below `path`.
    pub fn largest_files(&self, path: &Path, n: usize, metric: Metric) -> Vec<FolderItem> {
        let Some(tree) = self.engine.tree() else {
            return Vec::new();
        };
        let Some(id) = self
            .engine
            .index()
            .and_then(|i| i.get(path))
            .or_else(|| tree.find(path))
        else {
            return Vec::new();
        };
        tree.top_files(id, n, metric)
            .into_iter()
            .map(|c| FolderItem {
                id: c,
                path: tree.path(c),
                name: tree.name(c),
                size: tree.weight(c, metric),
                is_dir: false,
            })
            .collect()
    }

    /// Treemap layout for one folder, capped to keep a frame bounded.
    pub fn treemap(
        &self,
        path: &Path,
        bounds: Rect,
        metric: Metric,
        min_side: f32,
        max_items: usize,
    ) -> Vec<TreemapItem> {
        let Some(tree) = self.engine.tree() else {
            return Vec::new();
        };
        let Some(id) = self
            .engine
            .index()
            .and_then(|i| i.get(path))
            .or_else(|| tree.find(path))
        else {
            return Vec::new();
        };
        let mut kids: Vec<u32> = tree
            .children(id)
            .filter(|&c| tree.weight(c, metric) > 0)
            .collect();
        kids.sort_unstable_by(|&a, &b| tree.weight(b, metric).cmp(&tree.weight(a, metric)));
        kids.truncate(max_items.max(1));
        let weights: Vec<u64> = kids.iter().map(|&k| tree.weight(k, metric)).collect();
        let rects = squarify(&weights, bounds);
        kids.into_iter()
            .zip(rects)
            .filter(|(_, r)| r.w >= min_side && r.h >= min_side)
            .map(|(c, rect)| TreemapItem {
                id: c,
                path: tree.path(c),
                name: tree.name(c),
                size: tree.weight(c, metric),
                is_dir: tree.is_dir(c),
                rect,
            })
            .collect()
    }

    /// Full path of a treemap/dir id.
    pub fn path_of(&self, id: u32) -> Option<PathBuf> {
        self.engine.tree().map(|t| t.path(id))
    }

    pub fn parent_of(&self, id: u32) -> Option<u32> {
        self.engine.tree().and_then(|t| t.parent(id))
    }

    /// Explorer date groups for the direct children of `path`, in canonical
    /// order (empty groups included). Sizes are sorted largest first inside
    /// each group.
    pub fn group_children_by_date(
        &self,
        path: &Path,
        metric: Metric,
        now_filetime: i64,
        tz_offset_minutes: i32,
        first_day_of_week: u32,
    ) -> Vec<(DateGroup, Vec<FolderItem>)> {
        let children = self.children(path, metric);
        let tree = self.engine.tree();
        let mut groups: Vec<(DateGroup, Vec<FolderItem>)> =
            DateGroup::ALL.iter().map(|&g| (g, Vec::new())).collect();
        let Some(tree) = tree else { return groups };
        for c in children {
            let g = date_group(
                tree.modified(c.id),
                now_filetime,
                tz_offset_minutes,
                first_day_of_week,
            );
            if let Some(slot) = groups.iter_mut().find(|(k, _)| *k == g) {
                slot.1.push(c);
            }
        }
        groups
    }
}

/// Current time as a Windows FILETIME (100 ns since 1601), without FFI.
pub fn now_filetime() -> i64 {
    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    (d.as_secs() as i64 + 11_644_473_600) * 10_000_000 + d.subsec_nanos() as i64 / 100
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Metric;

    fn ft(y: i32, m: u32, d: u32) -> i64 {
        filetime_from_civil(y, m, d, 12, 0, 0)
    }

    #[test]
    fn civil_roundtrip() {
        for (y, m, d) in [
            (1601, 1, 1),
            (1970, 1, 1),
            (2000, 2, 29),
            (2026, 12, 19),
            (2027, 1, 1),
        ] {
            let days = days_from_civil(y, m, d);
            assert_eq!(civil_from_days(days), (y, m, d));
        }
    }

    #[test]
    fn explorer_date_groups() {
        let now = ft(2026, 12, 19); // Saturday
                                    // Week starts Sunday (0).
        assert_eq!(date_group(ft(2026, 12, 19), now, 0, 0), DateGroup::Today);
        assert_eq!(
            date_group(ft(2026, 12, 18), now, 0, 0),
            DateGroup::Yesterday
        );
        assert_eq!(
            date_group(ft(2026, 12, 16), now, 0, 0),
            DateGroup::EarlierThisWeek
        );
        assert_eq!(date_group(ft(2026, 12, 12), now, 0, 0), DateGroup::LastWeek);
        assert_eq!(
            date_group(ft(2026, 12, 3), now, 0, 0),
            DateGroup::EarlierThisMonth
        );
        assert_eq!(
            date_group(ft(2026, 11, 20), now, 0, 0),
            DateGroup::LastMonth
        );
        assert_eq!(date_group(ft(2025, 12, 20), now, 0, 0), DateGroup::Older);
        // A Monday-first locale moves the week boundary: 14 Dec is Monday.
        assert_eq!(
            date_group(ft(2026, 12, 14), now, 0, 1),
            DateGroup::EarlierThisWeek
        );
        assert_eq!(date_group(ft(2026, 12, 13), now, 0, 1), DateGroup::LastWeek);
    }

    #[test]
    fn date_groups_across_month_and_year_boundaries() {
        let now = ft(2027, 1, 2); // Saturday
        assert_eq!(date_group(ft(2027, 1, 1), now, 0, 0), DateGroup::Yesterday);
        assert_eq!(
            date_group(ft(2026, 12, 31), now, 0, 0),
            DateGroup::EarlierThisWeek
        );
        assert_eq!(date_group(ft(2026, 12, 20), now, 0, 0), DateGroup::LastWeek);
        assert_eq!(
            date_group(ft(2026, 12, 19), now, 0, 0),
            DateGroup::LastMonth
        );
        assert_eq!(date_group(ft(2026, 11, 30), now, 0, 0), DateGroup::Older);
        // Time-zone offset shifts the local day.
        let now = ft(2027, 1, 2);
        assert_eq!(date_group(ft(2027, 1, 1), now, 60, 0), DateGroup::Yesterday);
        assert_eq!(
            date_group(ft(2027, 1, 1), now, -600, 0),
            DateGroup::Yesterday
        );
    }

    fn temp_tree(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("lyfe-explorer-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(root.join("top.txt"), vec![1u8; 100]).unwrap();
        std::fs::write(root.join("a/one.bin"), vec![2u8; 1000]).unwrap();
        std::fs::write(root.join("b/two.bin"), vec![3u8; 500]).unwrap();
        root
    }

    #[test]
    fn cached_sizes_and_treemap_navigation() {
        let root = temp_tree("api");
        let cache =
            std::env::temp_dir().join(format!("lyfe-explorer-cache-{}", std::process::id()));
        std::fs::create_dir_all(&cache).unwrap();
        let mut ex = ExplorerStorage::new(cache.clone());
        let _rx = ex.subscribe();
        ex.scan(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            WalkOptions {
                threads: 4,
                ..Default::default()
            },
        );
        assert_eq!(ex.folder_size(&root.join("a"), Metric::Logical), Some(1000));
        let summary = ex.folder_summary(&root).unwrap();
        assert_eq!((summary.logical, summary.files), (1600, 3));
        let items = ex.treemap(
            &root,
            Rect::new(0.0, 0.0, 800.0, 400.0),
            Metric::Logical,
            1.0,
            100,
        );
        assert_eq!(items.len(), 3, "three direct children");
        let biggest = &items[0];
        assert_eq!(biggest.path, root.join("a"));
        assert!(ex.parent_of(biggest.id).is_some());
        let groups = ex.group_children_by_date(&root, Metric::Logical, ft(2026, 12, 19), 0, 0);
        assert_eq!(groups.len(), DateGroup::ALL.len());
        assert_eq!(groups[0].1.len(), 3, "everything was just created");
        // Cache round-trip through the facade.
        let mut back = ExplorerStorage::new(cache.clone());
        assert!(back.load_cache_for(&root).unwrap());
        assert_eq!(
            back.folder_size(&root.join("b"), Metric::Logical),
            Some(500)
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn an_unreadable_cache_is_treated_as_absent() {
        let cache = std::env::temp_dir().join(format!("lyfe-explorer-bad-{}", std::process::id()));
        std::fs::create_dir_all(&cache).unwrap();
        let root = std::env::temp_dir().join("lyfe-explorer-no-such-root");
        let mut ex = ExplorerStorage::new(cache.clone());
        let p = ex.cache_path_for(&root);
        std::fs::write(&p, b"not a snapshot").unwrap();
        assert!(!ex.load_cache_for(&root).unwrap());
        let _ = std::fs::remove_dir_all(&cache);
    }
}
