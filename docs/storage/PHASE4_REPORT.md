# Phase 4 Report — Storage Engine Hardening

**Date:** 2026-12-19
**Branch:** `feature/storage-engine` in `D:\LyfeOS\private\LyfeOS` (not merged)
**Status:** Hardening, profiling and incremental-cache work complete; stopping for review
**Phase 5 note:** an independent methodology review re-qualified some benchmark claims in this report. See `PHASE5_REPORT.md` §4.5 for the corrections (single-session WizTree comparison, CPU-ratio robustness, working-set vs private bytes, n=2 rows).
**Machine:** Windows 11 Pro 10.0.26300 · Ryzen 5 9600X (6C/12T) · 15.1 GiB RAM · NTFS NVMe `C:` · exFAT USB SSD `D:`

---

## 0. Summary

| Metric on `C:\Program Files` (297k entries, 92.2 GB, warm cache, output to `NUL`) | Phase 3 | Phase 4 | WizTree 4.33 (same session) |
|---|---:|---:|---:|
| Wall median | 2.543 s | **1.197 s** | 2.535 s |
| CPU time median | 19.984 s | **4.906 s** | 7.641 s |
| Peak working set | 76.6 MB | **75.6 MB** | 171.4 MB |

Phase 4 is **2.12× faster in wall time** and uses **4.07× less CPU** than phase 3, with unchanged RAM. Against WizTree in the same session it is **2.12× faster in wall time**, uses **1.56× less CPU** and **2.27× less RAM** in non-admin mode. The MFT/admin path remains unmeasured.

The dominant cause was found by instrumentation: the walker allocated and zeroed a fresh 1 MiB directory buffer for **every directory** (47,762 directory calls). That is roughly 48 GB of memset per scan. Reusing one buffer per worker cut CPU by about 4× and wall time by about 2×. No claim is made about WizTree's MFT mode, where it is expected to be much faster.

---

## 1. Scope and constraints

- Read `AGENTS.md`, `ROADMAP.md`, `docs/RUST_CANDIDATES.md` and the phase-3 report before starting.
- Work continued on `feature/storage-engine`; `main` was not touched.
- **No elevation, raw live-volume access or cold-cache manipulation** was performed. MFT work used synthetic in-memory images only.
- No OS settings, security protections or drivers were changed.
- Storage limits: 2 GB additional on `D:`, 250 MB on `C:` (see §9).
- No merge and no push before the final source audit.

---

## 2. Profiling method

The engine already reports phase timings (`walk`, `assemble`, `index`, `export`). Phase 4 added walker counters, printed by `storage-cli scan … --profile`:

| Counter | Meaning | Observed on `C:\Program Files` |
|---|---|---:|
| `dir_calls` | `GetFileInformationByHandleEx` calls | 47,762 |
| `wof_queries` | extra `FILE_STANDARD_INFO` opens for zero-allocation files | 123 |
| `max_queue` | shared work queue high-water | 2,048 (the cap) |
| `max_local` | per-worker overflow stack high-water | 482 |

The phase split before the fix was walk ≈ 3.7 s of 3.83 s wall; assemble 0.07 s; index 0.07 s. The walk was therefore the only meaningful target.

### 2.1 Root cause and fix

`scan_dir` created `vec![0u64; 1 MiB / 8]` for every directory. At 47.7k directories that is ~48 GB of zero-fill plus 47.7k large allocations per scan. The buffer is now allocated once per worker and reused for every directory (`worker()` in `walk.rs`).

Additional changes in the same pass:

- No `PathBuf` is built for ordinary files; a child path is created only for directories and for the rare zero-allocation file that needs a second query.
- The shared queue is bounded (`queue_cap`, default 2,048). Workers keep overflow on a local stack and return half of it when it exceeds 1,024 tasks.
- Workers run at `THREAD_PRIORITY_BELOW_NORMAL`.
- Default workers are `min(available cores, 8)`.

---

## 3. Benchmarks

All runs: same dataset, same user, warm cache, CSV to `NUL`, hidden windows, 50 ms process-counter polling. Medians over repeated runs; full raw data in `D:\LyfeOS\benchmarks\phase4-bench-opt.csv`.

### 3.1 Before/after and WizTree (same session)

