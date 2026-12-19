# Phase 5 Report — Integration Readiness and Independent Validation

**Date:** 2026-12-19
**Branch:** `feature/storage-engine` (pushed; not merged)
**Status:** USN delta application, Explorer API and validation complete; performance verification partly blocked by machine contention
**Machine:** Windows 11 Pro 10.0.26300 · Ryzen 5 9600X (6C/12T) · 15.1 GiB RAM · NTFS NVMe `C:` · exFAT USB SSD `D:`

---

## 0. Summary

| Item | Result |
|---|---|
| USN delta application | Implemented: dirty-folder mapping, subtree re-listing, BFS rebuild with collision-free renumbering, global hard-link de-duplication, transactional swap |
| Rename / move / delete / create | Covered by the parent-based dirty set and verified against a fresh scan |
| Hard-link accounting | Physical metric de-duplicated globally; a content change through one name invalidates every name's parent |
| Journal rollover | Explicit state machine (`Current`, `ForeignJournal`, `RolledOver`, `Ahead`); refresh fails closed and keeps the old tree |
| Cache invalidation | Snapshot stores the pre-scan journal position; `CacheState` is scoped to the scanned root |
| Explorer API | `ExplorerStorage`, event channel, cached folder sizes, children, largest files, treemap cells, navigation, date grouping |
| Date grouping | Today / Yesterday / Earlier this week / Last week / Earlier this month / Last month / Older, with locale week start and time-zone offset parameters |
| Tests | **32 passed, 0 failed** (phase 4: 25) |
| Live delta evidence | `Changed { folders: 2 }` → `Applied { dirty_folders: 2, relisted: 2, entries_before: 6, entries_after: 9, elapsed_ms: 32 }`; totals equal a fresh scan (7,344 / 13,400 / 12,896 for logical / allocated / physical) |
| 20k-file synthetic tree | Scan 0.031 s; refresh of 10 changed folders 32 ms (0.19 s including process start and cache load); all three totals equal a fresh scan (85,102 / 168,192 / 168,192) |
| Benchmark verification | **Blocked by unrelated system load** (90% CPU from `victory-amd`). The repeated batch is reported but not used for a speed claim. Peak RAM (~75 MB) is confirmed; speed/CPU were not verifiable in this window |
| MFT benchmark | Read-only elevated plan prepared; **not executed** (requires explicit approval) |
| Storage | `C:` 78.44 → 78.94 GB free; `D:` 307.87 → 307.86 GB. Attributable phase-5 usage ≈ 10 MB on `D:` and 0.5 MB on `C:` |

---

## 1. Inputs and constraints

- Read `AGENTS.md`, `ROADMAP.md`, `docs/RUST_CANDIDATES.md`, `docs/THIRD_PARTY.md` and the phase-4 report before starting. Storage is a P2 app; no P0 UI-stack decision was made.
- Work continued on `feature/storage-engine`; `main` was not touched.
- **No elevation, raw live-volume access, cold-cache manipulation, OS change or security change** was made. MFT work used synthetic in-memory images.
- Storage budget: 2 GB additional on `D:`, 250 MB on `C:`.
- WizTree remains **4.33**; the vendor's **4.35** security update was not installed.

---

## 2. What was implemented

### 2.1 Transactional USN delta

`StorageEngine::refresh_from_journal` (`engine.rs`) and `rebuild_with_subtrees`:

1. **Validate the base.** The journal id/position must be `Current`; a recreated, rolled-over or ahead journal returns `NeedsFullScan`. The snapshot must not be partial, must have the same root, must have directory file ids, and must not contain non-V2 journal records.
2. **Read the journal once.** `usn::changed_entries` returns changed parent folders and changed file references, with 8-byte alignment, length and bounds validation. A malformed record returns `UsnError::Corrupt`; a V3/V4 record sets `non_v2`.
3. **Map references to nodes.** Both sides are masked with the 48-bit NTFS record mask. The scan root's own file id maps to node 0. Every parent of every hard-link name of a changed file is marked dirty.
4. **Repair the dirty set.** A dirty folder whose path no longer exists is replaced by its parent. Only topmost dirty folders are re-listed; nested ones are covered.
5. **Re-list.** Each topmost folder is walked fresh (non-admin, read-only, bounded queue, cancellation). A dirty reparse point is never followed; an unreadable folder aborts to a full scan.
6. **Rebuild.** Breadth-first over the old tree: untouched directory listings are reused; each new subtree is spliced with a fresh contiguous id range for its descendants (the root keeps the id its parent already assigned), so sibling ranges cannot collide. Hard links are de-duplicated globally.
7. **Swap atomically.** The new tree is published only after the whole rebuild. The journal position stored is the one read *before* the walks, so changes during the refresh are caught next time. Cancellation and any error leave the old tree untouched.

