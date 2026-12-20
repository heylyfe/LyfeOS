//! Storage Changes: read-only comparison of two consecutive complete scans.
//!
//! Compares two [`Tree`] snapshots of *matching scope* and reports additions,
//! deletions, growth/shrinkage and stable-identity moves/renames. The comparison
//! is strictly read-only: no cleanup, no scheduling, no resident monitor, no
//! persistence. History is an in-memory bounded deque owned by the caller.
//!
//! Semantics (also documented in `apps/storage/README.md`):
//!
//! * **Scope fingerprint** = normalized (lowercased, trailing-backslash-trimmed)
//!   canonical root + [`ScanSource`] + ADS-enabled flag. Walker options that do
//!   not change membership (thread count, queue cap, priority) are excluded.
//!   Mismatched scope is refused, never guessed.
//! * **Completeness gate**: either scan cancelled, with skipped entries, or with
//!   any inaccessible entry (including the root) is refused. A refused comparison
//!   produces no deletions and no history insertion, so a partial scan can never
//!   be interpreted as mass deletion. Corrupt/unreadable caches fail at load.
//! * **Metrics**: Logical and Allocated are name-summed per the engine's own
//!   definitions (a hard-linked file counts once per name); Physical is
//!   object-de-duplicated via `counted_allocated`. Entry deltas carry all three
//!   metrics name-attributed; [`ChangeSet::object_physical`] carries the
//!   authoritative per-file-identity physical deltas for hard-link objects.
//!   Sum of entry logical/allocated deltas equals the tree-total delta; sum of
//!   object physical deltas (id-keyed objects) plus entry physical deltas
//!   (path-keyed, id-less objects) equals the tree physical-total delta.
//! * **Moves/renames**: a non-zero file id present in both scans with exactly one
//!   name on each side and no path overlap is reported as one `Moved` change.
//!   Zero or ambiguous identity falls back to path-based add/delete and sets
//!   [`ChangeSet::stable_move_detection`] to false. Identity is the Win32 file id
//!   within one scope/volume; id reuse across the scan interval can misattribute
//!   (documented limitation, same class as timestamp forging).
//! * **Threshold**: the full [`ChangeSet`] is always unfiltered. The configurable
//!   threshold (default 500 MiB) only gates the [`ChangeSet::material`] view.
//!   Additions/deletions/moves use the entry's logical size; modifications use the
//!   largest absolute per-metric delta; object physical changes use |delta|.
//!   Inclusion is `magnitude >= threshold`; threshold 0 includes everything.
//! * **History**: [`ChangeHistory`] is an in-memory bounded deque of complete
//!   ChangeSets (default capacity 8, configurable). Oldest eviction; capacity 0
//!   retains nothing; refused comparisons are never inserted.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use crate::model::{Metric, ScanSource, Tree, FLAG_INACCESSIBLE};

/// Default material-view threshold: 500 MiB, in bytes.
pub const DEFAULT_THRESHOLD_BYTES: u64 = 500 * 1024 * 1024;
/// Default bounded-history capacity (complete ChangeSets retained in memory).
pub const DEFAULT_HISTORY_CAPACITY: usize = 8;

/// Everything about a scan that can change which entries exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeFingerprint {
    /// Normalized root: lowercased, trailing backslashes trimmed.
    pub root: String,
    pub source: ScanSource,
    pub ads_enabled: bool,
}

fn normalize_root(root: &Path) -> String {
    let s = root.to_string_lossy().to_lowercase();
    let trimmed = s.trim_end_matches('\\');
    if trimmed.is_empty() {
        s
    } else {
        trimmed.to_string()
    }
}

impl ScopeFingerprint {
    pub fn of(tree: &Tree) -> Self {
        ScopeFingerprint {
            root: normalize_root(tree.root()),
            source: tree.source(),
            ads_enabled: tree.ads_enabled(),
        }
    }
}

/// Why a comparison was refused. A refusal always means: no ChangeSet, no
/// deletions, no history insertion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    ScopeMismatch {
        old: ScopeFingerprint,
        new: ScopeFingerprint,
    },
    OldIncomplete(&'static str),
    NewIncomplete(&'static str),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::ScopeMismatch { old, new } => write!(
                f,
                "scope mismatch: old {{ root={:?}, source={:?}, ads={} }} vs new {{ root={:?}, source={:?}, ads={} }}",
                old.root, old.source, old.ads_enabled, new.root, new.source, new.ads_enabled
            ),
            Refusal::OldIncomplete(r) => write!(f, "old scan incomplete: {r}"),
            Refusal::NewIncomplete(r) => write!(f, "new scan incomplete: {r}"),
        }
    }
}

/// Load failure (corrupt/unreadable cache) or a refused comparison.
#[derive(Debug)]
pub enum CompareError {
    Load {
        path: PathBuf,
        source: std::io::Error,
    },
    Refused(Refusal),
}

impl std::fmt::Display for CompareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CompareError::Load { path, source } => {
                write!(f, "cannot load {}: {source}", path.display())
            }
            CompareError::Refused(r) => write!(f, "{r}"),
        }
    }
}

/// Exact per-metric byte deltas (new minus old).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ByteDelta {
    pub logical: i64,
    pub allocated: i64,
    pub physical: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Deleted,
    Modified,
    Moved,
}

/// One name-level (path-level) change. Paths are relative to the scope root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryChange {
    pub kind: ChangeKind,
    pub is_dir: bool,
    /// New path (for `Moved`: the destination). Relative to the scope root.
    pub path: PathBuf,
    /// Old path, only for `Moved`.
    pub from_path: Option<PathBuf>,
    pub file_id: u64,
    /// Own size used for threshold magnitude: new size for Added/Modified/Moved,
    /// old size for Deleted.
    pub size: u64,
    /// Name-attributed deltas. For hard-link objects the physical attribution can
    /// shift between names when the primary (counted) name changes; see
    /// [`ChangeSet::object_physical`] for the authoritative object-level view.
    pub delta: ByteDelta,
    pub old_mtime: i64,
    pub new_mtime: i64,
}

