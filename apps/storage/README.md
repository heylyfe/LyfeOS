# Storage

A read-only storage-analysis engine and treemap prototype for LyfeOS Explorer.

- `lyfe-storage` (library): SoA directory tree, parallel non-admin scanning, NTFS `$MFT` parsing, USN incremental changes, checksummed snapshot cache, squarified treemap layout.
- `storage-cli`: scan/export/cache/MFT-image/USN/treemap timing commands.
- `storage-prototype`: dependency-free Win32/GDI treemap UI with drill-down, folder list, largest files, metric switch, search, progress, cancellation and cached sizes.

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

# Headless render (no window)
cargo run --release --bin storage-prototype -- "C:\Program Files" --render out.bmp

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

The prototype cache path defaults to `D:\LyfeOS\cache\storage-prototype.snap`; override it with `LYFE_STORAGE_CACHE`.

## Privileges

Everything above is read-only and unprivileged. Live NTFS `$MFT` access (`StorageEngine::scan_ntfs_volume`) requires an elevated token and explicit user approval; it is not invoked by the prototype or tests.

## Known limitations

- Alternate data streams are not added to file sizes.
- No partial-result streaming during a scan.
- USN V2 records only.
- Delta refresh requires a walk-built tree with file ids (MFT-sourced trees are not refreshable yet).
- The Win32 UI is a prototype, not the final Explorer integration.