### 2.2 Fixes from the independent correctness review

The reviewer found issues that the implementation now addresses:

| Finding | Fix |
|---|---|
| Mask applied to only one side of the FRN comparison | Both parent references and node ids are masked |
| The scan root's file id was 0, so root-level changes could be lost | Root file id is queried at refresh and mapped to id 0 |
| Post-scan `stamp_journal` could permanently skip changes made during the scan | A scan stores the journal position captured **before** the walk |
| Non-V2 or truncated USN records could be silently skipped while advancing | `non_v2` and `Corrupt` force a full-scan fallback |
| Content change through one hard-link name left other names stale | All parents of all names of a changed file are dirtied |
| Walking a dirty reparse point followed its target | Reparse nodes are excluded from re-listing |
| `find`-only trees have no file ids | Refresh refuses them (`directory ids unavailable`) |
| Root mismatch could reconcile against the wrong tree | Root strings are compared case-insensitively; mismatch refuses |
| Journal could roll over during the refresh | Journal is re-checked before the swap; mismatch refuses |

The reviewer also suggested a size threshold and uniqueness assertions; both are noted as follow-ups (§8) rather than claimed as done.

### 2.3 Explorer integration API and date grouping

`explorer.rs` is UI-agnostic (no GPUI, egui or shell types):

- `ExplorerStorage`: cache path per root, load/save, scan, refresh, folder size and summary, children, largest files, treemap cells, `path_of`/`parent_of` navigation.
- `StorageEvent` + `subscribe() -> mpsc::Receiver`: cache loaded, scan started/progress/finished/cancelled/failed, refresh applied.
- `DateGroup` + `date_group()`: the seven Explorer groups, `first_day_of_week` (0 = Sunday) and a UTC-offset parameter so the UI can apply locale/time-zone/DST rules. `DateGroup::ALL` keeps empty groups. Leap-day, month and year boundaries are tested.
- A CLI demo (`storage-cli demo <cache> <path>`) prints a folder summary, the largest children, treemap cells and date-group counts.

The Win32 prototype continues to demonstrate cached folder sizes and treemap navigation; no Explorer redesign was attempted.

### 2.4 Cache and incremental state

- Snapshot v2 stores `(journal id, next USN)`; `scan_path` records the pre-walk position.
- `CacheState` is now computed **only for folders inside the scanned root** (a volume-wide count of 1,006 unrelated changes previously marked a `C:\Program Files` snapshot stale; the scoped result was `Fresh`).
- `refresh-status` and `refresh` are exposed in the CLI.

---

## 3. Validation

### 3.1 Subagents

Three subagents were used: RustyFiles extraction inventory, private-repository integration audit, and GPUI footprint. A fourth and fifth (phase 5) reviewed the delta design and benchmark methodology. Their findings drove the fixes in §2.2 and the corrections in §4.5.

Key audit facts:

- RustyFiles' MFT path never reads allocated size and multiplies hard links; its helper parses MFT data while elevated; its GPUI workspace has 960 unique crates.
- The private repo is docs-only; `RUST_CANDIDATES.md` says to verify RustyFiles' treemap first and avoid duplicates.
- GPUI would need a GitHub fetch of a patched fork; Win32 needs zero crates in this prototype.

### 3.2 Delta correctness

Automated tests:

- **Synthetic rebuild:** old tree renumbered around a spliced subtree; old subtree dropped; no id collisions; parent < child for every node.
- **Live temp tree:** create, delete, rename file, rename dir content, move between folders, hard link, new nested dir; refresh compared against a fresh scan for all three metrics and file count.
- **Foreign journal:** `NeedsFullScan` and the old tree is unchanged.
- **Immediate cancellation:** partial tree published, no panic.