/// Authoritative physical delta for one file identity (hard-link object).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectPhysicalChange {
    pub file_id: u64,
    pub old_paths: Vec<PathBuf>,
    pub new_paths: Vec<PathBuf>,
    /// new counted-allocated sum minus old counted-allocated sum.
    pub delta: i64,
}

/// The full, unfiltered result of comparing two complete matching-scope scans.
#[derive(Debug, Clone)]
pub struct ChangeSet {
    pub scope: ScopeFingerprint,
    pub old_journal: Option<(u64, i64)>,
    pub new_journal: Option<(u64, i64)>,
    pub entries: Vec<EntryChange>,
    /// Non-zero physical deltas per file identity (hard-link-aware).
    pub object_physical: Vec<ObjectPhysicalChange>,
    /// Tree-total deltas (new root weight minus old root weight), all metrics.
    pub net: ByteDelta,
    /// False when any compared file entry lacked a stable id or an object had an
    /// ambiguous name-set diff; in that case moves fell back to add/delete.
    pub stable_move_detection: bool,
    pub zero_identity_entries: usize,
    pub ambiguous_objects: usize,
}

impl ChangeSet {
    pub fn additions(&self) -> impl Iterator<Item = &EntryChange> {
        self.entries.iter().filter(|e| e.kind == ChangeKind::Added)
    }
    pub fn deletions(&self) -> impl Iterator<Item = &EntryChange> {
        self.entries
            .iter()
            .filter(|e| e.kind == ChangeKind::Deleted)
    }
    /// Modified entries with at least one positive metric delta.
    pub fn growth(&self) -> impl Iterator<Item = &EntryChange> {
        self.entries.iter().filter(|e| {
            e.kind == ChangeKind::Modified
                && (e.delta.logical > 0 || e.delta.allocated > 0 || e.delta.physical > 0)
        })
    }
    /// Modified entries with at least one negative metric delta. An entry can
    /// appear in both growth() and shrinkage() when metrics disagree; the full
    /// `entries` list is authoritative and nothing is hidden.
    pub fn shrinkage(&self) -> impl Iterator<Item = &EntryChange> {
        self.entries.iter().filter(|e| {
            e.kind == ChangeKind::Modified
                && (e.delta.logical < 0 || e.delta.allocated < 0 || e.delta.physical < 0)
        })
    }
    pub fn moves(&self) -> impl Iterator<Item = &EntryChange> {
        self.entries.iter().filter(|e| e.kind == ChangeKind::Moved)
    }

    /// The material/significant view. The full ChangeSet is retained untouched;
    /// this only filters a derived view. Threshold 0 includes everything;
    /// otherwise inclusion is `magnitude >= threshold` (exact boundary included).
    pub fn material(&self, threshold: u64) -> MaterialChanges {
        let magnitude = |e: &EntryChange| -> u64 {
            match e.kind {
                ChangeKind::Added | ChangeKind::Deleted | ChangeKind::Moved => e.size,
                ChangeKind::Modified => e
                    .delta
                    .logical
                    .unsigned_abs()
                    .max(e.delta.allocated.unsigned_abs())
                    .max(e.delta.physical.unsigned_abs()),
            }
        };
        let include = |m: u64| threshold == 0 || m >= threshold;
        let mut out = MaterialChanges {
            threshold,
            entries: Vec::new(),
            object_physical: Vec::new(),
            omitted_entries: 0,
            omitted_objects: 0,
        };
        for e in &self.entries {
            if include(magnitude(e)) {
                out.entries.push(e.clone());
            } else {
                out.omitted_entries += 1;
            }
        }
        for o in &self.object_physical {
            if include(o.delta.unsigned_abs()) {
                out.object_physical.push(o.clone());
            } else {
                out.omitted_objects += 1;
            }
        }
        out
    }
}

/// Filtered view of a [`ChangeSet`]; the source ChangeSet keeps everything.
#[derive(Debug, Clone)]
pub struct MaterialChanges {
    pub threshold: u64,
    pub entries: Vec<EntryChange>,
    pub object_physical: Vec<ObjectPhysicalChange>,
    pub omitted_entries: usize,
    pub omitted_objects: usize,
}

/// In-memory bounded history of complete ChangeSets. No persistence, no monitor.
pub struct ChangeHistory {
    capacity: usize,
    sets: VecDeque<ChangeSet>,
}

