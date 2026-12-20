//! Compact struct-of-arrays directory tree and bottom-up aggregation.
//!
//! Layout follows the audited RustyFiles design (MIT): one entry per file name
//! and per directory, `u32` ids, a UTF-16 name pool, contiguous child ranges,
//! and a single backwards pass for folder totals because a parent's id is
//! always smaller than its children's.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

pub const NONE: u32 = u32::MAX;

pub const FLAG_DIR: u16 = 1 << 0;
pub const FLAG_REPARSE: u16 = 1 << 1;
pub const FLAG_HARDLINK_DUP: u16 = 1 << 2;
pub const FLAG_COMPRESSED: u16 = 1 << 3;
pub const FLAG_SPARSE: u16 = 1 << 4;
pub const FLAG_INACCESSIBLE: u16 = 1 << 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    Logical,
    Allocated,
    Physical,
}

/// How a tree was produced. USN delta refresh is only valid for a walk-built
/// tree whose entries carry Win32 file ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScanSource {
    #[default]
    Walk,
    Mft,
}

/// One entry as produced by a backend, before ids are laid out.
#[derive(Clone, Debug)]
pub struct RawEntry {
    pub name: OsString,
    pub is_dir: bool,
    /// Logical size (unnamed data stream).
    pub size: u64,
    /// Raw allocated size for this name (NTFS `$DATA.AllocatedSize`, or the
    /// directory-entry allocation).
    pub allocated: u64,
    /// Allocated size counted toward physical use: 0 for a duplicate hard link.
    pub counted_allocated: u64,
    /// Part of `allocated` that belongs to named alternate data streams.
    pub ads_allocated: u64,
    pub file_id: u64,
    pub mtime: i64,
    pub flags: u16,
}

impl RawEntry {
    pub fn dir(name: OsString, file_id: u64, mtime: i64, flags: u16) -> Self {
        RawEntry {
            name,
            is_dir: true,
            size: 0,
            allocated: 0,
            counted_allocated: 0,
            ads_allocated: 0,
            file_id,
            mtime,
            flags,
        }
    }
}

/// A directory's listing: its entries get ids `base..base+entries.len()`.
#[derive(Clone)]
pub struct Chunk {
    pub base: u32,
    pub parent: u32,
    pub entries: Vec<RawEntry>,
}

pub struct Tree {
    root: PathBuf,
    parent: Vec<u32>,
    first_child: Vec<u32>,
    child_count: Vec<u32>,
    file_id: Vec<u64>,
    mtime: Vec<i64>,
    flags: Vec<u16>,
    size: Vec<u64>,
    allocated: Vec<u64>,
    counted_allocated: Vec<u64>,
    ads_allocated: Vec<u64>,
    total_size: Vec<u64>,
    total_allocated: Vec<u64>,
    total_physical: Vec<u64>,
    total_files: Vec<u32>,
    total_dirs: Vec<u32>,
    name_off: Vec<u32>,
    name_len: Vec<u16>,
    names: Vec<u16>,
    journal: Option<(u64, i64)>,
    source: ScanSource,
    ads_enabled: bool,
    skipped: u32,
    cancelled: bool,
}

