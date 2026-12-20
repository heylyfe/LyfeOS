//! Public engine facade: scan, cache, query.
//!
//! The engine is read-only. The non-admin path walks directories; the NTFS
//! `$MFT` path is available but requires an elevated token and explicit
//! approval, so it is never invoked by tests or the prototype by default.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::cache;
use crate::mft::{self, MftTable};
use crate::model::{Chunk, Metric, PathIndex, RawEntry, ScanSource, Tree};
use crate::usn;
use crate::walk::{self, Progress};

const REF_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;

#[derive(Debug, Clone, Copy, Default)]
pub struct ScanSummary {
    pub entries: u64,
    pub bytes: u64,
    pub elapsed: Duration,
    pub walk: Duration,
    pub assemble: Duration,
    pub index: Duration,
    pub skipped: u32,
    pub cancelled: bool,
    pub orphans: u32,
    pub dir_calls: u64,
    pub wof_queries: u64,
    pub max_queue: u64,
    pub max_local: u64,
}

pub struct StorageEngine {
    tree: Option<Tree>,
    index: Option<PathIndex>,
}

/// Result of comparing a snapshot's stored journal position with the volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheState {
    /// The snapshot has no journal position (older snapshot or no USN support).
    NoCache,
    /// The journal could not be queried (no journal, or not permitted).
    Unavailable,
    /// No changes were recorded since the snapshot.
    Fresh,
    /// Changes exist in these parent folders; re-list them or rescan.
    Changed { folders: usize },
    /// The journal was recreated; the snapshot cannot be reconciled.
    ForeignJournal,
    /// Records before the snapshot position were dropped.
    RolledOver,
    /// The saved position is ahead of the journal (reset/corruption).
    Ahead,
}

/// Outcome of applying USN changes to the loaded tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshOutcome {
    /// The journal had no changes (or only changes outside the scanned root).
    UpToDate,
    /// A new tree was built from re-listed subtrees and published atomically.
    Applied {
        dirty_folders: usize,
        relisted: usize,
        entries_before: u64,
        entries_after: u64,
        elapsed_ms: u64,
    },
    /// The delta cannot be applied safely; the old tree is unchanged.
    NeedsFullScan(&'static str),
    Cancelled,
}

impl Default for StorageEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl StorageEngine {
    pub fn new() -> Self {
        StorageEngine {
            tree: None,
            index: None,
        }
    }

    pub fn tree(&self) -> Option<&Tree> {
        self.tree.as_ref()
    }

    pub fn index(&self) -> Option<&PathIndex> {
        self.index.as_ref()
    }

    pub fn set_tree(&mut self, tree: Tree) {
        self.index = Some(PathIndex::build(&tree));
        self.tree = Some(tree);
    }

    /// Non-admin directory scan. Runs on `threads` workers; `cancel` is
    /// cooperative and partial results are kept.
    pub fn scan_path(
        &mut self,
        root: &Path,
        cancel: Arc<AtomicBool>,
        progress: Arc<Progress>,
        threads: usize,
    ) -> ScanSummary {
        let opts = walk::WalkOptions {
            threads,
            ..Default::default()
        };
        self.scan_path_opts(root, cancel, progress, opts)
    }

    /// Same as [`StorageEngine::scan_path`] with explicit walker options
    /// (queue bound, thread priority). Used by the benchmark CLI.
    pub fn scan_path_opts(
        &mut self,
        root: &Path,
        cancel: Arc<AtomicBool>,
        progress: Arc<Progress>,
        opts: walk::WalkOptions,
    ) -> ScanSummary {
        let started = Instant::now();
        // Capture the position *before* walking: changes during the walk must be
        // seen by the next refresh, so the snapshot can only be "this stale".
        let journal_at_start = usn::query(root);
        let t = Instant::now();
        let wr = walk::walk(root, cancel, progress, opts);
        let walk_time = t.elapsed();
        let entries = wr.chunks.iter().map(|c| c.entries.len() as u64).sum();
        let t = Instant::now();
        let mut tree = Tree::assemble(
            root.to_path_buf(),
            wr.total,
            wr.chunks,
            wr.skipped,
            wr.cancelled,
        );
        for id in wr.inaccessible { tree.mark_inaccessible(id); }
        if let Some(j) = journal_at_start {
            tree.set_journal(j.id, j.next);
        }
        tree.set_ads_enabled(opts.ads);
        let assemble_time = t.elapsed();
        let bytes = tree.weight(0, Metric::Logical);
        let skipped = tree.skipped();
        let cancelled = tree.cancelled();
        let t = Instant::now();
        self.set_tree(tree);
        let index_time = t.elapsed();
        ScanSummary {
            entries,
            bytes,
            elapsed: started.elapsed(),
            walk: walk_time,
            assemble: assemble_time,
            index: index_time,
            skipped,
            cancelled,
            orphans: 0,
            dir_calls: wr.stats.dir_calls,
            wof_queries: wr.stats.wof_queries,
            max_queue: wr.stats.max_queue,
            max_local: wr.stats.max_local,
        }
    }

