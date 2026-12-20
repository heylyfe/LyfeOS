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
    pub dir_calls: u64,
    pub wof_queries: u64,
    pub max_queue: u64,
    pub max_local: u64,
}

pub enum CacheState {
    NoCache,
    Unavailable,
    Fresh,
    Changed { folders: usize },
    ForeignJournal,
    RolledOver,
    Ahead,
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

    pub fn scan_path_opts(
        &mut self,
        root: &Path,
        cancel: Arc<AtomicBool>,
        progress: Arc<walk::Progress>,
        opts: walk::WalkOptions,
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

    pub fn stamp_journal(&mut self, path: &Path) -> Option<usn::Journal>;
    pub fn cache_state(&self, root: &Path) -> CacheState;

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
- `threads` is clamped to `1..=64`; the default is `min(available cores, 8)`.
- `scan_path_opts` exposes the phase-4 walker settings: `WalkOptions { threads, queue_cap, below_normal }`. The default is 8 workers (or fewer), a 2,048-task shared queue with bounded local overflow, and below-normal thread priority. Measured: 8 workers were faster than 12 on this 12-thread machine (1.19 s vs 1.37 s) and used less CPU; below-normal priority reduced median scheduler delay during a scan from 257 µs to 179 µs.
- `stamp_journal` stores the volume's current USN id/position in the tree; `save_cache` persists it. `cache_state` reports `Fresh`, `Changed { folders }`, `ForeignJournal`, `RolledOver`, `Ahead`, `Unavailable` or `NoCache`, counted only for folders inside the scanned root. Delta application is implemented by `refresh_from_journal` (see §11).
- A scan captures the journal position **before** the walk and stores it with the tree. Changes made during a scan are therefore still ahead of the saved position and are caught by the next refresh.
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
pub enum JournalCheck { Current { from: i64, next: i64 }, ForeignJournal, RolledOver, Ahead }
pub fn query(path: &Path) -> Option<Journal>;
pub fn journal_check(now: Journal, saved_id: u64, saved_usn: i64) -> JournalCheck;
pub fn changed_folders(
    path: &Path, id: u64, from: i64, max: usize,
    reason_mask: u32, cancel: &AtomicBool,
) -> Result<(HashSet<u64>, i64), UsnError>;
pub struct UsnRecord { pub file_reference: u64, pub parent: u64, pub reason: u32, pub major: u16, pub name: Option<String> }
pub fn parse_records(buf: &[u8]) -> (i64, Vec<UsnRecord>);
```

- Lives in `usn.rs`; read-only, no raw volume handle.
- `query` works on a folder handle. `changed_folders` uses `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL` (Windows 10 1709+), so it returns parent folder ids without names. Re-list the changed folders and update the tree.
- `journal_check` is the rollover state machine: same id and position in range → `Current`; new journal id → `ForeignJournal`; position below `first` → `RolledOver`; position above `next` → `Ahead`.
- `parse_records` validates alignment, minimum length and buffer bounds, skips V3/V4 records without trusting their layout, and decodes a V2 name only when its offset/length fit.
- `changed_folders` honours `reason_mask`, checks `cancel` between reads, and returns `UsnError::Cancelled` when stopped.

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
- The shared queue is bounded (`queue_cap`, default 2,048). A worker keeps overflow on a local stack and periodically returns half of it to the queue, so the queue cannot grow without limit and no worker hoards work. In a 297k-entry scan the observed maximum was 2,048 queued and 482 local tasks.
- Default workers: `min(available cores, 8)`, running at `THREAD_PRIORITY_BELOW_NORMAL`. On the benchmark machine 8 workers beat 12 (1.19 s vs 1.37 s) with lower CPU, and below-normal priority reduced median scheduler delay from 257 µs to 179 µs.
- Cancellation is an `AtomicBool` checked per directory and per buffer entry.
- The tree is assembled once at the end; memory is the SoA arrays plus the UTF-16 pool. Measured ~75.6 MB peak for 297k entries after phase-4 buffer reuse (146.5 MB in the phase-2 prototype).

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
- USN deltas are detected and applied by re-listing affected subtrees; content changes through one hard-link name invalidate all names of that file. Changes that the journal cannot represent (V3/V4 records) fall back to a full scan.
- Foreground responsiveness is measured by a 5 ms timer-overshoot proxy, not by real UI frame times.
- No ACL filtering: the non-admin walk sees what the user can read; an elevated MFT scan sees everything.
- Named alternate data streams are not added to file sizes (neither WizTree nor RustyFiles does in its disk-usage view).
- `top_files` sorts the whole subtree per call.
- USN handles V2 records only.
- The Win32 UI is a prototype, not the final Explorer integration.

---

## 11. Phase 5 additions

### 11.1 Transactional USN delta

```rust
pub enum RefreshOutcome {
    UpToDate,
    Applied { dirty_folders: usize, relisted: usize,
              entries_before: u64, entries_after: u64, elapsed_ms: u64 },
    NeedsFullScan(&'static str),
    Cancelled,
}

impl StorageEngine {
    pub fn refresh_from_journal(
        &mut self, root: &Path,
        cancel: Arc<AtomicBool>, progress: Arc<walk::Progress>,
        opts: walk::WalkOptions,
    ) -> RefreshOutcome;
}
```

How it works:

1. The snapshot's journal id/position is compared with the live journal (`Current` required; recreated, rolled over or ahead positions return `NeedsFullScan`).
2. The journal delta since that position yields changed parent folders and changed file references.
3. Parent references are matched to folder nodes with the 48-bit record mask applied on both sides; the scan root's own reference maps to id 0; a changed file marks every parent of every hard-link name.
4. Folders that no longer exist are replaced by their parent. Only topmost dirty folders are re-listed.
5. Each dirty subtree is re-walked; the tree is rebuilt breadth-first by reusing untouched chunks and splicing the new subtrees with collision-free renumbering. Hard links are de-duplicated globally. The new tree is published only after a complete rebuild (transactional); the journal position saved is the one read **before** the walks, so changes during the refresh are caught next time.
6. A dirty reparse point is never followed, and a snapshot with missing directory ids, a different root, a partial scan, or non-V2 records refuses the delta.

### 11.2 Explorer façade (`explorer.rs`)

```rust
pub struct ExplorerStorage { /* owns a StorageEngine */ }
pub enum StorageEvent {
    CacheLoaded { root: PathBuf, state: CacheState },
    ScanStarted { root: PathBuf },
    ScanProgress { entries: u64, bytes: u64 },
    ScanFinished { summary: ScanSummary },
    ScanCancelled,
    ScanFailed { message: String },
    RefreshApplied { outcome: RefreshOutcome },
}

impl ExplorerStorage {
    pub fn new(cache_dir: PathBuf) -> Self;
    pub fn from_engine(engine: StorageEngine, cache_dir: PathBuf) -> Self;
    pub fn subscribe(&mut self) -> Receiver<StorageEvent>;
    pub fn cache_path_for(&self, root: &Path) -> PathBuf;
    pub fn load_cache_for(&mut self, root: &Path) -> io::Result<bool>;
    pub fn scan(&mut self, root: &Path, cancel: Arc<AtomicBool>,
                progress: Arc<Progress>, opts: WalkOptions) -> ScanSummary;
    pub fn refresh(&mut self, root: &Path, cancel: Arc<AtomicBool>,
                   progress: Arc<Progress>, opts: WalkOptions) -> RefreshOutcome;
    pub fn folder_size(&self, path: &Path, metric: Metric) -> Option<u64>;
    pub fn folder_summary(&self, path: &Path) -> Option<FolderSummary>;
    pub fn children(&self, path: &Path, metric: Metric) -> Vec<FolderItem>;
    pub fn largest_files(&self, path: &Path, n: usize, metric: Metric) -> Vec<FolderItem>;
    pub fn treemap(&self, path: &Path, bounds: Rect, metric: Metric,
                   min_side: f32, max_items: usize) -> Vec<TreemapItem>;
    pub fn path_of(&self, id: u32) -> Option<PathBuf>;
    pub fn parent_of(&self, id: u32) -> Option<u32>;
    pub fn group_children_by_date(&self, path: &Path, metric: Metric,
        now_filetime: i64, tz_offset_minutes: i32, first_day_of_week: u32)
        -> Vec<(DateGroup, Vec<FolderItem>)>;
}
```

No windowing types are involved; any UI stack can consume it. `subscribe` returns an `mpsc::Receiver` polled by the UI thread.

### 11.3 Date grouping

```rust
pub enum DateGroup { Today, Yesterday, EarlierThisWeek, LastWeek,
                     EarlierThisMonth, LastMonth, Older }
pub fn date_group(modified_filetime: i64, now_filetime: i64,
                  tz_offset_minutes: i32, first_day_of_week: u32) -> DateGroup;
pub fn filetime_from_civil(y: i32, m: u32, d: u32, hh: u32, mm: u32, ss: u32) -> i64;
pub fn now_filetime() -> i64;
```

`DateGroup::ALL` is the canonical Explorer order, including empty groups. `first_day_of_week` follows the Windows convention (0 = Sunday). The caller supplies the UTC offset for the date so the platform's time-zone/DST conversion stays in the UI layer; leap days, month and year boundaries are covered by tests.

### 11.4 Example: size column + treemap pane

```rust
let mut ex = ExplorerStorage::new(cache_dir);
ex.load_cache_for(Path::new(r"C:\Program Files"))?;
let size = ex.folder_size(Path::new(r"C:\Program Files\BraveSoftware"), Metric::Physical);
let cells = ex.treemap(Path::new(r"C:\Program Files"),
                       Rect::new(0.0, 0.0, 800.0, 500.0), Metric::Allocated, 2.0, 500);
if let Some(cell) = cells.first() {
    let next = ex.path_of(cell.id);       // navigate Explorer to this folder
}
let groups = ex.group_children_by_date(Path::new(r"C:\Program Files"), Metric::Logical,
                                       now_filetime(), -300, 0);
```

### 11.5 Remaining limits

- Delta refresh assumes a walk-built tree with file ids; an MFT-sourced tree has no source flag yet and is documented as not refreshable.
- A change within a directory whose own entry metadata (mtime) changed is not re-queried; only its contents are.
- Directory hard links (rare) reuse the first name; other names are not emitted as separate nodes.
- ReFS/V3/V4 journal records fall back to a full scan.


---

## 12. Phase 6 additions (release readiness)

- **Scan source.** `Tree::source()` returns `ScanSource::Walk` or `ScanSource::Mft`; it is persisted in the snapshot. `refresh_from_journal` refuses an MFT-sourced tree (`NeedsFullScan("MFT-sourced tree")`), because its entries do not carry the Win32 file ids the delta mapping needs.
- **ADS accounting.** Named `$DATA` streams are summed into `RawEntry::ads_allocated` and included in the on-disk allocation (`Allocated`/`Physical`); the logical length remains the unnamed stream. `Tree::own_ads_allocated(i)` exposes a file's figure. The MFT backend reads named streams directly; the walk backend enumerates them only with `WalkOptions { ads: true }` / `storage-cli scan … --ads` because it costs one handle per stream. Filesystems without streams (exFAT) return 0.
- **Snapshot v3.** The cache now stores the scan source and per-node ADS allocation. Older snapshots are rejected as before (the cache is disposable).
- **USN record versions.** Only the first 8 bytes of a record are read before its version is known. V3/V4 records become placeholders (`major` set, references 0) and set `UsnChanges::non_v2`; the engine then returns `NeedsFullScan` instead of applying an incomplete delta. A zero/misaligned/overlong/truncated record is reported as malformed and also forces a full scan.
- **Guarded MFT entry point.** `storage-cli mft-scan <letter> --allow-raw-volume` calls `StorageEngine::scan_ntfs_volume`. It refuses without the flag, and the engine refuses unless the process is elevated. It has not been run; see the approval plan in `PHASE6_REPORT.md`.
- **ADS setting is part of the snapshot.** A walk tree records whether streams were enumerated; `refresh_from_journal` refuses to mix a different setting (`NeedsFullScan("ADS setting changed")`). MFT trees always include named streams.
- **Source gating is enforced at every journal entry point.** `set_source(ScanSource::Mft)` clears any stored journal position, `stamp_journal` returns `None`, and `cache_state` returns `NoCache` for MFT trees.
- **Explorer treats an unreadable or old snapshot as absent** (`load_cache_for` → `Ok(false)`), so the UI rescans instead of showing an error.
- **Snapshot loading validates structure** (parent before child, child ranges and name ranges inside bounds) in addition to the checksum, and saves through a unique temporary file.
- **PathIndex keys are normalized lowercase**, so a lookup is O(1) instead of a full scan on a miss.
- **USN deltas are bounded** for both distinct folders and changed files; exceeding either returns `UsnError::Lost` and the engine falls back to a full scan.