impl Tree {
    /// Lays out chunks (any order) into the arrays. Unfilled ids left by a
    /// cancelled scan stay `NONE` and are ignored by every query.
    pub fn assemble(
        root: PathBuf,
        total: u32,
        mut chunks: Vec<Chunk>,
        skipped: u32,
        cancelled: bool,
    ) -> Tree {
        let total = total.max(1) as usize;
        let mut t = Tree {
            root,
            parent: vec![NONE; total],
            first_child: vec![0; total],
            child_count: vec![0; total],
            file_id: vec![0; total],
            mtime: vec![0; total],
            flags: vec![0; total],
            size: vec![0; total],
            allocated: vec![0; total],
            counted_allocated: vec![0; total],
            ads_allocated: vec![0; total],
            total_size: vec![0; total],
            total_allocated: vec![0; total],
            total_physical: vec![0; total],
            total_files: vec![0; total],
            total_dirs: vec![0; total],
            name_off: vec![0; total],
            name_len: vec![0; total],
            names: Vec::new(),
            journal: None,
            source: ScanSource::Walk,
            ads_enabled: false,
            skipped,
            cancelled,
        };
        t.flags[0] = FLAG_DIR;
        chunks.sort_unstable_by_key(|c| c.base);
        for c in chunks {
            let p = c.parent as usize;
            if p >= total {
                continue;
            }
            t.first_child[p] = c.base;
            t.child_count[p] = c.entries.len() as u32;
            for (k, e) in c.entries.into_iter().enumerate() {
                let id = c.base as usize + k;
                if id >= total {
                    break;
                }
                t.parent[id] = c.parent;
                t.file_id[id] = e.file_id;
                t.mtime[id] = e.mtime;
                t.flags[id] = e.flags | if e.is_dir { FLAG_DIR } else { 0 };
                t.size[id] = e.size;
                t.allocated[id] = e.allocated;
                t.counted_allocated[id] = e.counted_allocated;
                t.ads_allocated[id] = e.ads_allocated;
                t.name_off[id] = t.names.len() as u32;
                let units: Vec<u16> = e.name.as_os_str().encode_wide().collect();
                t.name_len[id] = units.len().min(u16::MAX as usize) as u16;
                t.names.extend_from_slice(&units[..t.name_len[id] as usize]);
            }
        }
        for i in 0..total {
            t.total_size[i] = t.size[i];
            t.total_allocated[i] = t.allocated[i];
            t.total_physical[i] = t.counted_allocated[i];
            if t.is_dir(i as u32) {
                t.total_files[i] = 0;
            } else {
                t.total_files[i] = 1;
            }
        }
        for i in (1..total).rev() {
            let p = t.parent[i];
            if p == NONE {
                continue;
            }
            let pu = p as usize;
            t.total_size[pu] += t.total_size[i];
            t.total_allocated[pu] += t.total_allocated[i];
            t.total_physical[pu] += t.total_physical[i];
            t.total_files[pu] += t.total_files[i];
            t.total_dirs[pu] += t.total_dirs[i] + t.is_dir(i as u32) as u32;
        }
        t
    }

    pub fn len(&self) -> usize {
        self.parent.len()
    }

    pub fn is_empty(&self) -> bool {
        self.parent.len() <= 1
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn skipped(&self) -> u32 {
        self.skipped
    }

    pub fn cancelled(&self) -> bool {
        self.cancelled
    }

    /// USN journal position this snapshot corresponds to, if it was stamped.
    pub fn journal(&self) -> Option<(u64, i64)> {
        self.journal
    }

    pub fn set_journal(&mut self, id: u64, next: i64) {
        self.journal = Some((id, next));
    }

    pub fn source(&self) -> ScanSource {
        self.source
    }

    pub fn set_source(&mut self, source: ScanSource) {
        self.source = source;
        if source == ScanSource::Mft {
            // An MFT tree cannot be journal-refreshed; never leave a position
            // behind that would make it look refreshable.
            self.journal = None;
        }
    }

    pub fn ads_enabled(&self) -> bool {
        self.ads_enabled
    }

    pub fn set_ads_enabled(&mut self, enabled: bool) {
        self.ads_enabled = enabled;
    }

    /// Allocated bytes of this entry's named alternate data streams.
    pub fn own_ads_allocated(&self, i: u32) -> u64 {
        self.ads_allocated[i as usize]
    }

    pub fn is_dir(&self, i: u32) -> bool {
        self.flags[i as usize] & FLAG_DIR != 0
    }

    pub fn is_reparse(&self, i: u32) -> bool {
        self.flags[i as usize] & FLAG_REPARSE != 0
    }

    pub fn is_hardlink_dup(&self, i: u32) -> bool {
        self.flags[i as usize] & FLAG_HARDLINK_DUP != 0
    }

    pub(crate) fn mark_inaccessible(&mut self, id: u32) {
        self.flags[id as usize] |= FLAG_INACCESSIBLE;
    }

    pub fn is_accessible(&self, i: u32) -> bool {
        self.flags[i as usize] & FLAG_INACCESSIBLE == 0
    }

    pub fn flags(&self, i: u32) -> u16 {
        self.flags[i as usize]
    }

    pub fn file_id(&self, i: u32) -> u64 {
        self.file_id[i as usize]
    }

    pub fn modified(&self, i: u32) -> i64 {
        self.mtime[i as usize]
    }

    pub fn name(&self, i: u32) -> String {
        let off = self.name_off[i as usize] as usize;
        let len = self.name_len[i as usize] as usize;
        String::from_utf16_lossy(&self.names[off..off + len])
    }

    pub fn name_os(&self, i: u32) -> OsString {
        let off = self.name_off[i as usize] as usize;
        let len = self.name_len[i as usize] as usize;
        OsString::from_wide(&self.names[off..off + len])
    }

    pub fn parent(&self, i: u32) -> Option<u32> {
        let p = self.parent[i as usize];
        (p != NONE).then_some(p)
    }

    /// First reserved child id (children are a contiguous range).
    pub fn first_child(&self, i: u32) -> u32 {
        self.first_child[i as usize]
    }

    /// Allocation counted for this name alone (0 for a duplicate hard link).
    pub fn own_counted_allocated(&self, i: u32) -> u64 {
        self.counted_allocated[i as usize]
    }

    pub fn children(&self, i: u32) -> impl Iterator<Item = u32> + '_ {
        let first = self.first_child[i as usize];
        let count = self.child_count[i as usize];
        (first..first.saturating_add(count)).filter(move |&c| self.parent[c as usize] != NONE)
    }