    /// Scan a raw `$MFT` image (a dumped file). Read-only, unprivileged.
    pub fn scan_mft_image(
        &mut self,
        data: &[u8],
        record_size: usize,
        sector_size: usize,
        root: &Path,
        cancel: &AtomicBool,
    ) -> ScanSummary {
        let started = Instant::now();
        let table = MftTable::parse_image(data, record_size, sector_size);
        let entries = table.entries.iter().filter(|e| e.in_use).count() as u64;
        let t = Instant::now();
        let r = table.build_chunks(root, cancel);
        let mut tree = Tree::assemble(
            root.to_path_buf(),
            r.total,
            r.chunks,
            table.skipped,
            cancel.load(Ordering::Relaxed),
        );
        tree.set_source(ScanSource::Mft);
        tree.set_ads_enabled(true);
        let assemble_time = t.elapsed();
        let bytes = tree.weight(0, Metric::Logical);
        let skipped = tree.skipped();
        let cancelled = tree.cancelled();
        let t = Instant::now();
        self.set_tree(tree);
        let index_time = t.elapsed();
        ScanSummary {
            entries,
            bytes,
            elapsed: started.elapsed(),
            walk: Duration::ZERO,
            assemble: assemble_time,
            index: index_time,
            skipped,
            cancelled,
            orphans: r.orphans,
            ..Default::default()
        }
    }

