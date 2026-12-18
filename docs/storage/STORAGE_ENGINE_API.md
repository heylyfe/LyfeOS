# Storage Engine API

**Crate:** `lyfe-storage` (`apps/storage`) · **Status:** pre-1.0, phase 3 prototype
**Date:** 2026-12-18

The API is read-only and has no persistent service. Scan data is owned by a `StorageEngine`; the UI queries it on the same thread or hands an `Arc<Mutex<…>>` to its renderer. The NTFS `$MFT` path is the only part that needs an elevated helper, and it is isolated behind an explicit approval flag.

---

## 1. Types at a glance

```rust
pub enum Metric { Logical, Allocated, Physical }

pub struct StorageEngine { /* private */ }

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
}
```

| Metric | Meaning | Source |
|---|---|---|
| `Logical` | Sum of file lengths. A hard-linked file counts under every name (Explorer semantics). | `EndOfFile` / resident value length |
| `Allocated` | Sum of on-disk allocation per name. Hard links count repeatedly. | `$DATA.AllocatedSize`, `FILE_ID_BOTH_DIR_INFO.AllocationSize`, corrected with `FILE_STANDARD_INFO` when a directory entry reports 0 |
| `Physical` | On-disk allocation with duplicate hard-link names counted once. | File-reference de-duplication |

`Allocated` answers "what does Explorer/WizTree add up"; `Physical` answers "how much space is actually consumed".

---

## 2. `StorageEngine`

```rust
impl StorageEngine {
    pub fn new() -> Self;

    pub fn scan_path(
        &mut self,
        root: &Path,
        cancel: Arc<AtomicBool>,
        progress: Arc<walk::Progress>,
        threads: usize,
    ) -> ScanSummary;

    pub fn scan_mft_image(
        &mut self,
        data: &[u8],
        record_size: usize,
        sector_size: usize,
        root: &Path,
        cancel: &AtomicBool,
    ) -> ScanSummary;

    pub fn scan_ntfs_volume(
        &mut self,
        letter: char,
        cancel: Arc<AtomicBool>,
        approved: bool,
    ) -> io::Result<ScanSummary>;

    pub fn load_cache(&mut self, path: &Path) -> io::Result<()>;
    pub fn save_cache(&self, path: &Path) -> io::Result<()>;

    pub fn folder_size(&self, path: &Path, metric: Metric) -> Option<u64>;
    pub fn children(&self, path: &Path, metric: Metric) -> Vec<(PathBuf, u64, bool)>;
    pub fn largest_files(&self, path: &Path, n: usize, metric: Metric) -> Vec<(PathBuf, u64)>;

    pub fn tree(&self) -> Option<&Tree>;
    pub fn index(&self) -> Option<&PathIndex>;
}
```

### Behaviour

- `scan_path` never touches a raw volume and needs no privilege. It walks with `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)` and falls back to `FindFirstFileExW` per directory when that class is unsupported.
- `cancel` is cooperative: workers stop between directories and buffer entries; the partial tree is assembled and kept. The CLI exits `130`.
- `progress` is lock-free (`AtomicU64` entries, bytes, dirs) so a UI can poll it while the scan runs.
- `threads` is clamped to `1..=64`.
- `scan_mft_image` parses a **dumped** `$MFT` file or any in-memory image. It is unprivileged and is what the synthetic tests exercise.
- `scan_ntfs_volume` is the only privileged call. It returns `PermissionDenied` unless `approved == true` **and** the process token is elevated. It must not be called without the user's explicit consent.
- `load_cache`/`save_cache` use a checksummed binary snapshot; saving is atomic (temp file, fsync, rename).
- `folder_size` is O(1) after the path index is built (measured 0.092 µs per query in-process). The index covers directories; files are reached through their parent.
- `children` and `largest_files` sort by the chosen metric, largest first.

### Example: folder-size column

```rust
let mut engine = StorageEngine::new();
engine.load_cache(Path::new(r"D:\LyfeOS\cache\C.snap"))?;
let size = engine.folder_size(Path::new(r"C:\Program Files\BraveSoftware"), Metric::Logical);
```

### Example: background scan

```rust
let cancel = Arc::new(AtomicBool::new(false));
let progress = Arc::new(Progress::default());
std::thread::spawn({
    let cancel = Arc::clone(&cancel);
    let progress = Arc::clone(&progress);
    move || {
        let mut engine = StorageEngine::new();
        let summary = engine.scan_path(Path::new("C:\\"), cancel, progress, 8);
        if !summary.cancelled {
            engine.save_cache(Path::new(r"D:\LyfeOS\cache\C.snap")).ok();
        }
    }
});
```

---

## 3. `Tree`

The SoA tree is public for read-only queries:

```rust
impl Tree {
    pub fn len(&self) -> usize;
    pub fn root(&self) -> &Path;
    pub fn is_dir(&self, i: u32) -> bool;
    pub fn is_reparse(&self, i: u32) -> bool;
    pub fn is_hardlink_dup(&self, i: u32) -> bool;
    pub fn name(&self, i: u32) -> String;
    pub fn name_os(&self, i: u32) -> OsString;
    pub fn parent(&self, i: u32) -> Option<u32>;
    pub fn children(&self, i: u32) -> impl Iterator<Item = u32> + '_;
    pub fn weight(&self, i: u32, m: Metric) -> u64;
    pub fn own_size(&self, i: u32) -> u64;
    pub fn own_allocated(&self, i: u32) -> u64;
    pub fn files(&self, i: u32) -> u32;
    pub fn dirs(&self, i: u32) -> u32;
    pub fn path(&self, i: u32) -> PathBuf;
    pub fn find(&self, path: &Path) -> Option<u32>;
    pub fn top_files(&self, i: u32, n: usize, m: Metric) -> Vec<u32>;
    pub fn memory(&self) -> usize;
}
```