impl ChangeHistory {
    /// Capacity 0 retains nothing: comparisons still succeed and are returned to
    /// the caller, but `push` drops them immediately.
    pub fn new(capacity: usize) -> Self {
        ChangeHistory {
            capacity,
            sets: VecDeque::new(),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.sets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }

    /// Oldest first.
    pub fn iter(&self) -> impl Iterator<Item = &ChangeSet> {
        self.sets.iter()
    }

    pub fn latest(&self) -> Option<&ChangeSet> {
        self.sets.back()
    }

    /// Inserts a complete ChangeSet, evicting the oldest when full. Capacity 0
    /// drops the set immediately.
    pub fn push(&mut self, set: ChangeSet) {
        if self.capacity == 0 {
            return;
        }
        while self.sets.len() >= self.capacity {
            self.sets.pop_front();
        }
        self.sets.push_back(set);
    }
}

/// One entry as extracted from a tree for comparison.
struct NameRec {
    key: String,
    path: PathBuf,
    is_dir: bool,
    file_id: u64,
    size: u64,
    allocated: u64,
    counted: u64,
    mtime: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ObjKey {
    Id(u64),
    Path(String),
}

fn obj_key(r: &NameRec) -> ObjKey {
    if r.file_id != 0 {
        ObjKey::Id(r.file_id)
    } else {
        ObjKey::Path(r.key.clone())
    }
}

/// Depth-first collection of every filled entry with its root-relative path.
fn collect(tree: &Tree) -> Vec<NameRec> {
    let mut out = Vec::with_capacity(tree.len().saturating_sub(1));
    let mut stack: Vec<(u32, PathBuf)> = Vec::new();
    for c in tree.children(0) {
        stack.push((c, PathBuf::from(tree.name_os(c))));
    }
    while let Some((id, rel)) = stack.pop() {
        let is_dir = tree.is_dir(id);
        out.push(NameRec {
            key: rel.to_string_lossy().to_lowercase(),
            path: rel.clone(),
            is_dir,
            file_id: tree.file_id(id),
            size: tree.own_size(id),
            allocated: tree.own_allocated(id),
            counted: tree.own_counted_allocated(id),
            mtime: tree.modified(id),
        });
        if is_dir {
            for c in tree.children(id) {
                stack.push((c, rel.join(tree.name_os(c))));
            }
        }
    }
    out
}

/// Why a scan is not complete, if it is not. Any inaccessible entry (including
/// the root), skipped entries or cancellation invalidates the whole scan for
/// comparison purposes: missing entries must never read as deletions.
fn incompleteness(tree: &Tree) -> Option<&'static str> {
    if tree.cancelled() {
        return Some("scan was cancelled");
    }
    if tree.skipped() != 0 {
        return Some("scan skipped entries");
    }
    for i in 0..tree.len() as u32 {
        if tree.flags(i) & FLAG_INACCESSIBLE != 0 {
            return Some("scan hit inaccessible entries");
        }
    }
    None
}

/// Compares two trees. Both must be successful, complete scans of matching
/// scope; otherwise an explicit [`Refusal`] is returned with no ChangeSet.
pub fn compare(old: &Tree, new: &Tree) -> Result<ChangeSet, Refusal> {
    let old_scope = ScopeFingerprint::of(old);
    let new_scope = ScopeFingerprint::of(new);
    if old_scope != new_scope {
        return Err(Refusal::ScopeMismatch {
            old: old_scope,
            new: new_scope,
        });
    }
    if let Some(r) = incompleteness(old) {
        return Err(Refusal::OldIncomplete(r));
    }
    if let Some(r) = incompleteness(new) {
        return Err(Refusal::NewIncomplete(r));
    }

    let old_recs = collect(old);
    let new_recs = collect(new);

    let mut old_objects: HashMap<ObjKey, Vec<&NameRec>> = HashMap::new();
    let mut new_objects: HashMap<ObjKey, Vec<&NameRec>> = HashMap::new();
    for r in &old_recs {
        old_objects.entry(obj_key(r)).or_default().push(r);
    }
    for r in &new_recs {
        new_objects.entry(obj_key(r)).or_default().push(r);
    }

    let mut entries: Vec<EntryChange> = Vec::new();
    let mut object_physical: Vec<ObjectPhysicalChange> = Vec::new();
    let mut stable_move_detection = true;
    let mut zero_identity_entries = 0usize;
    let mut ambiguous_objects = 0usize;

    let mut keys: Vec<&ObjKey> = old_objects.keys().collect();
    for k in new_objects.keys() {
        if !old_objects.contains_key(k) {
            keys.push(k);
        }
    }
    keys.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));

    for key in keys {
        let empty: Vec<&NameRec> = Vec::new();
        let olds = old_objects.get(key).unwrap_or(&empty);
        let news = new_objects.get(key).unwrap_or(&empty);

        let mut old_by_path: HashMap<String, &NameRec> = HashMap::new();
        for r in olds.iter() {
            old_by_path.insert(r.key.clone(), *r);
        }
        let mut new_by_path: HashMap<String, &NameRec> = HashMap::new();
        for r in news.iter() {
            new_by_path.insert(r.key.clone(), *r);
        }

        // Identity bookkeeping for files (directories keep moving parts out of
        // the stability flag; their ids are not used for move detection here).
        for r in olds.iter().chain(news.iter()) {
            if !r.is_dir && r.file_id == 0 {
                zero_identity_entries += 1;
                stable_move_detection = false;
            }
        }

        // Names present in both scans at the same path.
        let mut common: Vec<&String> = old_by_path
            .keys()
            .filter(|k| new_by_path.contains_key(*k))
            .collect();
        common.sort();
        let has_common = !common.is_empty();
        for k in common {
            let o = *old_by_path.get(k).unwrap();
            let n = *new_by_path.get(k).unwrap();
            let delta = ByteDelta {
                logical: n.size as i64 - o.size as i64,
                allocated: n.allocated as i64 - o.allocated as i64,
                physical: n.counted as i64 - o.counted as i64,
            };
            // Directories carry no own bytes; skip pure dir mtime churn.
            let changed = if o.is_dir {
                delta.logical != 0 || delta.allocated != 0 || delta.physical != 0
            } else {
                delta.logical != 0
                    || delta.allocated != 0
                    || delta.physical != 0
                    || n.mtime != o.mtime
            };
            if changed {
                entries.push(EntryChange {
                    kind: ChangeKind::Modified,
                    is_dir: o.is_dir,
                    path: n.path.clone(),
                    from_path: None,
                    file_id: n.file_id,
                    size: n.size,
                    delta,
                    old_mtime: o.mtime,
                    new_mtime: n.mtime,
                });
            }
        }

        let mut old_only: Vec<&NameRec> = old_by_path
            .iter()
            .filter(|(k, _)| !new_by_path.contains_key(*k))
            .map(|(_, r)| *r)
            .collect();
        let mut new_only: Vec<&NameRec> = new_by_path
            .iter()
            .filter(|(k, _)| !old_by_path.contains_key(*k))
            .map(|(_, r)| *r)
            .collect();
        old_only.sort_by(|a, b| a.key.cmp(&b.key));
        new_only.sort_by(|a, b| a.key.cmp(&b.key));

        let id = match key {
            ObjKey::Id(id) => Some(*id),
            ObjKey::Path(_) => None,
        };

        // Stable move/rename: same non-zero identity, exactly one name on each
        // side, and no name common to both scans (multi-name churn is
        // ambiguous and falls back to add/delete below).
        let is_move = id.is_some() && old_only.len() == 1 && new_only.len() == 1 && !has_common;
        if is_move {
            let o = old_only[0];
            let n = new_only[0];
            entries.push(EntryChange {
                kind: ChangeKind::Moved,
                is_dir: n.is_dir,
                path: n.path.clone(),
                from_path: Some(o.path.clone()),
                file_id: n.file_id,
                size: n.size,
                delta: ByteDelta {
                    logical: n.size as i64 - o.size as i64,
                    allocated: n.allocated as i64 - o.allocated as i64,
                    physical: n.counted as i64 - o.counted as i64,
                },
                old_mtime: o.mtime,
                new_mtime: n.mtime,
            });
        } else {
            if id.is_some() && !old_only.is_empty() && !new_only.is_empty() {
                // Multi-name identity with churn on both sides: which name
                // became which is ambiguous; never guess.
                ambiguous_objects += 1;
                stable_move_detection = false;
            }
            for o in old_only {
                entries.push(EntryChange {
                    kind: ChangeKind::Deleted,
                    is_dir: o.is_dir,
                    path: o.path.clone(),
                    from_path: None,
                    file_id: o.file_id,
                    size: o.size,
                    delta: ByteDelta {
                        logical: -(o.size as i64),
                        allocated: -(o.allocated as i64),
                        physical: -(o.counted as i64),
                    },
                    old_mtime: o.mtime,
                    new_mtime: 0,
                });
            }
            for n in new_only {
                entries.push(EntryChange {
                    kind: ChangeKind::Added,
                    is_dir: n.is_dir,
                    path: n.path.clone(),
                    from_path: None,
                    file_id: n.file_id,
                    size: n.size,
                    delta: ByteDelta {
                        logical: n.size as i64,
                        allocated: n.allocated as i64,
                        physical: n.counted as i64,
                    },
                    old_mtime: 0,
                    new_mtime: n.mtime,
                });
            }
        }

        // Authoritative object-level physical delta for id-keyed objects.
        if let Some(id) = id {
            let old_sum: u64 = olds.iter().map(|r| r.counted).sum();
            let new_sum: u64 = news.iter().map(|r| r.counted).sum();
            let delta = new_sum as i64 - old_sum as i64;
            if delta != 0 {
                object_physical.push(ObjectPhysicalChange {
                    file_id: id,
                    old_paths: olds.iter().map(|r| r.path.clone()).collect(),
                    new_paths: news.iter().map(|r| r.path.clone()).collect(),
                    delta,
                });
            }
        }
    }

    entries.sort_by(|a, b| {
        a.path
            .to_string_lossy()
            .to_lowercase()
            .cmp(&b.path.to_string_lossy().to_lowercase())
            .then(a.kind_tag().cmp(&b.kind_tag()))
    });

    let net = ByteDelta {
        logical: new.weight(0, Metric::Logical) as i64 - old.weight(0, Metric::Logical) as i64,
        allocated: new.weight(0, Metric::Allocated) as i64
            - old.weight(0, Metric::Allocated) as i64,
        physical: new.weight(0, Metric::Physical) as i64 - old.weight(0, Metric::Physical) as i64,
    };

    Ok(ChangeSet {
        scope: new_scope,
        old_journal: old.journal(),
        new_journal: new.journal(),
        entries,
        object_physical,
        net,
        stable_move_detection,
        zero_identity_entries,
        ambiguous_objects,
    })
}