    /// Scan a live NTFS volume through a raw `$MFT` read.
    ///
    /// **Requires explicit user approval and an elevated token.** Returns
    /// `PermissionDenied` unless `approved` is true and the process is elevated.
    pub fn scan_ntfs_volume(
        &mut self,
        letter: char,
        cancel: Arc<AtomicBool>,
        approved: bool,
    ) -> io::Result<ScanSummary> {
        if !approved {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "raw volume access requires explicit approval",
            ));
        }
        if !is_process_elevated() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "raw volume access requires administrator rights",
            ));
        }
        let started = Instant::now();
        let t = Instant::now();
        let table = mft::read_volume_table(letter, &cancel)?;
        let walk_time = t.elapsed();
        let root = PathBuf::from(format!("{}:\\", letter));
        let t = Instant::now();
        let r = table.build_chunks(&root, &cancel);
        let mut tree = Tree::assemble(
            root,
            r.total,
            r.chunks,
            table.skipped,
            cancel.load(Ordering::Relaxed),
        );
        tree.set_source(ScanSource::Mft);
        tree.set_ads_enabled(true);
        let assemble_time = t.elapsed();
        let bytes = tree.weight(0, Metric::Logical);
        let entries = tree.len() as u64;
        let skipped = tree.skipped();
        let cancelled = tree.cancelled();
        let t = Instant::now();
        self.set_tree(tree);
        let index_time = t.elapsed();
        Ok(ScanSummary {
            entries,
            bytes,
            elapsed: started.elapsed(),
            walk: walk_time,
            assemble: assemble_time,
            index: index_time,
            skipped,
            cancelled,
            orphans: r.orphans,
            ..Default::default()
        })
    }

    pub fn load_cache(&mut self, path: &Path) -> io::Result<()> {
        let tree = cache::load(path)?;
        self.set_tree(tree);
        Ok(())
    }

    pub fn save_cache(&self, path: &Path) -> io::Result<()> {
        match &self.tree {
            Some(t) => cache::save(t, path),
            None => Err(io::Error::new(io::ErrorKind::NotFound, "no scan to save")),
        }
    }

    /// Instant folder size from the in-memory tree (or a loaded cache).
    pub fn folder_size(&self, path: &Path, metric: Metric) -> Option<u64> {
        let tree = self.tree.as_ref()?;
        let id = self.index.as_ref()?.get(path).or_else(|| tree.find(path))?;
        Some(tree.weight(id, metric))
    }

    /// Records the volume's current USN position in the loaded tree, so a
    /// later load can tell whether the snapshot is still current.
    pub fn stamp_journal(&mut self, path: &Path) -> Option<usn::Journal> {
        if self.tree.as_ref().map(|t| t.source()) == Some(ScanSource::Mft) {
            return None;
        }
        let j = usn::query(path)?;
        if let Some(t) = &mut self.tree {
            t.set_journal(j.id, j.next);
        }
        Some(j)
    }

    /// Whether the loaded snapshot still matches the volume's change journal.
    /// Read-only and unprivileged.
    pub fn cache_state(&self, root: &Path) -> CacheState {
        if self.tree.as_ref().map(|t| t.source()) == Some(ScanSource::Mft) {
            return CacheState::NoCache;
        }
        let Some((id, from)) = self.tree.as_ref().and_then(|t| t.journal()) else {
            return CacheState::NoCache;
        };
        let Some(now) = usn::query(root) else {
            return CacheState::Unavailable;
        };
        match usn::journal_check(now, id, from) {
            usn::JournalCheck::ForeignJournal => CacheState::ForeignJournal,
            usn::JournalCheck::RolledOver => CacheState::RolledOver,
            usn::JournalCheck::Ahead => CacheState::Ahead,
            usn::JournalCheck::Current { .. } => {
                match usn::changed_entries(
                    root,
                    id,
                    from,
                    100_000,
                    u32::MAX,
                    &AtomicBool::new(false),
                ) {
                    Ok(delta) if delta.non_v2 => CacheState::Unavailable,
                    Ok(delta) => {
                        let tree = self.tree.as_ref().expect("journal implies a tree");
                        let root_id = walk::file_id_of(root);
                        if root_id.is_none()
                            && (!delta.folders.is_empty() || !delta.files.is_empty())
                        {
                            return CacheState::Unavailable;
                        }
                        let dirty = dirty_folders_from_delta(tree, root_id, &delta);
                        if dirty.is_empty() {
                            CacheState::Fresh
                        } else {
                            CacheState::Changed {
                                folders: dirty.len(),
                            }
                        }
                    }
                    Err(usn::UsnError::Lost) => CacheState::RolledOver,
                    Err(_) => CacheState::Unavailable,
                }
            }
        }
    }

    /// Applies USN changes since the snapshot's journal position to the
    /// loaded tree. Transactional: the current tree is replaced only after a
    /// complete, consistent rebuild; every failure leaves it untouched.
    pub fn refresh_from_journal(
        &mut self,
        root: &Path,
        cancel: Arc<AtomicBool>,
        progress: Arc<Progress>,
        opts: walk::WalkOptions,
    ) -> RefreshOutcome {
        let started = Instant::now();
        let Some(tree) = self.tree.as_ref() else {
            return RefreshOutcome::NeedsFullScan("no snapshot");
        };
        let Some((journal_id, from)) = tree.journal() else {
            return RefreshOutcome::NeedsFullScan("snapshot has no USN position");
        };
        let Some(now) = usn::query(root) else {
            return RefreshOutcome::NeedsFullScan("USN journal unavailable");
        };
        match usn::journal_check(now, journal_id, from) {
            usn::JournalCheck::Current { .. } => {}
            usn::JournalCheck::ForeignJournal => {
                return RefreshOutcome::NeedsFullScan("journal recreated")
            }
            usn::JournalCheck::RolledOver => {
                return RefreshOutcome::NeedsFullScan("journal rolled over")
            }
            usn::JournalCheck::Ahead => {
                return RefreshOutcome::NeedsFullScan("journal position ahead")
            }
        }
        // Preconditions for treating an empty or partial mapping as "no changes".
        if tree.cancelled() {
            return RefreshOutcome::NeedsFullScan("snapshot is partial");
        }
        if tree.source() == ScanSource::Mft {
            return RefreshOutcome::NeedsFullScan("MFT-sourced tree");
        }
        if opts.ads != tree.ads_enabled() {
            return RefreshOutcome::NeedsFullScan("ADS setting changed");
        }
        let same_root = tree
            .root()
            .to_string_lossy()
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(root.to_string_lossy().trim_end_matches('\\'));
        if !same_root {
            return RefreshOutcome::NeedsFullScan("snapshot root mismatch");
        }
        // The find-only backend has no file ids, so a delta cannot be mapped.
        if (1..tree.len() as u32).any(|i| tree.is_dir(i) && tree.file_id(i) == 0) {
            return RefreshOutcome::NeedsFullScan("directory ids unavailable");
        }
        let delta = match usn::changed_entries(root, journal_id, from, 100_000, u32::MAX, &cancel) {
            Ok(v) => v,
            Err(usn::UsnError::Cancelled) => return RefreshOutcome::Cancelled,
            Err(usn::UsnError::Lost) => {
                return RefreshOutcome::NeedsFullScan("journal wrapped while reading")
            }
            Err(usn::UsnError::Unreadable) => {
                return RefreshOutcome::NeedsFullScan("USN read failed")
            }
            Err(usn::UsnError::Corrupt) => {
                return RefreshOutcome::NeedsFullScan("malformed USN record")
            }
        };
        if delta.non_v2 {
            return RefreshOutcome::NeedsFullScan("journal has non-V2 records");
        }
        let at = delta.next;
        if delta.folders.is_empty() && delta.files.is_empty() {
            if let Some(t) = self.tree.as_mut() {
                t.set_journal(journal_id, at);
            }
            return RefreshOutcome::UpToDate;
        }
        // Map parent references (masking the sequence number on both sides) to
        // folder nodes. Parents outside the scanned root do not match.
        let root_id = walk::file_id_of(root);
        if root_id.is_none() && (!delta.folders.is_empty() || !delta.files.is_empty()) {
            return RefreshOutcome::NeedsFullScan("cannot identify scan root");
        }
        let mut dirty = dirty_folders_from_delta(tree, root_id, &delta);
        if dirty.is_empty() {
            if let Some(t) = self.tree.as_mut() {
                t.set_journal(journal_id, at);
            }
            return RefreshOutcome::UpToDate;
        }
        // A dirty folder that no longer exists is represented by its parent,
        // whose fresh listing will show that it is gone.
        loop {
            let missing: Vec<u32> = dirty
                .iter()
                .copied()
                .filter(|&id| !tree.path(id).exists())
                .collect();
            if missing.is_empty() {
                break;
            }
            for id in missing {
                dirty.remove(&id);
                if let Some(p) = tree.parent(id) {
                    dirty.insert(p);
                }
            }
            if dirty.contains(&0) {
                break;
            }
        }
        // Only the topmost dirty folders are re-listed; their subtrees cover
        // the nested ones.
        let top: Vec<u32> = dirty
            .iter()
            .copied()
            .filter(|&id| {
                // Reparse points are leaves in the tree; walking one would
                // follow its target and splice in a subtree a scan never has.
                if tree.is_reparse(id) {
                    return false;
                }
                let mut p = tree.parent(id);
                while let Some(x) = p {
                    if dirty.contains(&x) {
                        return false;
                    }
                    p = tree.parent(x);
                }
                true
            })
            .collect();
        let mut subtrees: HashMap<u32, walk::WalkResult> = HashMap::new();
        let mut new_skipped = 0u32;
        for &id in &top {
            if cancel.load(Ordering::Relaxed) {
                return RefreshOutcome::Cancelled;
            }
            let path = tree.path(id);
            if !path.exists() {
                return RefreshOutcome::NeedsFullScan("dirty folder vanished");
            }
            let wr = walk::walk(&path, Arc::clone(&cancel), Arc::clone(&progress), opts);
            if wr.cancelled {
                return RefreshOutcome::Cancelled;
            }
            if wr.skipped > 0 {
                return RefreshOutcome::NeedsFullScan("dirty folder unreadable");
            }
            new_skipped = new_skipped.saturating_add(wr.skipped);
            subtrees.insert(id, wr);
        }
        // Fail closed if the journal rolled over while the subtrees were read.
        let Some(after) = usn::query(root) else {
            return RefreshOutcome::NeedsFullScan("USN journal disappeared");
        };
        if !matches!(
            usn::journal_check(after, journal_id, at),
            usn::JournalCheck::Current { .. }
        ) {
            return RefreshOutcome::NeedsFullScan("journal changed during refresh");
        }
        let Some((mut chunks, total)) = rebuild_with_subtrees(tree, &subtrees, &cancel) else {
            return if cancel.load(Ordering::Relaxed) {
                RefreshOutcome::Cancelled
            } else {
                RefreshOutcome::NeedsFullScan("node id space exhausted")
            };
        };
        crate::model::dedupe_hardlinks(&mut chunks);
        let entries_before = tree.len() as u64;
        let mut new_tree = Tree::assemble(
            tree.root().to_path_buf(),
            total,
            chunks,
            tree.skipped().saturating_add(new_skipped),
            false,
        );
        new_tree.set_journal(journal_id, at);
        let entries_after = new_tree.len() as u64;
        let dirty_folders = dirty.len();
        let relisted = top.len();
        self.set_tree(new_tree);
        RefreshOutcome::Applied {
            dirty_folders,
            relisted,
            entries_before,
            entries_after,
            elapsed_ms: started.elapsed().as_millis() as u64,
        }
    }

    /// Direct children, largest first.
    pub fn children(&self, path: &Path, metric: Metric) -> Vec<(PathBuf, u64, bool)> {
        let Some(tree) = self.tree.as_ref() else {
            return Vec::new();
        };
        let Some(id) = self
            .index
            .as_ref()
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
            .map(|c| (tree.path(c), tree.weight(c, metric), tree.is_dir(c)))
            .collect()
    }

    /// Largest files under `path`.
    pub fn largest_files(&self, path: &Path, n: usize, metric: Metric) -> Vec<(PathBuf, u64)> {
        let Some(tree) = self.tree.as_ref() else {
            return Vec::new();
        };
        let Some(id) = self
            .index
            .as_ref()
            .and_then(|i| i.get(path))
            .or_else(|| tree.find(path))
        else {
            return Vec::new();
        };
        tree.top_files(id, n, metric)
            .into_iter()
            .map(|c| (tree.path(c), tree.weight(c, metric)))
            .collect()
    }
}