Invariants:

- Id 0 is the scan root. A parent's id is always smaller than its children's, so aggregation is one backwards pass.
- `children(i)` yields a contiguous id range, filtered for holes left by cancellation.
- Names are stored as UTF-16 and converted lossily only for display; `name_os`/`path` preserve exact Windows names.
- `top_files` is O(subtree) per call in this prototype; cache the result per folder for very large trees.

`PathIndex` maps directory paths to ids for instant lookup. It is built lazily by the engine after a scan or cache load and holds directories only (about 10× smaller than indexing every file).

---

## 4. Treemap

```rust
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
pub fn squarify(weights: &[u64], bounds: Rect) -> Vec<Rect>;
```

- One rectangle per weight, in input order, tiling `bounds` without overlap and with areas proportional to the weights.
- Weights should be sorted descending for good aspect ratios; zero weights get an empty rectangle.
- Measured 0.41 ms for 10,000 items and 6.06 ms for 100,000 items (20 repetitions, Ryzen 5 9600X).
- f32 output is intended for drawing; use the node ids alongside for hit-testing.

---

## 5. USN incremental refresh

```rust
pub struct Journal { pub id: u64, pub first: i64, pub next: i64 }
pub fn query(path: &Path) -> Option<Journal>;
pub fn changed_folders(path: &Path, id: u64, from: i64, max: usize)
    -> Result<(HashSet<u64>, i64), UsnError>;
pub struct UsnRecord { pub file_reference: u64, pub parent: u64, pub reason: u32 }
pub fn parse_records(buf: &[u8]) -> (i64, Vec<UsnRecord>);
```

- Lives in `usn.rs`; read-only, no raw volume handle.
- `query` works on a folder handle. `changed_folders` uses `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL` (Windows 10 1709+), so it returns parent folder ids without names. Re-list the changed folders and update the tree.
- Store `(id, next)` with the snapshot. If the journal id changed or `from < first`, discard the delta and rescan.
- The parser validates record lengths and ignores non-V2 records. V3/V4 (ReFS) are not handled.

---

## 6. MFT parsing

```rust
pub struct MftTable { pub entries: Vec<MftEntry>, pub skipped: u32 }
impl MftTable {
    pub fn parse_image(data: &[u8], record_size: usize, sector_size: usize) -> MftTable;
    pub fn record_count(&self) -> usize;
    pub fn build_chunks(&self, root_path: &Path, cancel: &AtomicBool) -> MftTreeResult;
}
pub fn parse_boot_sector(b: &[u8]) -> Option<BootInfo>;
pub fn parse_data_runs(list: &[u8]) -> Option<Vec<DataRun>>;
pub fn apply_fixups(record: &mut [u8], bytes_per_sector: usize) -> bool;
pub fn parse_record(number: u64, record: &[u8]) -> Option<Record>;
```

- `parse_image` validates each record's update sequence, bounds-checks every attribute, merges extension records into their base, and counts records it had to skip.
- `build_chunks` reconstructs the directory tree from `$FILE_NAME` parent references, starting at record 5. It drops records below 16 (NTFS metadata) except the root, drops unused records, keeps every hard-link name, and de-duplicates allocation by record number.
- `read_volume_table(letter, cancel)` is the privileged reader. It is compiled but **not executed** in phase 3; see §8.

---

## 7. Threading, cancellation and memory

- The walk uses a shared work queue with a condvar; a parent lists its directory and reserves child ids atomically, so parent ids stay below child ids without a second sort.
- Cancellation is an `AtomicBool` checked per directory and per buffer entry.
- The tree is assembled once at the end; memory is the SoA arrays plus the UTF-16 pool. Measured 76.6 MB peak for 297k entries (including the scan pipeline), versus 146.5 MB for the phase-2 prototype.
- There is no persistent thread, timer or service. When no scan is running, only the tree (and optionally its cache mapping) remains.

---

## 8. Security boundaries

| Component | Privilege | Can it parse untrusted disk bytes? |
|---|---|---|
| `StorageEngine::scan_path` | Normal user | Yes (directory metadata from the OS) |
| `MftTable::parse_image` | Normal user | **Yes** (this is the hardened parser) |
| `scan_ntfs_volume` / `read_volume_table` | Administrator | Reads raw `$MFT`; parsing happens in the same process in this prototype |
| Future broker | Administrator | **No** — raw reads only; parsing stays in Explorer |

Phase 3 does not run the privileged path. The production design (`STORAGE_ENGINE_ARCHITECTURE.md` ADR-3) keeps the elevated broker to raw reads and parses in the unprivileged process.

---

## 9. Stability and versioning

- Pre-1.0: the public items above are the intended stable surface; internal fields are private.
- The cache format has an explicit `LFSNAP01` magic and version. A mismatch is rejected, not guessed. Old snapshots are disposable by design.
- `Metric` semantics must never change silently; a new variant is additive.
- Future additions expected in the same API: partial-tree streaming, a live change subscription, ACL-aware filtering, ADS records, and a per-folder preference store for Explorer. Date grouping and view preferences are Explorer concerns; the engine already exposes stable node ids and modification times so the UI can group and persist them without rescanning.

---

## 10. Known limitations

- No partial results during a scan; the tree is published when the walk finishes (progress is available, the tree is not).
- No ACL filtering: the non-admin walk sees what the user can read; an elevated MFT scan sees everything.
- Named alternate data streams are not added to file sizes (neither WizTree nor RustyFiles does in its disk-usage view).
- `top_files` sorts the whole subtree per call.
- USN handles V2 records only.
- The Win32 UI is a prototype, not the final Explorer integration.