    pub fn child_slice(&self, i: u32) -> Vec<u32> {
        self.children(i).collect()
    }

    pub fn weight(&self, i: u32, m: Metric) -> u64 {
        match m {
            Metric::Logical => self.total_size[i as usize],
            Metric::Allocated => self.total_allocated[i as usize],
            Metric::Physical => self.total_physical[i as usize],
        }
    }

    pub fn own_size(&self, i: u32) -> u64 {
        self.size[i as usize]
    }

    pub fn own_allocated(&self, i: u32) -> u64 {
        self.allocated[i as usize]
    }

    pub fn files(&self, i: u32) -> u32 {
        self.total_files[i as usize]
    }

    pub fn dirs(&self, i: u32) -> u32 {
        self.total_dirs[i as usize]
    }

    /// Full path of an entry.
    pub fn path(&self, i: u32) -> PathBuf {
        let mut parts = Vec::new();
        let mut cur = i;
        while cur != 0 {
            parts.push(cur);
            match self.parent(cur) {
                Some(p) => cur = p,
                None => break,
            }
        }
        let mut path = self.root.clone();
        for &c in parts.iter().rev() {
            path.push(self.name_os(c));
        }
        path
    }

    /// Entry id for a path inside the scanned root (case-insensitive, as Win32).
    pub fn find(&self, path: &Path) -> Option<u32> {
        let rel = path.strip_prefix(&self.root).ok()?;
        let mut cur = 0u32;
        for comp in rel.components() {
            let want = comp.as_os_str().to_string_lossy().to_lowercase();
            cur = self
                .children(cur)
                .find(|&c| self.name(c).to_lowercase() == want)?;
        }
        Some(cur)
    }

    /// The `n` largest files in the subtree of `i`, largest first.
    pub fn top_files(&self, i: u32, n: usize, m: Metric) -> Vec<u32> {
        let mut found: Vec<u32> = Vec::new();
        let mut stack = vec![i];
        while let Some(cur) = stack.pop() {
            if self.is_dir(cur) {
                stack.extend(self.children(cur));
            } else {
                found.push(cur);
            }
        }
        found.sort_unstable_by(|&a, &b| {
            self.weight(b, m)
                .cmp(&self.weight(a, m))
                .then_with(|| self.path(a).cmp(&self.path(b)))
        });
        found.truncate(n);
        found
    }

    /// Byte offset of each entry's name in the pool (cache serialization).
    pub(crate) fn arrays(
        &self,
    ) -> (
        &[u32],
        &[u32],
        &[u32],
        &[u64],
        &[i64],
        &[u16],
        &[u64],
        &[u64],
        &[u64],
    ) {
        (
            &self.parent,
            &self.first_child,
            &self.child_count,
            &self.file_id,
            &self.mtime,
            &self.flags,
            &self.size,
            &self.allocated,
            &self.counted_allocated,
        )
    }

    pub(crate) fn names(&self) -> &[u16] {
        &self.names
    }

    pub(crate) fn ads(&self) -> &[u64] {
        &self.ads_allocated
    }

    pub(crate) fn name_offsets(&self) -> (&[u32], &[u16]) {
        (&self.name_off, &self.name_len)
    }