/// Folder ids affected by a USN delta. Parent references are matched with the
/// 48-bit record mask on both sides; the scan root's own reference maps to id 0;
/// a changed file marks every parent of every one of its hard-link names.
fn dirty_folders_from_delta(
    tree: &Tree,
    root_id: Option<u64>,
    delta: &usn::UsnChanges,
) -> HashSet<u32> {
    let parent_low: HashSet<u64> = delta.folders.iter().map(|p| p & REF_MASK).collect();
    let changed_files: HashSet<u64> = delta.files.iter().map(|f| f & REF_MASK).collect();
    let mut dirty: HashSet<u32> = HashSet::new();
    for i in 0..tree.len() as u32 {
        let file_low = tree.file_id(i) & REF_MASK;
        if file_low == 0 {
            continue;
        }
        if tree.is_dir(i) && parent_low.contains(&file_low) {
            dirty.insert(i);
        }
        if changed_files.contains(&file_low) {
            if let Some(p) = tree.parent(i) {
                dirty.insert(p);
            }
        }
    }
    if let Some(root_id) = root_id {
        if parent_low.contains(&(root_id & REF_MASK)) {
            dirty.insert(0);
        }
    }
    dirty
}

/// Rebuilds the chunk list by reusing old directory listings and splicing in
/// fresh subtree walks. Returns `None` if the id space would overflow.
///
/// Ids are renumbered breadth-first. A re-listed subtree keeps its root id
/// (already assigned by its parent's listing) and gets a fresh contiguous range
/// for its descendants, so it can never collide with already-assigned siblings.
fn rebuild_with_subtrees(
    old: &Tree,
    subtrees: &HashMap<u32, walk::WalkResult>,
    cancel: &AtomicBool,
) -> Option<(Vec<Chunk>, u32)> {
    if let Some(wr) = subtrees.get(&0) {
        return Some((wr.chunks.clone(), wr.total));
    }
    let mut out: Vec<Chunk> = Vec::new();
    let mut next = 1u32;
    let mut steps = 0u32;
    let mut queue: VecDeque<(u32, u32)> = VecDeque::new();
    queue.push_back((0, 0));
    while let Some((old_id, new_id)) = queue.pop_front() {
        steps += 1;
        if steps % 4096 == 0 && cancel.load(Ordering::Relaxed) {
            return None;
        }
        if let Some(wr) = subtrees.get(&old_id) {
            // next-1 is the first free id; subtree id 1 maps onto it, so the
            // shifted range is contiguous with everything assigned so far.
            let offset = next.saturating_sub(1);
            next = next.checked_add(wr.total.saturating_sub(1))?;
            for c in &wr.chunks {
                let base = c.base.checked_add(offset)?;
                let parent = if c.parent == 0 {
                    new_id
                } else {
                    c.parent.checked_add(offset)?
                };
                out.push(Chunk {
                    base,
                    parent,
                    entries: c.entries.clone(),
                });
            }
            continue;
        }
        let kids: Vec<u32> = old.children(old_id).collect();
        let base = next;
        next = next.checked_add(kids.len() as u32)?;
        let mut entries = Vec::with_capacity(kids.len());
        for (k, &c) in kids.iter().enumerate() {
            entries.push(RawEntry {
                name: old.name_os(c),
                is_dir: old.is_dir(c),
                size: old.own_size(c),
                allocated: old.own_allocated(c),
                counted_allocated: old.own_allocated(c),
                ads_allocated: old.own_ads_allocated(c),
                file_id: old.file_id(c),
                mtime: old.modified(c),
                flags: old.flags(c),
            });
            if old.is_dir(c) {
                queue.push_back((c, base + k as u32));
            }
        }
        if !entries.is_empty() {
            out.push(Chunk {
                base,
                parent: new_id,
                entries,
            });
        }
    }
    Some((out, next))
}

