# Phase 6 Report — Final Storage Validation and Explorer Handoff

**Date:** 2026-12-19
**Branch:** `feature/storage-engine` (pushed, not merged)
**Status:** Release-readiness fixes and handoff package complete; benchmark verification blocked by machine load; stopping for review
**WizTree:** 4.33 installed; 4.35 (security update) **not** installed

---

## 0. Summary

| Item | Result |
|---|---|
| Tests | **43 passed, 0 failed** (phase 5: 32) |
| MFT-tree refresh source flag | Added, persisted in cache v3; delta refresh refuses MFT-sourced trees |
| ADS | Named streams counted in on-disk allocation (MFT always; walk with `--ads`); demo allocated rose from 16,792 to 123,288 B when enabled |
| USN V3/V4 | Version is read from the 8-byte common header; V3/V4 become placeholders and force a full-scan fallback |
| Malformed/truncated USN | Reported as malformed; the delta is refused instead of advancing past unparsed data |
| Rollover / foreign / ahead | State machine plus engine regression tests; old tree preserved |
| Explorer API demo | Folder summary, children, treemap cells, navigation and date groups verified |
| Instant cached lookup | **0.277 µs/query** (10,000 repeats, demo snapshot) |
| GUI prototype | Renders from a v3 snapshot (`phase6-prototype.png`) |
| Benchmarks | **Not run: machine at 100% CPU** from an unrelated process; reported as a blocker, not a speed claim |
| MFT live test | Exact read-only plan prepared; **requires separate explicit approval** (not granted by this prompt) |
| Storage | `C:` 78.77 → 78.67 GB free; `D:` 307.85 → 307.85 GB. Attributable phase-6 usage < 10 MB on `D:`, ~0 MB on `C:` |

---

## 1. Changes in phase 6

- **`ScanSource` on the tree** (`Walk` / `Mft`), persisted in snapshot v3. `refresh_from_journal` returns `NeedsFullScan("MFT-sourced tree")` for MFT trees, whose entries lack the Win32 file ids the delta mapping needs.
- **ADS accounting:** `RawEntry::ads_allocated` and `Tree::own_ads_allocated`; named `$DATA` allocation is included in `Allocated`/`Physical` while logical size stays the unnamed stream. MFT named streams are always read. The walker enumerates streams only with `WalkOptions { ads: true }` / `--ads`, because it costs one handle per stream. exFAT returns 0.
- **USN version safety:** only `RecordLength` and `MajorVersion` are read before the version is known. V2 records are fully parsed; V3/V4 become placeholders (`major`, references 0) and set `non_v2`; the engine falls back to a full scan. A zero, unaligned, overlong or truncated record is reported malformed and also forces a full scan.
- **Rollover tests:** `NeedsFullScan` on foreign journal, rolled-over position, ahead position and MFT-sourced tree; the old tree is unchanged.
- **Guarded MFT CLI:** `storage-cli mft-scan <letter> --allow-raw-volume` refuses without the flag (verified: exit 2, no volume access) and the engine refuses without elevation. It has not been run.
- **Cache v3:** stores the scan source, the ADS setting and per-node ADS allocation; older snapshots are rejected by design.

### 1.1 Independent review and must-fix resolution

A subagent reviewed the phase-6 changes against the phase-5 design. The must-fix findings and their resolution:

| Finding | Resolution |
|---|---|
| `ExplorerStorage::scan` re-stamped the journal **after** the walk, re-introducing the skipped-change bug | Removed; the engine's pre-walk stamp is the only position saved |
| Named `$DATA` allocated size summed on every extent | Only the VCN-0 extent is counted |
| `WIN32_FIND_STREAM_DATA` buffer too small (260 vs `MAX_PATH+36`) | 296 wide characters |
| ADS setting not persisted, so refresh could mix accounting | Stored in the snapshot; refresh refuses a mismatch |
| Source gating incomplete in `stamp_journal`/`cache_state` | Both refuse MFT trees; `set_source(Mft)` clears the journal |
| Explorer surfaced an old/invalid cache as an error | `load_cache_for` returns `Ok(false)` for invalid snapshots |
| `PathIndex` did a full scan on a miss | Lowercase keys, O(1) lookup |
| Cache temp name could collide; corrupt-but-CRC-valid cache could be trusted | Unique temp name; structural validation on load |
| Unresolvable root id could advance the journal with root changes unmapped | Fails closed when the root id is unknown and the delta is non-empty |
| Unbounded changed-file set | Bounded like the folder set |

Verified afterwards by the 43-test suite, including live root-level and second-hard-link delta tests.

---

## 2. Verified results