    pub(crate) fn from_parts(root: PathBuf, parts: TreeParts) -> Tree {
        let n = parts.parent.len();
        let mut t = Tree {
            root,
            parent: parts.parent,
            first_child: parts.first_child,
            child_count: parts.child_count,
            file_id: parts.file_id,
            mtime: parts.mtime,
            flags: parts.flags,
            size: parts.size,
            allocated: parts.allocated,
            counted_allocated: parts.counted_allocated,
            ads_allocated: parts.ads_allocated,
            total_size: vec![0; n],
            total_allocated: vec![0; n],
            total_physical: vec![0; n],
            total_files: vec![0; n],
            total_dirs: vec![0; n],
            name_off: parts.name_off,
            name_len: parts.name_len,
            names: parts.names,
            journal: parts.journal,
            source: parts.source,
            ads_enabled: parts.ads_enabled,
            skipped: parts.skipped,
            cancelled: parts.cancelled,
        };
        for i in 0..n {
            t.total_size[i] = t.size[i];
            t.total_allocated[i] = t.allocated[i];
            t.total_physical[i] = t.counted_allocated[i];
            t.total_files[i] = (!t.is_dir(i as u32)) as u32;
        }
        for i in (1..n).rev() {
            let p = t.parent[i];
            if p == NONE {
                continue;
            }
            let pu = p as usize;
            t.total_size[pu] += t.total_size[i];
            t.total_allocated[pu] += t.total_allocated[i];
            t.total_physical[pu] += t.total_physical[i];
            t.total_files[pu] += t.total_files[i];
            t.total_dirs[pu] += t.total_dirs[i] + t.is_dir(i as u32) as u32;
        }
        t
    }

    /// Approximate bytes held by the tree.
    pub fn memory(&self) -> usize {
        let n = self.parent.capacity();
        n * (4 * 4 + 8 * 7 + 2 + 2) + self.names.capacity() * 2
    }
}

/// Owned arrays read back from a cache snapshot.
pub struct TreeParts {
    pub parent: Vec<u32>,
    pub first_child: Vec<u32>,
    pub child_count: Vec<u32>,
    pub file_id: Vec<u64>,
    pub mtime: Vec<i64>,
    pub flags: Vec<u16>,
    pub size: Vec<u64>,
    pub allocated: Vec<u64>,
    pub counted_allocated: Vec<u64>,
    pub ads_allocated: Vec<u64>,
    pub name_off: Vec<u32>,
    pub name_len: Vec<u16>,
    pub names: Vec<u16>,
    pub journal: Option<(u64, i64)>,
    pub source: ScanSource,
    pub ads_enabled: bool,
    pub skipped: u32,
    pub cancelled: bool,
}

/// Deterministic hard-link de-duplication over chunks in id order.
///
/// Every name keeps its raw `allocated` value; only `counted_allocated` is
/// zeroed for the second and later names of the same file id, and the
/// `HARDLINK_DUP` flag is set. Recomputing from scratch makes the result
/// independent of which backend produced the chunk (walk or USN delta).
pub fn dedupe_hardlinks(chunks: &mut [Chunk]) {
    chunks.sort_unstable_by_key(|c| c.base);
    let mut seen: HashSet<u64> = HashSet::new();
    for chunk in chunks {
        for e in &mut chunk.entries {
            e.counted_allocated = e.allocated;
            e.flags &= !FLAG_HARDLINK_DUP;
            if e.is_dir || e.file_id == 0 {
                continue;
            }
            if !seen.insert(e.file_id) {
                e.counted_allocated = 0;
                e.flags |= FLAG_HARDLINK_DUP;
            }
        }
    }
}

/// Path -> id index for instant folder-size lookup after a cache load.
pub struct PathIndex {
    map: HashMap<String, u32>,
}

fn path_key(p: &Path) -> String {
    let s = p.to_string_lossy().to_lowercase();
    s.trim_end_matches('\\').to_string()
}

impl PathIndex {
    pub fn build(tree: &Tree) -> PathIndex {
        let mut map = HashMap::with_capacity(tree.len());
        for i in 0..tree.len() as u32 {
            // Folder-size lookup only needs directories; files are reached by
            // walking from their parent. This keeps the index ~10x smaller.
            if tree.parent[i as usize] != NONE && tree.is_dir(i) {
                map.insert(path_key(&tree.path(i)), i);
            }
        }
        map.insert(path_key(&tree.root), 0);
        PathIndex { map }
    }

    pub fn get(&self, path: &Path) -> Option<u32> {
        self.map.get(&path_key(path)).copied()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}