CLI end-to-end on a temp tree:

```
Changed { folders: 2 }
Applied { dirty_folders: 2, relisted: 2, entries_before: 6, entries_after: 9, elapsed_ms: 32 }
```

A fresh scan of the same tree gave exactly the same totals for logical, allocated and physical sizes.

20,000-file synthetic tree (200 folders × 100 files, tiny resident files; created in 35 s and removed afterwards):

```
scan: entries=20200 bytes=80000 elapsed=0.031s
Applied { dirty_folders: 10, relisted: 10, entries_before: 20201, entries_after: 20203, elapsed_ms: 32 }
delta vs fresh: logical 85102 = 85102, allocated 168192 = 168192, physical 168192 = 168192
```

This is the large-tree evidence: the delta re-listed 10 folders and rebuilt 20k nodes in 32 ms.

---

## 4. Benchmarks and verification

### 4.1 Environment

At the time of the verification batch the machine was at **90% CPU** because of an unrelated process (`victory-amd`, a game launcher, 5 GB working set). It was not stopped: never terminate unrelated processes. Under that load every tool was 5–8× slower than in the phase-4 window.

### 4.2 Clean baseline (phase 4, kept as the reference)

`C:\Program Files`, warm cache, CSV to `NUL`, medians of 3:

| Tool | Wall | Peak WS | CPU |
|---|---:|---:|---:|
| WizTree 4.33 non-admin | 2.535 s | 171.4 MB | 7.641 s |
| `lyfe-storage` phase 4 | 1.197 s | 75.6 MB | 4.906 s |

### 4.3 Phase-5 repeat (contended; not a speed claim)

| Tool | Runs (s) | Wall median | Peak WS | CPU median |
|---|---|---:|---:|---:|
| Engine default (8T below-normal), n=5 | 10.73 / 6.88 / 6.79 / 6.65 / 6.99 | 6.88 | 75.3 MB | 7.297 s |
| Engine 8T normal, n=3 | 6.14 / 4.59 / 4.72 | 4.72 | 75.3 MB | 5.469 s |
| WizTree 4.33, n=3 | 15.12 / 19.31 / 15.83 | 15.83 | 169.6 MB | 23.266 s |

The engine stayed at ~75 MB peak across the batch, confirming the RAM result. Wall and CPU are inflated by contention and are **not** used to claim a speedup. Under equal contention the engine remained faster than WizTree in every pair, but the ratios (2.3–3.2×) differ from the clean window (2.1×) and are indicative only.

### 4.4 Foreground responsiveness

The 5 ms timer-overshoot proxy was measured in phase 4:

| Config | Idle p50 | During scan p50 | Delta | p99 |
|---|---:|---:|---:|---:|
| 8T, below-normal | 149 µs | 328 µs | **179 µs** | 1.09 ms |
| 12T, normal | 176 µs | 433 µs | 257 µs | 1.15 ms |

The default 8-worker below-normal configuration delays foreground timers ~30% less than 12 workers at normal priority. This is a scheduler proxy, not a UI frame-time measurement.

### 4.5 Corrections to earlier reports (methodology review)

The phase-4 claims are qualified as follows:

- The WizTree comparison is a **single 3-run session**; WizTree has also measured 1.87 s and 9.39 s warm, so "2.12× faster than WizTree" is indicative, not a precise effect size.
- "1.56× less CPU than WizTree" is not robust across sessions (WizTree CPU ranged 7.5–13.5 s). Say "lower CPU in this session".
- Working-set comparisons across a GUI tool and a console tool are not apples-to-apples; private commit is the fairer number (~153 MB WizTree vs ~76 MB engine in the phase-4 data).
- "Eight workers is the sweet spot" is supported for 8 vs 12 below-normal, but not for 8 vs 12 at normal priority (overlapping ranges, n=2/3).
- Scan-vs-export wall split is solid; its CPU split is within noise.
- The 9.39 s WizTree run has no proven cause (first-run/AV/cache are hypotheses).

These corrections do not change the main conclusion: the buffer-reuse fix produced a large, consistent CPU reduction (19.98 → 4.91 s in the clean window) and the engine is competitive with WizTree in non-admin mode.

---

## 5. Read-only elevated MFT benchmark plan (not executed)