### 2.1 ADS (demo tree, NTFS)

| Scan | Root logical | Root allocated/physical |
|---|---:|---:|
| Without `--ads` | 10,504 | 16,792 |
| With `--ads` | 10,504 | **123,288** |

The 100 KiB named stream is now counted (106,496 B of allocation). No logical size was inflated. The live unit test `alternate_data_streams_are_enumerated` also passes.

### 2.2 Explorer API demo

`storage-cli demo D:\LyfeOS\cache\phase6-demo-ads.snap <root> physical`:

```
folder: <root>
  logical=10504 allocated=123288 physical=123288 files=5 folders=3
children (Physical, largest first):
          122880 dir  a
             304 dir  b
             104 file top.txt
treemap: 3 cells
  (0,0,797,400) dir  a
  ...
date groups (UTC offset 0; Explorer passes the local offset and first weekday):
  Today: 3
```

Date grouping tests cover Today, Yesterday, Earlier this week, Last week, Earlier this month, Last month, Older, Monday-first vs Sunday-first weeks, leap day, month and year boundaries, and positive/negative time-zone offsets.

### 2.3 Delta regression

The phase-5 live delta test (`refresh_applies_live_changes`) still passes after the phase-6 changes, comparing all three metrics and file counts against a fresh scan. Phase-5 CLI evidence remains: 2 dirty folders → 32 ms rebuild → totals equal to a fresh scan; 20,000-file tree → 10 dirty folders → 32 ms rebuild → exact match.

### 2.4 GUI

`storage-prototype <root> --render phase6-prototype.bmp` loaded a v3 snapshot and rendered the treemap, folder list, largest files and status bar. Converted artifact: `D:\LyfeOS\benchmarks\raw\phase6-prototype.png`.

---

## 3. Benchmarks

**No phase-6 benchmark batch was run.** The machine was at **100% CPU** (`victory-amd`, an unrelated game launcher, had accumulated 31k CPU-seconds). Per the task and the safety rules, unrelated processes were not terminated.

- The last clean baseline is phase 4 (n=3, warm cache, `NUL`): engine **1.197 s**, **4.906 s CPU**, **75.6 MB** peak WS; WizTree 4.33 **2.535 s**, **7.641 s CPU**, **171.4 MB**.
- Phase-6 changes add 8 bytes per node (ADS total) plus one cache byte per node and an optional per-file ADS handle only when `--ads` is on. No speed or CPU claim is made for them; peak RAM cannot be re-measured reliably under the current load.
- A repeat on a quiet machine is required before release: interleaved runs, medians and ranges, separate scan/export, foreground-latency proxy.

This is an explicit blocker, not a silent omission.

---

## 4. Read-only elevated MFT test plan (approval required)

**This plan is not approved. The phase-6 prompt is not approval.**

### Preconditions

- Separate written approval for raw read-only volume access and elevation.
- Elevated PowerShell session, user present, machine otherwise idle.
- WizTree 4.33 (or 4.35 only if its installation is separately approved).
- Engine commit recorded; `C:` NTFS; no other disk tools running.
- No cache drop, no Defender changes, no dismount, no writes.

### Exact commands (from one elevated shell)

```powershell
# 0. Record the environment and the engine build
$env:CARGO_TARGET_DIR = 'D:\LyfeOS\build\cargo-target'
cargo build --release --manifest-path D:\LyfeOS\private\LyfeOS\apps\storage\Cargo.toml --bins

# 1. Non-admin correctness oracle (normal shell, before elevation)
D:\LyfeOS\build\cargo-target\release\storage-cli.exe scan "C:\" --out NUL --cache D:\LyfeOS\cache\oracle-c.snap

# 2. Elevated MFT runs (7 interleaved ABBA replicates)
D:\LyfeOS\build\cargo-target\release\storage-cli.exe mft-scan C --allow-raw-volume
& 'C:\Program Files\WizTree\WizTree64.exe' C: /export=NUL /admin=1
```

Use `tools/bench.ps1` for wall time, CPU, peak WS and I/O counters around each command. Stop immediately on any I/O error.

### Metrics and acceptance

- Wall, CPU, peak WS/pagefile, all six I/O counters, cancellation after 1 s.
- Totals compared with the non-admin oracle and WizTree; differences classified as ACL-hidden entries, hard links, resident files, WOF, sparse/compressed or ADS.
- Pass only if: zero writes, no errors, medians and ranges reported, and the MFT totals differ from the oracle only by explained categories.
- The MFT reader is currently unverified live; this is a correctness test as much as a benchmark.

---

## 5. Explorer handoff checklist

