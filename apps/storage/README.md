# Storage

A read-only storage-analysis engine and treemap prototype for LyfeOS Explorer.

- `lyfe-storage` (library): SoA directory tree, parallel non-admin scanning, NTFS `$MFT` parsing, USN incremental changes, checksummed snapshot cache, squarified treemap layout.
- `storage-cli`: scan/export/cache/MFT-image/USN/treemap timing commands.
- `storage-prototype` (installed as Storage): dependency-free Win32/GDI treemap UI with drive and folder choice, drill-down, folder list, largest files, metric switch, search, progress, cancellation and cached sizes. Follows Windows light, dark and contrast themes and per-monitor DPI; colours come from `apps/explorer/src/palette.rs`.

No third-party crates are linked. See `THIRD_PARTY.md` and `NOTICE.md` for the RustyFiles (MIT) attribution.

## Build

```powershell
cargo build --release
cargo test
```

## Run

```powershell
# Interactive treemap (defaults to C:\Program Files; loads the snapshot cache if present)
cargo run --release --bin storage-prototype -- "C:\Program Files"

# Headless render: the real window on a private desktop, with sample drives
# (--dpi 96..384, --theme light|dark|contrast, --size WxH at 96 DPI)
cargo run --release --bin storage-prototype -- "C:\Program Files" --render out.bmp --dpi 144 --theme dark

# Scan and cache
cargo run --release --bin storage-cli -- scan "C:\Program Files" --threads 8 --cache D:\LyfeOS\cache\programfiles.snap --out D:\LyfeOS\benchmarks\programfiles.csv

# Instant folder size from a snapshot
cargo run --release --bin storage-cli -- folder-size D:\LyfeOS\cache\programfiles.snap "C:\Program Files\BraveSoftware" --metric physical --repeat 1000

# Check and apply USN deltas to a cached snapshot
cargo run --release --bin storage-cli -- refresh-status D:\LyfeOS\cache\programfiles.snap "C:\Program Files"
cargo run --release --bin storage-cli -- refresh D:\LyfeOS\cache\programfiles.snap "C:\Program Files"

# Explorer-facing demo: folder summary, children, treemap cells and date groups
cargo run --release --bin storage-cli -- demo D:\LyfeOS\cache\programfiles.snap "C:\Program Files" allocated

# Parse a dumped $MFT image (no volume access)
cargo run --release --bin storage-cli -- parse-mft C:\mft\d.mft --record-size 1024 --root "D:\"
```

The prototype cache path defaults to `%LOCALAPPDATA%\LyfeOS\storage\storage-prototype.snap`; override it with `LYFE_STORAGE_CACHE`. Started without a folder, the window scans the folder of the cached scan, or `C:\Program Files` when there is none.

Keys: Tab and Shift+Tab move between controls, arrows move in the lists, Enter opens a folder, Backspace goes up, F5 scans, Esc cancels a scan or clears the search, Ctrl+F searches, Ctrl+O chooses a folder.

## Privileges

Everything above is read-only and unprivileged. Live NTFS `$MFT` access (`StorageEngine::scan_ntfs_volume`) requires an elevated token and explicit user approval; it is not invoked by the prototype or tests.

## Known limitations

- Alternate data streams are not added to file sizes.
- No partial-result streaming during a scan.
- USN V2 records only.
- Delta refresh requires a walk-built tree with file ids (MFT-sourced trees are not refreshable yet).
- The Win32 UI is a prototype, not the final Explorer integration.
- The treemap itself is a mouse view: it has no keyboard focus and is not exposed to screen readers (the folder and file lists are). Status bar changes are not announced.

## Storage Changes

`lyfe_storage::changes` compares two **consecutive successful complete scans of
matching scope** and reports what changed. It is strictly read-only: no
cleanup, no scheduling, no resident monitor, no persistence.

```powershell
# Compare two snapshot caches (read-only; exit 1 = refused, 2 = usage/load error)
cargo run --release --bin storage-cli -- changes old.snap new.snap
cargo run --release --bin storage-cli -- changes old.snap new.snap --threshold 104857600 --material-only
```

**Scope fingerprint** = normalized root (lowercased, trailing backslashes
trimmed) + `ScanSource` + ADS-enabled flag. Walker options that cannot change
membership (thread count, queue cap, thread priority) are excluded. Mismatched
scope is **refused**, never guessed; all fingerprint fields are always present
in the tree and in cache format v3, so no cache-format change was needed.

**Completeness gate**: a scan that was cancelled, skipped entries, or hit any
inaccessible entry (including the root) is refused. Corrupt/unreadable caches
fail at load (magic/version/structure/CRC validated). A refused comparison
produces **no ChangeSet, no deletions and no history insertion** — a partial
scan can never be interpreted as mass deletion.

**Metrics**: Logical and Allocated are name-summed per the engine's own
definitions (a hard-linked file counts once per name); Physical is
object-de-duplicated via `counted_allocated`. Each `EntryChange` carries exact
name-attributed deltas for all three metrics; `ChangeSet::object_physical`
carries the authoritative per-file-identity physical deltas for hard-link
objects, so adding or removing one hard-link name never fabricates a physical
object addition/deletion, and a write through any name is detected exactly once
at object level. Sum of entry logical/allocated deltas equals the tree-total
delta; object physical deltas (id-keyed objects) plus entry physical deltas
(id-less objects) equal the tree physical-total delta. `ChangeSet::net` is
always the exact tree-root weight delta.

**Moves/renames**: a non-zero Win32 file id present in both scans with exactly
one name on each side and no common name is reported as one `Moved` change
(rename or cross-directory move), not add+delete. Zero or ambiguous identity
(multi-name churn on both sides) falls back to path-based add/delete and sets
`stable_move_detection` to false — identity is never guessed. Limitation: file
ids are only volume-unique and can be reused across the scan interval, which
can misattribute a move (same documented non-security-boundary class as
timestamp forging). Case-only renames are not reported (paths are matched
case-insensitively, as Win32).

**Threshold**: the full `ChangeSet` is always unfiltered. The configurable
threshold (default `DEFAULT_THRESHOLD_BYTES` = 500 MiB = 500*1024*1024 bytes,
configurable in bytes) only gates the `material()` view. Additions, deletions
and moves use the entry's logical size; modifications use the largest absolute
per-metric delta; object physical changes use |delta|. Inclusion is
`magnitude >= threshold` (exact boundary included); threshold 0 includes
everything. No category is hidden: omitted counts are reported.

**History**: `ChangeHistory` is an in-memory bounded deque of complete
ChangeSets (default capacity `DEFAULT_HISTORY_CAPACITY` = 8, configurable).
Oldest eviction; capacity 0 retains nothing (comparisons still succeed and are
returned); refused comparisons are never inserted (`compare_and_record`).
No unbounded persistence and no background monitor.
