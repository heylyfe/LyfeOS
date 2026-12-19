//! Public engine facade: scan, cache, query.
//!
//! The engine is read-only. The non-admin path walks directories; the NTFS
//! `$MFT` path is available but requires an elevated token and explicit
//! approval, so it is never invoked by tests or the prototype by default.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::cache;
use crate::mft::{self, MftTable};
use crate::model::{Metric, PathIndex, Tree};
use crate::usn;
use crate::walk::{self, Progress};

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
        let t = Instant::now();
        let wr = walk::walk(root, cancel, progress, opts);
        let walk_time = t.elapsed();
        let entries = wr.chunks.iter().map(|c| c.entries.len() as u64).sum();
        let t = Instant::now();
        let tree = Tree::assemble(
            root.to_path_buf(),
            wr.total,
            wr.chunks,
            wr.skipped,
            wr.cancelled,
        );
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
        let tree = Tree::assemble(
            root.to_path_buf(),
            r.total,
            r.chunks,
            table.skipped,
            cancel.load(Ordering::Relaxed),
        );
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
        let tree = Tree::assemble(
            root,
            r.total,
            r.chunks,
            table.skipped,
            cancel.load(Ordering::Relaxed),
        );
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
        let j = usn::query(path)?;
        if let Some(t) = &mut self.tree {
            t.set_journal(j.id, j.next);
        }
        Some(j)
    }

    /// Whether the loaded snapshot still matches the volume's change journal.
    /// Read-only and unprivileged.
    pub fn cache_state(&self, root: &Path) -> CacheState {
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
                match usn::changed_folders(
                    root,
                    id,
                    from,
                    10_000,
                    u32::MAX,
                    &AtomicBool::new(false),
                ) {
                    Ok((folders, _)) if folders.is_empty() => CacheState::Fresh,
                    Ok((folders, _)) => CacheState::Changed {
                        folders: folders.len(),
                    },
                    Err(_) => CacheState::RolledOver,
                }
            }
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
}