- [x] Reusable, UI-agnostic engine crate (`apps/storage`, zero external crates)
- [x] Versioned public API and documentation (`STORAGE_ENGINE_API.md`)
- [x] Cached folder sizes (O(1) after load; 0.277 µs/query measured)
- [x] Treemap layout (`squarify`) with property tests
- [x] Treemap ↔ folder navigation helpers (`path_of`, `parent_of`, `children`)
- [x] Largest files/folders query
- [x] Logical / allocated / physical metrics
- [x] Scan progress, cancellation, partial results
- [x] Event channel for cache/scan/refresh state
- [x] Snapshot cache v3 with journal position and scan source
- [x] USN delta application for walk-built trees (create/delete/rename/move/hard links)
- [x] Journal rollover / foreign / ahead fallback
- [x] Date grouping helper (all seven Explorer groups; locale week start; time-zone offset)
- [x] Win32 treemap prototype demonstrating the above
- [x] 43 automated tests
- [ ] Live elevated MFT validation (blocked: approval)
- [ ] Quiet-machine benchmark verification (blocked: 100% load)
- [ ] Cold-cache measurement (blocked: needs admin cache drop)
- [ ] Per-file ADS display in the UI (engine supports; UI shows the aggregate)
- [ ] Full Explorer UI / P0 shared-UI stack (out of scope, needs approval)

### API example

```rust
let mut ex = ExplorerStorage::new(cache_dir);
ex.load_cache_for(Path::new(r"C:\Program Files"))?;
let size = ex.folder_size(Path::new(r"C:\Program Files\BraveSoftware"), Metric::Physical);
let cells = ex.treemap(Path::new(r"C:\Program Files"),
                       Rect::new(0.0, 0.0, 800.0, 500.0),
                       Metric::Allocated, 2.0, 500);
let next = cells.first().and_then(|c| ex.path_of(c.id)); // navigate Explorer here
let groups = ex.group_children_by_date(Path::new(r"C:\Program Files"),
                                       Metric::Logical, now_filetime(), -300, 0);

match ex.refresh(Path::new(r"C:\Program Files"), cancel, progress, WalkOptions::default()) {
    RefreshOutcome::Applied { .. } | RefreshOutcome::UpToDate => {}
    RefreshOutcome::NeedsFullScan(why) => { /* rescan; why says why */ }
    RefreshOutcome::Cancelled => {}
}
```

---

## 6. Storage consumption

| Item | Start of phase 6 | Final |
|---|---:|---:|
| `C:` free | 78.77 GB | 78.67 GB |
| `D:` free | 307.85 GB | 307.85 GB |

- Attributable phase-6 usage: **< 10 MB on `D:`** (cargo target + benchmarks + cache) and **~0 MB on `C:`**. Limits are 2 GB / 250 MB.
- Project directories total ~1.34 GB (`benchmarks` 1,120 MB, `build/cargo-target` 131 MB, `cache` 89 MB, private clone 0.3 MB).
- **18.6 GB `D:` decrease:** the project directories total ~1.34 GB and have not changed by anything resembling 18.6 GB, so the decrease is outside the project. Per the privacy instruction, unrelated personal directories were not inspected, and nothing was deleted.
- Safe cleanup candidates (not deleted): reproducible raw CSVs (~1.1 GB), debug build artifacts, regenerable cache snapshots.
- No existing user file or research document was deleted.

---

## 7. Source, licence and private-data audit

- No new external crates; `Cargo.lock` unchanged in dependency content.
- RustyFiles MIT notice and licence remain in `apps/storage/NOTICE.md`, `THIRD_PARTY.md` and `LICENSE-RUSTYFILES`.
- No WizTree code, binary or decompiled material.
- Committed changes are source, tests and Markdown only. Raw CSV exports, snapshots, executables and the private clone stay gitignored.
- No secrets or private filesystem metadata were found in the diff.

---

## 8. Remaining blockers and next steps

1. **Elevation approval** for the MFT plan in §4.
2. **Quiet machine** for benchmark verification.
3. **Cold cache** measurement (admin cache drop or reboot).
4. **ReFS/V3/V4 USN** is an explicit fallback, not supported.
5. **ADS UI** shows the aggregate allocation, not a per-stream list.
6. **P0 shared-UI decision** before any Explorer pane is built; no full Explorer UI was implemented.

Next steps after review: approve or decline elevation; re-run the benchmark matrix when idle; then integrate `ExplorerStorage` into the P0-approved Explorer UI.

---

## 9. Commit

Committed on `feature/storage-engine` and pushed to the private repository after the diff audit and test run. No merge to `main`. The commit hash is in the handback.