impl EntryChange {
    fn kind_tag(&self) -> u8 {
        match self.kind {
            ChangeKind::Added => 0,
            ChangeKind::Deleted => 1,
            ChangeKind::Modified => 2,
            ChangeKind::Moved => 3,
        }
    }
}

/// Compares then records into history only on success. Refused comparisons
/// leave the history untouched.
pub fn compare_and_record(
    old: &Tree,
    new: &Tree,
    history: &mut ChangeHistory,
) -> Result<ChangeSet, Refusal> {
    let set = compare(old, new)?;
    history.push(set.clone());
    Ok(set)
}

/// Loads two snapshot caches (validating magic, version, structure and CRC) and
/// compares them. Corrupt or unreadable caches are load errors, never
/// comparisons.
pub fn compare_caches(old_path: &Path, new_path: &Path) -> Result<ChangeSet, CompareError> {
    let old = crate::cache::load(old_path).map_err(|source| CompareError::Load {
        path: old_path.to_path_buf(),
        source,
    })?;
    let new = crate::cache::load(new_path).map_err(|source| CompareError::Load {
        path: new_path.to_path_buf(),
        source,
    })?;
    compare(&old, &new).map_err(CompareError::Refused)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Chunk, RawEntry, FLAG_HARDLINK_DUP};
    use std::ffi::OsString;

    fn file(name: &str, size: u64, alloc: u64, counted: u64, id: u64, mtime: i64) -> RawEntry {
        RawEntry {
            name: OsString::from(name),
            is_dir: false,
            size,
            allocated: alloc,
            counted_allocated: counted,
            ads_allocated: 0,
            file_id: id,
            mtime,
            flags: 0,
        }
    }

    fn dup_file(name: &str, size: u64, alloc: u64, id: u64, mtime: i64) -> RawEntry {
        let mut e = file(name, size, alloc, 0, id, mtime);
        e.flags = FLAG_HARDLINK_DUP;
        e
    }

    fn dir(name: &str, id: u64, mtime: i64) -> RawEntry {
        RawEntry::dir(OsString::from(name), id, mtime, 0)
    }

    /// Builds a tree from (parent_id, entries) groups. Groups must be ordered so
    /// parents appear before their children (parent ids stay smaller).
    fn build(root: &str, groups: Vec<(u32, Vec<RawEntry>)>) -> Tree {
        let mut chunks = Vec::new();
        let mut next = 1u32;
        for (parent, entries) in groups {
            let base = next;
            next += entries.len() as u32;
            chunks.push(Chunk {
                base,
                parent,
                entries,
            });
        }
        Tree::assemble(PathBuf::from(root), next, chunks, 0, false)
    }

    fn build_full(
        root: &str,
        groups: Vec<(u32, Vec<RawEntry>)>,
        skipped: u32,
        cancelled: bool,
    ) -> Tree {
        let mut chunks = Vec::new();
        let mut next = 1u32;
        for (parent, entries) in groups {
            let base = next;
            next += entries.len() as u32;
            chunks.push(Chunk {
                base,
                parent,
                entries,
            });
        }
        Tree::assemble(PathBuf::from(root), next, chunks, skipped, cancelled)
    }

    // -- scope ---------------------------------------------------------------

    #[test]
    fn matching_scope_accepted() {
        let a = build(
            "C:\\data",
            vec![(0, vec![file("a.txt", 100, 4096, 4096, 1, 1)])],
        );
        let b = build(
            "c:\\DATA\\",
            vec![(0, vec![file("a.txt", 100, 4096, 4096, 1, 1)])],
        );
        assert!(compare(&a, &b).is_ok());
    }

    #[test]
    fn scope_mismatch_refused() {
        let base = || {
            build(
                "C:\\data",
                vec![(0, vec![file("a.txt", 100, 4096, 4096, 1, 1)])],
            )
        };
        // root mismatch
        let other_root = build(
            "C:\\other",
            vec![(0, vec![file("a.txt", 100, 4096, 4096, 1, 1)])],
        );
        assert!(matches!(
            compare(&base(), &other_root),
            Err(Refusal::ScopeMismatch { .. })
        ));
        // source mismatch
        let mut mft = base();
        mft.set_source(ScanSource::Mft);
        assert!(matches!(
            compare(&base(), &mft),
            Err(Refusal::ScopeMismatch { .. })
        ));
        // ADS mismatch
        let mut ads = base();
        ads.set_ads_enabled(true);
        assert!(matches!(
            compare(&base(), &ads),
            Err(Refusal::ScopeMismatch { .. })
        ));
    }

    // -- completeness gate ----------------------------------------------------

    #[test]
    fn partial_scans_refused_no_deletions_no_history() {
        let complete = || {
            build(
                "C:\\data",
                vec![(0, vec![file("a.txt", 100, 4096, 4096, 1, 1)])],
            )
        };
        let empty = || build("C:\\data", vec![]);

        // cancelled old scan
        let cancelled = build_full("C:\\data", vec![], 0, true);
        // skipped entries in new scan
        let skipped = build_full("C:\\data", vec![], 3, false);
        // inaccessible entry in old scan
        let mut inacc = complete();
        inacc.mark_inaccessible(1);
        // inaccessible root in new scan
        let mut inacc_root = complete();
        inacc_root.mark_inaccessible(0);

        let cases: Vec<(Tree, Tree)> = vec![
            (cancelled, empty()),
            (complete(), skipped),
            (inacc, empty()),
            (complete(), inacc_root),
        ];
        let mut history = ChangeHistory::new(4);
        for (old, new) in cases {
            assert!(compare(&old, &new).is_err());
            assert!(compare_and_record(&old, &new, &mut history).is_err());
        }
        assert_eq!(history.len(), 0);
        // A refused comparison must never look like "everything deleted".
        match compare(&complete(), &build_full("C:\\data", vec![], 1, false)) {
            Err(Refusal::NewIncomplete(_)) => {}
            other => panic!("expected refusal, got {other:?}"),
        }
    }

    // -- exact deltas ----------------------------------------------------------

    #[test]
    fn exact_deltas_all_metrics() {
        let old = build(
            "C:\\data",
            vec![(
                0,
                vec![
                    file("grow.txt", 100, 4096, 4096, 1, 1),
                    file("gone.txt", 200, 8192, 8192, 2, 1),
                    file("same.txt", 50, 4096, 4096, 3, 1),
                ],
            )],
        );
        let new = build(
            "C:\\data",
            vec![(
                0,
                vec![
                    file("grow.txt", 150, 4096, 4096, 1, 2),
                    file("same.txt", 50, 4096, 4096, 3, 1),
                    file("new.txt", 70, 4096, 4096, 4, 1),
                ],
            )],
        );
        let cs = compare(&old, &new).unwrap();

        let grow = cs
            .entries
            .iter()
            .find(|e| e.path == PathBuf::from("grow.txt"))
            .unwrap();
        assert_eq!(grow.kind, ChangeKind::Modified);
        assert_eq!(grow.delta.logical, 50);
        assert_eq!(grow.delta.allocated, 0);
        assert_eq!(grow.delta.physical, 0);
        assert_eq!(cs.growth().count(), 1);
        assert_eq!(cs.shrinkage().count(), 0);

        let gone = cs
            .entries
            .iter()
            .find(|e| e.path == PathBuf::from("gone.txt"))
            .unwrap();
        assert_eq!(gone.kind, ChangeKind::Deleted);
        assert_eq!(gone.delta.logical, -200);
        assert_eq!(gone.delta.allocated, -8192);
        assert_eq!(gone.delta.physical, -8192);

        let added = cs
            .entries
            .iter()
            .find(|e| e.path == PathBuf::from("new.txt"))
            .unwrap();
        assert_eq!(added.kind, ChangeKind::Added);
        assert_eq!(added.delta.logical, 70);
        assert_eq!(added.delta.allocated, 4096);
        assert_eq!(added.delta.physical, 4096);

        assert_eq!(cs.entries.len(), 3);
        // Net equals tree-total deltas and the sum of entry deltas.
        assert_eq!(cs.net.logical, 150 + 50 + 70 - (100 + 200 + 50));
        assert_eq!(cs.net.allocated, 3 * 4096 - (4096 + 8192 + 4096));
        let sum_logical: i64 = cs.entries.iter().map(|e| e.delta.logical).sum();
        let sum_allocated: i64 = cs.entries.iter().map(|e| e.delta.allocated).sum();
        let sum_physical: i64 = cs.entries.iter().map(|e| e.delta.physical).sum();
        assert_eq!(sum_logical, cs.net.logical);
        assert_eq!(sum_allocated, cs.net.allocated);
        assert_eq!(sum_physical, cs.net.physical);
        assert!(cs.stable_move_detection);
    }

    #[test]
    fn shrinkage_detected() {
        let old = build(
            "C:\\data",
            vec![(0, vec![file("a.txt", 500, 8192, 8192, 1, 1)])],
        );
        let new = build(
            "C:\\data",
            vec![(0, vec![file("a.txt", 100, 4096, 4096, 1, 2)])],
        );
        let cs = compare(&old, &new).unwrap();
        let e = &cs.entries[0];
        assert_eq!(e.kind, ChangeKind::Modified);
        assert_eq!(e.delta.logical, -400);
        assert_eq!(e.delta.allocated, -4096);
        assert_eq!(e.delta.physical, -4096);
        assert_eq!(cs.shrinkage().count(), 1);
        assert_eq!(cs.growth().count(), 0);
    }

    // -- moves / identity -------------------------------------------------------

    #[test]
    fn same_id_rename_and_cross_directory_move_are_single_moves() {
        // Old: root has sub\ (dir id 10) and old.txt (file id 1);
        // sub\ holds mover.txt (file id 2).
        let old = build(
            "C:\\data",
            vec![
                (
                    0,
                    vec![dir("sub", 10, 1), file("old.txt", 100, 4096, 4096, 1, 1)],
                ),
                (1, vec![file("mover.txt", 40, 4096, 4096, 2, 1)]),
            ],
        );
        // New: old.txt renamed to renamed.txt (same id 1); mover.txt moved
        // from sub\ to sub2\ (same id 2); sub2\ is a new directory (id 11).
        let new = build(
            "C:\\data",
            vec![
                (
                    0,
                    vec![
                        dir("sub", 10, 1),
                        dir("sub2", 11, 1),
                        file("renamed.txt", 100, 4096, 4096, 1, 1),
                    ],
                ),
                (2, vec![file("mover.txt", 40, 4096, 4096, 2, 1)]),
            ],
        );
        let cs = compare(&old, &new).unwrap();
        let moves: Vec<&EntryChange> = cs.moves().collect();
        assert_eq!(moves.len(), 2, "entries: {:?}", cs.entries);
        let rename = moves
            .iter()
            .find(|e| e.path == PathBuf::from("renamed.txt"))
            .unwrap();
        assert_eq!(
            rename.from_path.as_deref(),
            Some(PathBuf::from("old.txt").as_path())
        );
        assert_eq!(rename.delta.logical, 0);
        let mv = moves
            .iter()
            .find(|e| e.path == PathBuf::from("sub2\\mover.txt"))
            .unwrap();
        assert_eq!(
            mv.from_path.as_deref(),
            Some(PathBuf::from("sub\\mover.txt").as_path())
        );
        // No add+delete duplicates for the moved names; the only addition is
        // the new sub2\ directory itself.
        assert_eq!(cs.deletions().count(), 0);
        let additions: Vec<&EntryChange> = cs.additions().collect();
        assert_eq!(additions.len(), 1);
        assert!(additions[0].is_dir);
        assert!(cs.stable_move_detection);
    }

    #[test]
    fn zero_identity_falls_back_to_add_delete() {
        let old = build(
            "C:\\data",
            vec![(0, vec![file("a.txt", 100, 4096, 4096, 0, 1)])],
        );
        let new = build(
            "C:\\data",
            vec![(0, vec![file("b.txt", 100, 4096, 4096, 0, 1)])],
        );
        let cs = compare(&old, &new).unwrap();
        assert_eq!(cs.moves().count(), 0);
        assert_eq!(cs.additions().count(), 1);
        assert_eq!(cs.deletions().count(), 1);
        assert!(!cs.stable_move_detection);
        assert!(cs.zero_identity_entries > 0);
    }

    #[test]
    fn ambiguous_identity_falls_back_safely() {
        // Same id with one old name and two new names: which name the old one
        // became is ambiguous; report add+delete, never a guessed move.
        let old = build(
            "C:\\data",
            vec![(0, vec![file("a.txt", 100, 4096, 4096, 7, 1)])],
        );
        let new = build(
            "C:\\data",
            vec![(
                0,
                vec![
                    file("b.txt", 100, 4096, 4096, 7, 1),
                    dup_file("c.txt", 100, 4096, 7, 1),
                ],
            )],
        );
        let cs = compare(&old, &new).unwrap();
        assert_eq!(cs.moves().count(), 0);
        assert_eq!(cs.additions().count(), 2);
        assert_eq!(cs.deletions().count(), 1);
        assert!(!cs.stable_move_detection);
        assert_eq!(cs.ambiguous_objects, 1);
    }

    // -- hardlinks ---------------------------------------------------------------

    #[test]
    fn hardlink_name_removal_fabricates_no_physical_change() {
        // Old: two names of file id 7; first is primary (counted), second dup.
        let old = build(
            "C:\\data",
            vec![(
                0,
                vec![
                    file("a.txt", 100, 4096, 4096, 7, 1),
                    dup_file("b.txt", 100, 4096, 7, 1),
                ],
            )],
        );
        // New: primary name removed; the surviving name became primary.
        let new = build(
            "C:\\data",
            vec![(0, vec![file("b.txt", 100, 4096, 4096, 7, 1)])],
        );
        let cs = compare(&old, &new).unwrap();
        // Object still exists with one name: no physical object change.
        assert!(cs.object_physical.is_empty(), "{:?}", cs.object_physical);
        assert_eq!(cs.net.physical, 0);
        // Name-level view: one name deleted (logical/allocated are name-summed).
        let del: Vec<&EntryChange> = cs.deletions().collect();
        assert_eq!(del.len(), 1);
        assert_eq!(del[0].path, PathBuf::from("a.txt"));
        assert_eq!(del[0].delta.logical, -100);
        assert_eq!(del[0].delta.allocated, -4096);
        assert_eq!(cs.net.logical, -100);
        assert_eq!(cs.net.allocated, -4096);
    }

    #[test]
    fn hardlink_name_addition_fabricates_no_physical_change() {
        let old = build(
            "C:\\data",
            vec![(0, vec![file("a.txt", 100, 4096, 4096, 7, 1)])],
        );
        let new = build(
            "C:\\data",
            vec![(
                0,
                vec![
                    file("a.txt", 100, 4096, 4096, 7, 1),
                    dup_file("b.txt", 100, 4096, 7, 1),
                ],
            )],
        );
        let cs = compare(&old, &new).unwrap();
        assert!(cs.object_physical.is_empty());
        assert_eq!(cs.net.physical, 0);
        let add: Vec<&EntryChange> = cs.additions().collect();
        assert_eq!(add.len(), 1);
        assert_eq!(add[0].path, PathBuf::from("b.txt"));
        assert_eq!(add[0].delta.logical, 100); // name-summed logical
        assert_eq!(add[0].delta.physical, 0); // dup name counts nothing physically
        assert_eq!(cs.net.logical, 100);
    }

    #[test]
    fn write_through_second_hardlink_name_is_detected() {
        // Both names reflect the same object; a write through either name grows
        // both names' logical size and the object's physical allocation.
        let old = build(
            "C:\\data",
            vec![(
                0,
                vec![
                    file("a.txt", 100, 4096, 4096, 7, 1),
                    dup_file("b.txt", 100, 4096, 7, 1),
                ],
            )],
        );
        let new = build(
            "C:\\data",
            vec![(
                0,
                vec![
                    file("a.txt", 300, 8192, 8192, 7, 2),
                    dup_file("b.txt", 300, 8192, 7, 2),
                ],
            )],
        );
        let cs = compare(&old, &new).unwrap();
        // Object-level physical growth detected exactly once.
        assert_eq!(cs.object_physical.len(), 1);
        assert_eq!(cs.object_physical[0].file_id, 7);
        assert_eq!(cs.object_physical[0].delta, 4096);
        // Both names show the logical growth (name-summed metric).
        let mods: Vec<&EntryChange> = cs
            .entries
            .iter()
            .filter(|e| e.kind == ChangeKind::Modified)
            .collect();
        assert_eq!(mods.len(), 2);
        assert!(mods.iter().all(|e| e.delta.logical == 200));
        assert_eq!(cs.net.logical, 400); // two names x 200, engine semantics
        assert_eq!(cs.net.physical, 4096);
    }

    #[test]
    fn last_hardlink_name_removal_is_real_physical_deletion() {
        let old = build(
            "C:\\data",
            vec![(
                0,
                vec![
                    file("a.txt", 100, 4096, 4096, 7, 1),
                    dup_file("b.txt", 100, 4096, 7, 1),
                ],
            )],
        );
        let new = build("C:\\data", vec![]);
        let cs = compare(&old, &new).unwrap();
        assert_eq!(cs.object_physical.len(), 1);
        assert_eq!(cs.object_physical[0].delta, -4096);
        assert_eq!(cs.net.physical, -4096);
        assert_eq!(cs.deletions().count(), 2);
    }

    /// Real NTFS fixture: actual hard links via the real walk engine, comparing
    /// real scans. %TEMP% is on C: (NTFS); D: is exFAT and must not be used.
    #[test]
    fn ntfs_real_hardlink_scan_comparison() {
        use crate::engine::StorageEngine;
        use crate::walk::{Progress, WalkOptions};
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;

        let dir = std::env::temp_dir().join(format!("lyfe-changes-hl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let result = std::panic::catch_unwind(|| {
            let a = dir.join("a.bin");
            let b = dir.join("b.bin");
            std::fs::write(&a, vec![b'x'; 10_000]).unwrap();
            std::fs::hard_link(&a, &b).unwrap();

            let scan = |engine: &mut StorageEngine| -> Tree {
                let summary = engine.scan_path_opts(
                    &dir,
                    Arc::new(AtomicBool::new(false)),
                    Arc::new(Progress::default()),
                    WalkOptions::default(),
                );
                assert!(!summary.cancelled);
                assert_eq!(summary.skipped, 0);
                let cache = dir.join(format!("scan-{}.snap", engine.tree().unwrap().len()));
                engine.save_cache(&cache).unwrap();
                let tree = crate::cache::load(&cache).unwrap();
                std::fs::remove_file(&cache).ok();
                tree
            };

            let mut engine = StorageEngine::new();
            let t1 = scan(&mut engine);
            // Precondition: non-resident file with real allocation and stable ids.
            let id_a = t1.find(&a).expect("a.bin in scan");
            assert!(t1.file_id(id_a) != 0);
            assert!(t1.own_allocated(id_a) > 0);

            // Remove one name: the object survives through the other name.
            std::fs::remove_file(&a).unwrap();
            let t2 = scan(&mut engine);
            let cs = compare(&t1, &t2).unwrap();
            assert!(
                cs.object_physical.iter().all(|o| o.delta == 0),
                "name removal fabricated physical change: {:?}",
                cs.object_physical
            );
            assert_eq!(cs.net.physical, 0);
            assert_eq!(cs.deletions().count(), 1);

            // Write through the surviving name: growth must be detected.
            std::fs::write(&b, vec![b'y'; 20_000]).unwrap();
            let t3 = scan(&mut engine);
            let cs2 = compare(&t2, &t3).unwrap();
            let modified: Vec<&EntryChange> = cs2
                .entries
                .iter()
                .filter(|e| e.kind == ChangeKind::Modified)
                .collect();
            assert_eq!(modified.len(), 1, "{:?}", cs2.entries);
            assert_eq!(modified[0].delta.logical, 10_000);
            assert_eq!(cs2.net.logical, 10_000);
            assert!(
                cs2.object_physical.iter().any(|o| o.delta > 0) || modified[0].delta.physical > 0,
                "write through second name not detected: {:?} {:?}",
                cs2.entries,
                cs2.object_physical
            );
        });
        std::fs::remove_dir_all(&dir).ok();
        result.unwrap();
    }

    // -- threshold ----------------------------------------------------------------

    #[test]
    fn threshold_default_boundary_and_zero() {
        assert_eq!(DEFAULT_THRESHOLD_BYTES, 500 * 1024 * 1024);
        let big = (500 * 1024 * 1024) as u64;
        let old = build("C:\\data", vec![]);
        let new = build(
            "C:\\data",
            vec![(
                0,
                vec![
                    file("exact.bin", big, big, big, 1, 1),
                    file("small.bin", big - 1, 4096, 4096, 2, 1),
                ],
            )],
        );
        let cs = compare(&old, &new).unwrap();
        assert_eq!(cs.entries.len(), 2); // full set always retained

        // Default threshold: exact boundary included, one byte under excluded.
        let m = cs.material(DEFAULT_THRESHOLD_BYTES);
        assert_eq!(m.entries.len(), 1);
        assert_eq!(m.entries[0].path, PathBuf::from("exact.bin"));
        assert_eq!(m.omitted_entries, 1);

        // Custom threshold.
        let m2 = cs.material(big - 1);
        assert_eq!(m2.entries.len(), 2);

        // Zero threshold includes everything.
        let m3 = cs.material(0);
        assert_eq!(m3.entries.len(), 2);
        assert_eq!(m3.omitted_entries, 0);

        // Growth uses absolute delta magnitude.
        let old2 = build(
            "C:\\data",
            vec![(0, vec![file("g.bin", 10, 4096, 4096, 1, 1)])],
        );
        let new2 = build(
            "C:\\data",
            vec![(0, vec![file("g.bin", 10 + big, 4096, 4096, 1, 2)])],
        );
        let cs2 = compare(&old2, &new2).unwrap();
        assert_eq!(cs2.material(DEFAULT_THRESHOLD_BYTES).entries.len(), 1);
        assert_eq!(cs2.material(DEFAULT_THRESHOLD_BYTES + 1).entries.len(), 0);
        // Full ChangeSet untouched by material views.
        assert_eq!(cs2.entries.len(), 1);
    }

    // -- history -------------------------------------------------------------------

    #[test]
    fn bounded_history_eviction_zero_capacity_and_refusal() {
        let t = |n: u64| {
            build(
                "C:\\data",
                vec![(0, vec![file("a.txt", n, 4096, 4096, 1, 1)])],
            )
        };
        let mut h = ChangeHistory::new(2);
        for n in [1u64, 2, 3] {
            let cs = compare(&t(0), &t(n)).unwrap();
            h.push(cs);
        }
        assert_eq!(h.len(), 2);
        // Oldest evicted: remaining sets are the 2nd and 3rd comparisons.
        let sizes: Vec<i64> = h.iter().map(|cs| cs.net.logical).collect();
        assert_eq!(sizes, vec![2, 3]);
        assert_eq!(h.latest().unwrap().net.logical, 3);

        // Zero capacity retains nothing.
        let mut h0 = ChangeHistory::new(0);
        h0.push(compare(&t(0), &t(1)).unwrap());
        assert_eq!(h0.len(), 0);
        assert!(h0.is_empty());

        // Refused comparison inserts nothing.
        let mut h2 = ChangeHistory::new(2);
        let other_root = build("C:\\other", vec![]);
        assert!(compare_and_record(&t(0), &other_root, &mut h2).is_err());
        assert_eq!(h2.len(), 0);
        let cancelled = build_full("C:\\data", vec![], 0, true);
        assert!(compare_and_record(&t(0), &cancelled, &mut h2).is_err());
        assert_eq!(h2.len(), 0);
    }

    // -- cache roundtrip / corruption ------------------------------------------------

    #[test]
    fn cache_roundtrip_compare_and_corruption_refusal() {
        let dir = std::env::temp_dir().join(format!("lyfe-changes-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let result = std::panic::catch_unwind(|| {
            let old_p = dir.join("old.snap");
            let new_p = dir.join("new.snap");
            let old = build(
                "C:\\data",
                vec![(0, vec![file("a.txt", 100, 4096, 4096, 1, 1)])],
            );
            let new = build(
                "C:\\data",
                vec![(0, vec![file("a.txt", 200, 4096, 4096, 1, 2)])],
            );
            crate::cache::save(&old, &old_p).unwrap();
            crate::cache::save(&new, &new_p).unwrap();

            // Roundtrip: identical comparison through serialized caches.
            let direct = compare(&old, &new).unwrap();
            let via_cache = compare_caches(&old_p, &new_p).unwrap();
            assert_eq!(direct.entries, via_cache.entries);
            assert_eq!(direct.net, via_cache.net);

            // Scope-mismatched caches refused.
            let other_p = dir.join("other.snap");
            crate::cache::save(&build("C:\\other", vec![]), &other_p).unwrap();
            assert!(matches!(
                compare_caches(&old_p, &other_p),
                Err(CompareError::Refused(Refusal::ScopeMismatch { .. }))
            ));

            // Corrupt cache is a load error, never a comparison.
            let mut bytes = std::fs::read(&new_p).unwrap();
            let mid = bytes.len() / 2;
            bytes[mid] ^= 0xFF;
            std::fs::write(&new_p, &bytes).unwrap();
            assert!(matches!(
                compare_caches(&old_p, &new_p),
                Err(CompareError::Load { .. })
            ));
            // Truncated cache likewise.
            std::fs::write(&new_p, &bytes[..16]).unwrap();
            assert!(matches!(
                compare_caches(&old_p, &new_p),
                Err(CompareError::Load { .. })
            ));
        });
        std::fs::remove_dir_all(&dir).ok();
        result.unwrap();
    }

    #[test]
    fn empty_to_nonempty_and_nonempty_to_empty() {
        // A complete scan of an empty directory is valid; growth from empty is
        // all additions, and a complete empty new scan really is full deletion.
        let empty = build("C:\\data", vec![]);
        let full = build(
            "C:\\data",
            vec![(0, vec![file("a.txt", 100, 4096, 4096, 1, 1)])],
        );
        let cs = compare(&empty, &full).unwrap();
        assert_eq!(cs.additions().count(), 1);
        assert_eq!(cs.deletions().count(), 0);
        let cs2 = compare(&full, &empty).unwrap();
        assert_eq!(cs2.deletions().count(), 1);
        assert_eq!(cs2.net.logical, -100);
    }
}