| Tool | Runs (s) | Wall median | Peak WS | CPU median |
|---|---|---:|---:|---:|
| Phase 3 (pre-fix) | 2.409 / 2.543 / 2.852 | 2.543 | 76.6 MB | 19.984 s |
| **Phase 4 default (8T, below-normal)** | 1.212 / 1.186 / 1.197 | **1.197** | **75.6 MB** | **4.906 s** |
| WizTree 4.33 non-admin | 9.394 / 2.483 / 2.535 | 2.535 | 171.4 MB | 7.641 s |

WizTree has a 9.4 s outlier; the 2.48/2.54 s pair is consistent with its earlier warm runs (2.13 s median in the phase-3 matrix). Even against its best pair, phase 4 is faster. Cross-session wall time remains variable, but the CPU reduction (19.98 → 4.91 s) is far larger than the observed noise and has a concrete cause.

### 3.2 Worker count and priority (post-fix)

| Config | Wall median | CPU median | Notes |
|---|---:|---:|---|
| 4 threads, below-normal | 1.463 s | 4.196 s | Lowest CPU, 23% slower than 8 |
| **8 threads, below-normal** | **1.19 s** | 4.90 s | Default; best wall/CPU balance |
| 8 threads, normal | 1.195 s | 4.87 s | Same wall within noise |
| 12 threads, below-normal | 1.37 s | 5.23 s | Slower than 8, more CPU |
| 12 threads, normal | 1.304 s | 5.63 s | More CPU than below-normal |

Eight workers is the measured sweet spot on this 12-thread CPU. Twelve workers add contention without reducing wall time. Below-normal priority does not cost measurable wall time at 8 workers and reduces foreground impact (§3.4).

### 3.3 Scan vs export

| Configuration | Wall median | CPU median | Peak WS |
|---|---:|---:|---:|
| Scan only (no export) | 0.919 s | 4.67 s | 72.5 MB |
| Scan + CSV to `NUL` | 1.197 s | 4.91 s | 75.6 MB |

CSV formatting and writing to `NUL` cost about **0.28 s wall / 0.24 s CPU**. Export to a real USB file is much more variable (3.5–5 s in earlier runs) and is dominated by storage latency, not the engine. The CLI can now stream a scan without any CSV when results are for on-screen use.

### 3.4 Foreground responsiveness proxy

A helper thread requests 5 ms sleeps and records overshoot, first idle and then during the scan:

| Config | Idle p50 | During scan p50 | Median delta | During scan p99 |
|---|---:|---:|---:|---:|
| 8T, below-normal | 149 µs | 328 µs | **179 µs** | 1.09 ms |
| 12T, normal | 176 µs | 433 µs | 257 µs | 1.15 ms |

This is a scheduler-latency proxy, not UI frame timing, but it shows the below-normal 8-worker configuration delays foreground timers ~30% less than the 12-worker normal configuration. Sub-millisecond p50 and ~1 ms p99 are consistent with a responsive UI.

---

## 4. Incremental USN and cache invalidation

Implemented in `usn.rs`, `cache.rs` and `engine.rs`:

1. **Journal state machine** (`journal_check`): `Current`, `ForeignJournal` (journal recreated), `RolledOver` (position older than `FirstUsn`), `Ahead` (position beyond `NextUsn`). Unit-tested for all four.
2. **Validated record parsing**: 8-byte alignment, minimum V2 header, record length within the buffer, V3/V4 skipped without trusting their layout, names decoded only when offset+length fit.
3. **Cancellable reads** with a caller-supplied `AtomicBool` and a reason mask.
4. **Snapshot journal metadata**: cache format v2 stores the journal id and next USN; `save_cache` is still atomic and checksummed.
5. **`stamp_journal` / `cache_state`**: an engine can record the journal position and later report `Fresh`, `Changed { folders }`, `ForeignJournal`, `RolledOver`, `Ahead`, `Unavailable` or `NoCache`.
6. **Live check**: after scanning `C:\Program Files`, `refresh-status` reported `Changed { folders: 2 }` because two folders changed between the scan and the check. That is the intended invalidation behaviour.

**Not implemented yet:** applying a delta to the tree. `Changed` currently means "re-list or rescan"; re-listing only the changed folders and splicing the result into the SoA tree is the next step. This is stated rather than claimed as incremental scanning.

---

## 5. Correctness and regression tests

`cargo test` → **25 passed, 0 failed** (phase 3 had 17). New tests:

- USN: name decoding, record shorter than the header, record longer than the buffer, unaligned record, V3 skipped, journal state machine (rollover/foreign/ahead/current).
- Engine: journal stamp persisted through the cache and checked; immediate cancellation publishes a partial tree.
- Cache: v2 round-trip with journal metadata (existing corruption/truncation tests retained).

Other verification:

- GUI still renders with a v2 cache: `D:\LyfeOS\benchmarks\raw\phase4-prototype.png`.
- CLI refresh-status and USN query against the live temp volume are read-only and non-admin.
- exFAT and fixture accuracy checks from phase 3 still apply; the walker's accounting semantics did not change.

Not covered: live NTFS `$MFT`, journal rollover on a real volume (only the state machine is unit-tested), concurrent changes during a delta read, and a long-running memory soak.

---

## 6. Reuse vs new engine (evidence update)

The phase-3 recommendation stands: `lyfe-storage` is the engine, with RustyFiles as the MIT-attributed design foundation. Phase 4 strengthens the case:

- The audited RustyFiles MFT path still has the correctness gaps listed in phase 3 (no allocated size, per-name hard links, resident-file accounting, attribute-list edge cases).
- The RustyFiles workspace remains a 960-crate GPUI application; building it for a comparison is outside the storage budget.
- The phase-4 engine now matches or beats WizTree's **non-admin** wall time and CPU on the measured dataset, with a much smaller memory footprint, while remaining zero-dependency and testable.
- RustyFiles remains valuable for the streaming MFT design and USN approach; those ideas are already adapted with attribution.

Recommendation: keep `lyfe-storage`, upstream the specific correctness fixes to RustyFiles if maintainers want them, and revisit a RustyFiles-based Explorer UI only after the P0 UI stack is approved.

---

## 7. Remaining blockers

1. **Elevation approval** for live `$MFT` validation and a WizTree MFT-mode comparison. This is the only way to know whether the MFT path beats the now-fast walk.
2. **Cold-cache measurement** needs admin cache-drop or reboot.
3. **Delta application** to the tree is not implemented (USN detection/invalidation is).
4. **HDD/FAT32/network/removable** hardware is still unavailable.
5. **GPUI integration** waits on the P0 shared-UI decision; the engine is UI-agnostic.
6. **Real-volume journal rollover** cannot be forced without fill/drop activity on `C:`; only the state machine is tested.

---

## 8. Source and licence audit

- No new external crates. `cargo tree` is empty beyond the local package.
- RustyFiles MIT notice and licence remain in `apps/storage/NOTICE.md`, `THIRD_PARTY.md` and `LICENSE-RUSTYFILES`.
- No WizTree code, binaries or decompiled material.
- The diff contains only source, tests, PowerShell research scripts and Markdown; no CSV exports, snapshots, executables or private filesystem metadata. Raw benchmark data stays in gitignored `D:\LyfeOS\benchmarks\raw`.
- The private repository clone is gitignored (`/private/`).

---

## 9. Storage consumption

| Item | Start of phase 4 | Final check |
|---|---:|---:|
| `C:` free | 78.91 GB | 78.49 GB |
| `D:` free | 326.48 GB | 307.87 GB |

- **Attributable artifacts:** `D:` ≈ **1.33 GB total** (cargo target 124 MB, benchmarks 1,116 MB, cache 86 MB, private clone 0.2 MB), of which phase 4 added only a few tens of MB. This is under the **2 GB** budget.
- **`C:`:** no new phase-4 artifacts; the existing OSS clones (58.8 MB) and phase-2 target (23.4 MB) remain under the **250 MB** budget.
- The large `D:` free-space drop (≈18.6 GB) is **not attributable** to this work: the measured `D:\LyfeOS` directories account for ~1.33 GB and nothing outside them was created by this task. No unrelated file was investigated or deleted.
- Largest generated directories: `benchmarks` 1,116 MB, `build/cargo-target` 124 MB, `cache` 86 MB.
- Safe cleanup (not done): reproducible raw CSVs, debug build artifacts, regenerable cache snapshots. Research documents and source are not cleanup candidates.
- Retention: the latest release build is kept; the previous commit is the rollback source.

---

## 10. Commit

The phase-4 changes are committed on `feature/storage-engine` and pushed to the private repository only after the diff audit and test run described above. The exact commit is reported in the handback.

No merge to `main`, no OS change.