**This plan requires the user's explicit, separate approval. Nothing in phase 5 elevated or opened a raw live volume.**

### Preconditions

- Written approval for raw read-only volume access and an elevated session.
- WizTree version pinned (4.33 installed; installing 4.35 needs separate approval). Engine commit recorded.
- Ideally a spare/test NTFS volume, or a quiet machine with the user present. Backups are not needed for read-only access, but the user should be able to cancel.
- No cache-drop, no Defender changes, no dismount, no writes.

### Procedure

1. Record volume serial, capacity, free space, cluster size and `FSCTL_GET_NTFS_VOLUME_DATA` values.
2. Fingerprint the tree with a non-admin walk (entries, logical, allocated, physical) as a correctness oracle.
3. Warm up once per tool.
4. Run **7 interleaved ABBA replicates** of:
   - WizTree 4.33 `C: /export=NUL /admin=1` (or 4.35 if approved),
   - `lyfe-storage` `scan_ntfs_volume('C', approved=true)` with no CSV export.
5. Measure wall time (process start/exit timestamps), CPU (`GetProcessTimes` after exit), peak working set and peak pagefile, all six I/O counters, and cancellation latency (cancel after 1 s).
6. Compare totals against the non-admin oracle and WizTree; classify differences (hard links, resident files, WOF, sparse/compressed, inaccessible ACLs).
7. Report median, IQR, min/max and every outlier; no speed claim if ranges overlap.

### Acceptance / safety

- Zero writes to the volume; the handle is read-only and shared.
- Any I/O error stops the run and is reported.
- The MFT reader is currently **unverified live**; this plan is as much a correctness test as a benchmark.
- Storage: no large CSV exports (NUL); results CSV under 1 MB.

---

## 6. Tests

`cargo test` → **32 passed, 0 failed**.

Coverage includes: model aggregation and hard-link metrics; MFT parsing (boot sector, fixups, resident/non-resident, extension merge, hard links, damaged records); USN record validation and journal state machine; cache round-trip/corruption; engine scan, cancellation, cache queries, journal stamping; treemap properties; Explorer API navigation and date grouping; synthetic subtree rebuild and live delta application.

Not covered: live elevated MFT, real journal rollover, a 5M-entry soak, ADS accounting.

---

## 7. Storage consumption

| Item | Start of phase 5 | Final |
|---|---:|---:|
| `C:` free | 78.44 GB | 78.94 GB |
| `D:` free | 307.87 GB | 307.86 GB |

- Attributable phase-5 usage: **≈10 MB on `D:`** (cargo target +6 MB, cache snapshots +3 MB, branch clone +0.1 MB) and **0.5 MB on `C:`** (a copy of the CLI executable for a fair NVMe benchmark). Both are far below the 2 GB / 250 MB limits.
- The raw free-space changes include unrelated system activity and are not attributable.
- Largest project directories: `benchmarks` 1,116 MB, `build/cargo-target` 130 MB, `cache` 89 MB, private clone 0.3 MB.
- Safe cleanup candidates (not deleted): reproducible raw CSVs, debug build artifacts, regenerable cache snapshots. Research documents and source are not cleanup candidates.
- **18.6 GB `D:` decrease investigation:** the project directories total ~1.33 GB and did not grow by anything near 18.6 GB. The decrease is therefore outside the project. Per the instruction, unrelated personal files were not inspected, and nothing was deleted.

---

## 8. Remaining blockers

1. Elevated live-`$MFT` validation and a WizTree MFT-mode comparison (approval required).
2. A quiet machine for benchmark verification; the current 90% load invalidates speed comparisons.
3. Cold-cache measurement (admin cache-drop or reboot).
4. Delta application is implemented for walk-built trees; MFT-sourced trees need a source flag before they can be refreshed.
5. Real journal rollover cannot be forced without filling/dropping the journal; only the state machine is tested.
6. ADS accounting, V3/V4 USN, and HDD/FAT32/network hardware remain out of scope.
7. The P0 shared-UI stack is still undecided; the Explorer API is intentionally UI-agnostic.

---

## 9. Commit

Committed on `feature/storage-engine` and pushed to the private repository after the diff audit and test run. No merge to `main`. The exact commit is in the handback.

---

*Stopping for review. No OS change, no elevation, no raw live-volume access.*