/// Whether the current process token is elevated. Harmless to call unprivileged.
pub fn is_process_elevated() -> bool {
    use std::ffi::c_void;
    #[repr(C)]
    struct TokenElevation {
        token_is_elevated: i32,
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: isize, desired_access: u32, token: *mut isize) -> i32;
        fn GetTokenInformation(
            token: isize,
            class: u32,
            info: *mut c_void,
            len: u32,
            returned: *mut u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn CloseHandle(handle: isize) -> i32;
    }
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_ELEVATION: u32 = 20;
    let mut token: isize = 0;
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return false;
    }
    let mut elevation = TokenElevation {
        token_is_elevated: 0,
    };
    let mut returned = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TOKEN_ELEVATION,
            &mut elevation as *mut _ as *mut c_void,
            std::mem::size_of::<TokenElevation>() as u32,
            &mut returned,
        )
    };
    unsafe {
        CloseHandle(token);
    }
    ok != 0 && elevation.token_is_elevated != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_tree(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("lyfe-engine-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a/deep")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(root.join("top.txt"), vec![1u8; 100]).unwrap();
        std::fs::write(root.join("a/one.bin"), vec![2u8; 1000]).unwrap();
        std::fs::write(root.join("a/deep/two.mp4"), vec![3u8; 5000]).unwrap();
        std::fs::write(root.join("b/four.zip"), vec![4u8; 300]).unwrap();
        root
    }

    #[test]
    fn scan_aggregates_and_queries() {
        let root = temp_tree("scan");
        let mut e = StorageEngine::new();
        let s = e.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        assert_eq!(s.bytes, 6400);
        assert_eq!(e.folder_size(&root.join("a"), Metric::Logical), Some(6000));
        assert_eq!(
            e.folder_size(&root.join("a/deep"), Metric::Logical),
            Some(5000)
        );
        let kids = e.children(&root, Metric::Logical);
        assert_eq!(kids.first().map(|k| k.0.clone()), Some(root.join("a")));
        let top = e.largest_files(&root, 2, Metric::Logical);
        assert_eq!(top[0].1, 5000);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hard_links_count_once_for_physical() {
        let root = temp_tree("hard");
        std::fs::hard_link(root.join("top.txt"), root.join("b/top-link.txt")).unwrap();
        let mut e = StorageEngine::new();
        e.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        let logical = e.folder_size(&root, Metric::Logical).unwrap();
        let allocated = e.folder_size(&root, Metric::Allocated).unwrap();
        let physical = e.folder_size(&root, Metric::Physical).unwrap();
        assert_eq!(logical, 6500, "both names count logically");
        let tree = e.tree().unwrap();
        let dup_alloc: u64 = (0..tree.len() as u32)
            .filter(|&i| tree.is_hardlink_dup(i))
            .map(|i| tree.own_allocated(i))
            .sum();
        assert!(dup_alloc > 0);
        assert_eq!(
            allocated - physical,
            dup_alloc,
            "the duplicate name's allocation is excluded from physical"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cache_roundtrip_keeps_queries() {
        let root = temp_tree("cache");
        let mut e = StorageEngine::new();
        e.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            2,
        );
        let p = std::env::temp_dir().join(format!("lyfe-engine-cache-{}.snap", std::process::id()));
        e.save_cache(&p).unwrap();
        let mut back = StorageEngine::new();
        back.load_cache(&p).unwrap();
        assert_eq!(
            back.folder_size(&root.join("a"), Metric::Logical),
            Some(6000)
        );
        assert_eq!(back.tree().unwrap().len(), e.tree().unwrap().len());
        std::fs::remove_file(p).ok();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn journal_stamp_is_stored_and_checked() {
        let root = temp_tree("journal");
        let mut e = StorageEngine::new();
        assert_eq!(e.cache_state(&root), CacheState::NoCache);
        e.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        if crate::usn::query(&root).is_some() {
            assert!(e.stamp_journal(&root).is_some());
            assert!(matches!(
                e.cache_state(&root),
                CacheState::Fresh | CacheState::Changed { .. }
            ));
            let p = std::env::temp_dir()
                .join(format!("lyfe-engine-journal-{}.snap", std::process::id()));
            e.save_cache(&p).unwrap();
            let mut back = StorageEngine::new();
            back.load_cache(&p).unwrap();
            assert_eq!(back.tree().unwrap().journal(), e.tree().unwrap().journal());
            std::fs::remove_file(p).ok();
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn immediate_cancel_returns_a_partial_tree() {
        let root = temp_tree("cancel");
        let mut e = StorageEngine::new();
        let s = e.scan_path(
            &root,
            Arc::new(AtomicBool::new(true)),
            Arc::new(Progress::default()),
            4,
        );
        assert!(s.cancelled);
        assert!(e.tree().is_some(), "a partial tree is still published");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn raw_volume_requires_approval() {
        let mut e = StorageEngine::new();
        let err = e
            .scan_ntfs_volume('C', Arc::new(AtomicBool::new(false)), false)
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    }

    fn ent(name: &str, is_dir: bool, size: u64, file_id: u64) -> RawEntry {
        RawEntry {
            name: name.into(),
            is_dir,
            size,
            allocated: size,
            counted_allocated: size,
            ads_allocated: 0,
            file_id,
            mtime: 0,
            flags: if is_dir { crate::model::FLAG_DIR } else { 0 },
        }
    }

    #[test]
    fn rebuild_splices_a_subtree_without_id_collisions() {
        // Root { A { a1, B { b1 } }, top }
        let old = Tree::assemble(
            PathBuf::from("C:\\t"),
            6,
            vec![
                Chunk {
                    base: 1,
                    parent: 0,
                    entries: vec![ent("A", true, 0, 100), ent("top", false, 10, 101)],
                },
                Chunk {
                    base: 3,
                    parent: 1,
                    entries: vec![ent("a1", false, 20, 102), ent("B", true, 0, 103)],
                },
                Chunk {
                    base: 5,
                    parent: 4,
                    entries: vec![ent("b1", false, 30, 104)],
                },
            ],
            0,
            false,
        );
        assert_eq!(old.weight(0, Metric::Logical), 60);
        // A is re-listed as { new1 100, NewDir { new2 200 } }.
        let wr = walk::WalkResult {
            inaccessible: Vec::new(),
            chunks: vec![
                Chunk {
                    base: 1,
                    parent: 0,
                    entries: vec![ent("new1", false, 100, 200), ent("NewDir", true, 0, 201)],
                },
                Chunk {
                    base: 3,
                    parent: 2,
                    entries: vec![ent("new2", false, 200, 202)],
                },
            ],
            total: 4,
            skipped: 0,
            cancelled: false,
            stats: Default::default(),
        };
        let mut subs = HashMap::new();
        subs.insert(1u32, wr);
        let (mut chunks, total) =
            rebuild_with_subtrees(&old, &subs, &AtomicBool::new(false)).unwrap();
        crate::model::dedupe_hardlinks(&mut chunks);
        let new = Tree::assemble(PathBuf::from("C:\\t"), total, chunks, 0, false);
        // A's old subtree (a1 20 + B 30) is replaced by 100 + 200; top 10 stays.
        assert_eq!(new.weight(0, Metric::Logical), 310);
        assert_eq!(new.len(), 6);
        assert!(
            !(0..new.len() as u32).any(|i| new.name(i) == "B"),
            "old subtree dropped"
        );
        let nd = new.find(Path::new("C:\\t\\A\\NewDir")).unwrap();
        assert_eq!(new.weight(nd, Metric::Logical), 200);
        // Parent-before-child invariant holds for every node.
        for i in 1..new.len() as u32 {
            if let Some(p) = new.parent(i) {
                assert!(p < i);
            }
        }
    }

    #[test]
    fn refresh_falls_back_on_foreign_journal_and_keeps_the_tree() {
        let root = temp_tree("refresh-gap");
        let mut e = StorageEngine::new();
        e.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        let before = e.folder_size(&root, Metric::Logical).unwrap();
        if let Some(j) = crate::usn::query(&root) {
            e.tree.as_mut().unwrap().set_journal(j.id ^ 1, j.next);
            let outcome = e.refresh_from_journal(
                &root,
                Arc::new(AtomicBool::new(false)),
                Arc::new(Progress::default()),
                crate::walk::WalkOptions::default(),
            );
            assert_eq!(outcome, RefreshOutcome::NeedsFullScan("journal recreated"));
            assert_eq!(
                e.folder_size(&root, Metric::Logical),
                Some(before),
                "old tree kept"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refresh_fails_closed_on_rollover_ahead_and_mft_source() {
        let root = temp_tree("refresh-states");
        let mut e = StorageEngine::new();
        e.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        if let Some(j) = crate::usn::query(&root) {
            let refresh = |e: &mut StorageEngine| {
                e.refresh_from_journal(
                    &root,
                    Arc::new(AtomicBool::new(false)),
                    Arc::new(Progress::default()),
                    crate::walk::WalkOptions::default(),
                )
            };
            e.tree.as_mut().unwrap().set_journal(j.id, j.first - 1);
            assert_eq!(
                refresh(&mut e),
                RefreshOutcome::NeedsFullScan("journal rolled over")
            );
            e.tree
                .as_mut()
                .unwrap()
                .set_journal(j.id, j.next + 1_000_000_000);
            assert_eq!(
                refresh(&mut e),
                RefreshOutcome::NeedsFullScan("journal position ahead")
            );
            e.tree.as_mut().unwrap().set_journal(j.id, j.next);
            e.tree.as_mut().unwrap().set_source(ScanSource::Mft);
            e.tree.as_mut().unwrap().set_journal(j.id, j.next);
            assert_eq!(
                refresh(&mut e),
                RefreshOutcome::NeedsFullScan("MFT-sourced tree")
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refresh_sees_a_change_directly_in_the_root() {
        let root = temp_tree("refresh-root");
        let mut e = StorageEngine::new();
        e.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        if e.tree().unwrap().journal().is_none() {
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        std::fs::write(root.join("root-new.txt"), vec![5u8; 777]).unwrap();
        let outcome = e.refresh_from_journal(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            crate::walk::WalkOptions::default(),
        );
        assert!(
            matches!(outcome, RefreshOutcome::Applied { .. }),
            "outcome: {outcome:?}"
        );
        let mut fresh = StorageEngine::new();
        fresh.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        for m in [Metric::Logical, Metric::Allocated, Metric::Physical] {
            assert_eq!(
                e.folder_size(&root, m),
                fresh.folder_size(&root, m),
                "{m:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refresh_sees_a_write_through_a_second_hard_link_name() {
        use std::io::Write;
        let root = temp_tree("refresh-hard");
        let mut e = StorageEngine::new();
        e.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        if e.tree().unwrap().journal().is_none() {
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        std::fs::hard_link(root.join("a/one.bin"), root.join("b/one-link.bin")).unwrap();
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(root.join("b/one-link.bin"))
            .unwrap();
        f.write_all(&[0u8; 100]).unwrap();
        drop(f);
        let outcome = e.refresh_from_journal(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            crate::walk::WalkOptions::default(),
        );
        assert!(
            matches!(outcome, RefreshOutcome::Applied { .. }),
            "outcome: {outcome:?}"
        );
        let mut fresh = StorageEngine::new();
        fresh.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        for m in [Metric::Logical, Metric::Allocated, Metric::Physical] {
            assert_eq!(
                e.folder_size(&root, m),
                fresh.folder_size(&root, m),
                "{m:?}"
            );
        }
        assert_eq!(
            e.folder_size(&root.join("a"), Metric::Logical),
            fresh.folder_size(&root.join("a"), Metric::Logical)
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refresh_applies_live_changes() {
        let root = temp_tree("refresh-live");
        let mut e = StorageEngine::new();
        e.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        if e.stamp_journal(&root).is_none() {
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        // Changes under a and b only, so the root itself need not be re-listed.
        std::fs::write(root.join("a/new.txt"), vec![9u8; 1234]).unwrap();
        std::fs::remove_file(root.join("a/one.bin")).unwrap();
        std::fs::rename(root.join("a/deep/two.mp4"), root.join("a/deep/renamed.mp4")).unwrap();
        std::fs::rename(root.join("b/four.zip"), root.join("a/moved.zip")).unwrap();
        std::fs::hard_link(root.join("a/moved.zip"), root.join("b/moved-link.zip")).unwrap();
        std::fs::create_dir_all(root.join("a/newdir")).unwrap();
        std::fs::write(root.join("a/newdir/nested.bin"), vec![7u8; 5000]).unwrap();

        let outcome = e.refresh_from_journal(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            crate::walk::WalkOptions::default(),
        );
        assert!(
            matches!(outcome, RefreshOutcome::Applied { .. }),
            "outcome: {outcome:?}"
        );

        let mut fresh = StorageEngine::new();
        fresh.scan_path(
            &root,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Progress::default()),
            4,
        );
        for m in [Metric::Logical, Metric::Allocated, Metric::Physical] {
            assert_eq!(
                e.folder_size(&root, m),
                fresh.folder_size(&root, m),
                "{m:?}"
            );
        }
        assert_eq!(e.tree().unwrap().files(0), fresh.tree().unwrap().files(0));
        let _ = std::fs::remove_dir_all(&root);
    }
}
