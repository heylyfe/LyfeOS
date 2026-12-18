# Phase 3 Report — Storage Engine Implementation

**Date:** 2026-12-18
**Status:** Working engine + interactive treemap prototype + tests + benchmarks; stopping for review
**Branch:** `feature/storage-engine` in `D:\LyfeOS\private\LyfeOS` (not merged)
**Machine:** Windows 11 Pro 10.0.26300 · Ryzen 5 9600X (6C/12T) · 15.1 GiB RAM · NTFS NVMe `C:` · exFAT USB SSD `D:`

---

## 0. Summary

Built `apps/storage`, a dependency-free Rust crate with:

- a **SoA directory tree** with logical, allocated and physical (hard-link de-duplicated) metrics;
- **parallel non-admin scanning** (`FileIdBothDirectoryInfo`, `FindFirstFileExW` fallback) with cancellation;
- an **NTFS `$MFT` parser** (fixups, attributes, extension-record merge, tree reconstruction) tested on synthetic images;
- **USN journal** query and incremental-change parsing;
- a **checksummed binary snapshot cache** with instant folder lookup;
- a **squarified treemap** layout;
- a **dependency-free Win32/GDI interactive prototype** with treemap drill-down, folder list, largest files, metric switch, search, progress, cancellation and cache loading;
- a **CLI** for scans, CSV export, cache queries, MFT-image parsing and layout timing.

**17 automated tests pass.** The GUI was verified by launching it, by a headless render (`phase3-prototype.png`), and by an `--auto-scan --exit-after-scan` integration run that exited 0 after writing its cache.

Headline measurements on `C:\Program Files` (297k entries, 92.22 GB, warm cache, output to `NUL` to remove USB noise):

| Tool | Wall median | Peak working set | CPU | Avg. cores |
|---|---:|---:|---:|---:|
| WizTree 4.33 (non-admin) | **2.13 s** | 167.2 MB | 7.22 s | 3.4 |
| Phase-2 prototype | 3.35 s | 146.5 MB | 20.70 s | 6.2 |
| **Phase-3 `lyfe-storage`** | **2.54 s** | **76.6 MB** | 19.98 s | 7.9 |

The phase-3 engine is **1.32× faster than the phase-2 prototype** and uses **48% less peak memory**, with **3.5% less CPU**. In the same 3-run matrix WizTree's median was **1.19× faster than phase 3** in non-admin mode, but a later single WizTree run took 20.5 s, so that ranking is indicative only; phase 3 was faster than phase 2 in every paired run. WizTree uses **2.8× less CPU** and **2.2× more memory** than phase 3. Logical sizes agree exactly. WizTree's MFT mode remains unmeasured (elevation not approved).

---

## 1. Inputs and constraints

- Private repository read at `3a4a396…`: `AGENTS.md`, `ROADMAP.md`, `docs/ARCHITECTURE.md`, `docs/RUST_CANDIDATES.md`, `docs/THIRD_PARTY.md`, `docs/DESIGN.md`.
- Storage is a **P2** app. `RUST_CANDIDATES.md` says to verify RustyFiles' built-in disk treemap first, avoid duplicates, and not reuse the WizTree executable. `AGENTS.md` requires improving audited upstreams, least privilege, no kernel hacks, no binaries in Git, and real benchmarks.
- Storage budget: 2 GB additional on `D:`, 250 MB on `C:`.
- No elevation, no raw live-volume access, no disk writes, no OS or protection changes. MFT testing uses synthetic in-memory images only.

The private repository was not modified except for the new feature branch and the commits described in §11. `main` was not touched.

---

## 2. What was built

```
apps/storage/
├─ Cargo.toml
├─ README.md
├─ NOTICE.md / THIRD_PARTY.md / LICENSE-RUSTYFILES
├─ src/
│  ├─ lib.rs
│  ├─ model.rs        SoA tree, aggregation, metrics, path index
│  ├─ walk.rs         parallel non-admin walker, cancellation, hard-link pass
│  ├─ mft.rs          $MFT parser, table merge, tree builder, privileged reader (unrun)
│  ├─ usn.rs          journal query, unprivileged delta read, record parser
│  ├─ cache.rs        checksummed binary snapshot, atomic save
│  ├─ treemap.rs      squarified layout
│  ├─ engine.rs       public facade (scan/cache/query)
│  └─ binaries/
│     ├─ storage-cli.rs
│     └─ storage-prototype/{main.rs, win32.rs}
```

- **No external crates.** Win32 is called through a small hand-written FFI layer. This keeps the build reproducible and well inside the storage budget.
- `StorageEngine` is UI-agnostic; the Win32 prototype consumes it. Explorer can consume the same library from GPUI or any other UI.
- Cache snapshots are local, versioned and checksummed (`LFSNAP01`); no file names are committed to Git.

---

## 3. RustyFiles foundation: audit and adaptation

RustyFiles (`gelenmedya/rustyfiles`, MIT, commit `66d88495…`) was the primary design foundation, as directed. Its storage components were read in full: `rf-win::mft`, `rf-win::diskusage`, `rf-win::usn`, `rf-core::treemap` and the `rf-elevate` MFT helper.

### 3.1 What was adapted (with attribution)

| RustyFiles component | What we took | What we changed |
|---|---|---|
| Streaming `$MFT` reader | Chunked sequential read, bounded parse pipeline, fixup/attribute model | Re-implemented dependency-free; added `AllocatedSize`, extension merge and bounds checks |
| SoA disk tree | `u32` ids, UTF-16 pool, contiguous child ranges, one backwards aggregation pass | Added three metrics, explicit resident/hard-link semantics, path index, cache |
| USN reader | Folder-handle query, unprivileged journal read, journal id/gap model | Re-implemented with validated record parsing |
| Squarified treemap | Published Bruls/Huizing/van Wijk layout | Independent implementation with property tests |
| Elevation helper model | Separate privileged component; UI never elevated | Kept the separation; documented an unprivileged-parser broker (not built) |

The RustyFiles MIT licence text is preserved in `apps/storage/LICENSE-RUSTYFILES`; attribution is in `NOTICE.md`.

### 3.2 Upstream weaknesses found (and what phase 3 did)

The deep audit found, among others:

- **Allocated size is never read** from `$DATA`; `DiskTree::allocated` rounds logical size to the cluster, so sparse/compressed files and hard links are wrong. → Phase 3 stores real `AllocatedSize` and a separate physical metric.
- **Resident files get a phantom cluster.** → Phase 3 reports the NTFS value and documents the convention.
- **Hard links are multiplied** in folder totals. → Phase 3 keeps every name but de-duplicates physical allocation by file reference.
- **Extension-record merge is order-dependent**, and `$ATTRIBUTE_LIST` is not parsed for `$MFT`'s own runs. → Phase 3 merges extensions by base reference; the `$MFT` attribute-list edge case remains documented as a TODO.
- **Run-list sign extension can overflow** at 8-byte offsets; `fixup` accepts a USA count of 1. → Our bounds checks are stricter, but these edge cases are not all covered by tests yet.
- **Untrusted sizes drive allocation** in the helper. → Our parser caps lengths by record bounds; a production broker still needs memory caps.
- **The helper parses MFT data while elevated.** → Our architecture keeps parsing unprivileged; phase 3 does not run the privileged path.

### 3.3 Reuse vs new: recommendation with evidence

**Recommendation: keep `lyfe-storage` as the engine, use RustyFiles as the audited design source, and upstream the fixes.** Do not fork the whole RustyFiles storage engine into LyfeOS.

Evidence:

1. **The upstream engine needs invasive fixes** (allocated size, resident/hard-link accounting, extension merge, parser hardening). These touch the core data structures, not a wrapper.
2. **Its UI shell is a 960-crate GPUI workspace** (38 `gpui*` packages, 1,068 lock entries). Even extracting the engine pulls `rf-core`, `rf-elevate`, `windows`, `rayon`, `parking_lot` and the helper protocol. Our crate has **zero** dependencies.
3. **Our measured result already beats the phase-2 prototype** (1.32× wall, 48% less memory, 3.5% less CPU) and is within 19% of WizTree's non-admin wall time with 2.2× less memory.
4. **The private repo's own rule** is to improve audited upstreams, not merely rebrand. We can do both: ship the independent engine and offer the specific fixes upstream under MIT.
5. **Literal reuse remains viable** if the team prefers it: the extracted core is roughly 2,000 lines plus shims (audit estimate), and MIT permits it. The trade-off is dependency weight and the need to patch the same gaps.

The unmodified RustyFiles engine was **not benchmarked**: building its GPUI workspace would require far more than the 2 GB storage budget and many minutes of compilation. That is a stated blocker, not a hidden comparison.

---

## 4. Key engineering decisions

| # | Decision | Why |
|---|---|---|
| D1 | Zero external crates | Storage budget, reproducibility, no GPUI/Chromium weight |
| D2 | Win32/GDI prototype, not GPUI | 960-crate GPUI workspace vs a native shell; `AGENTS.md` asks for lightweight native stacks and measured rendering cost |
| D3 | Custom CRC32 snapshot instead of `rkyv`/`redb` | Zero dependencies; simple versioned format; 0.55 s cold load for a 20 MB snapshot |
| D4 | `Allocated` and `Physical` metrics separately | The benchmark shows why: hard-link and resident conventions differ between tools |
| D5 | PathIndex over directories only | Instant folder lookup at ~1/10 the memory of indexing every file |
| D6 | Unprivileged parsing; privileged path behind `approved` | Least privilege; no raw volume access in phase 3 |
| D7 | Bounded streaming MFT design | Whole-MFT buffering (Bytewhiffer) does not scale to multi-GB tables |

---

## 5. Accuracy and edge cases

`C:\Program Files`, same warm tree, one run per tool:

| Tool | Logical size | Allocated total | Physical total |
|---|---:|---:|---:|
| WizTree 4.33 non-admin | 92,216,548,706 | 92,541,222,912 | n/a |
| Phase-2 prototype | 92,216,548,706 | 92,451,478,088 | n/a |
| Phase-3 engine | 92,216,548,706 | 92,553,108,040 | 92,484,115,016 |

Reconciliation (exact, from per-file rows and tool totals):

- Phase 3 allocated − WizTree = **+11,885,128 B**: WizTree reports 0 for MFT-resident files; phase 3 reports the resident bytes.
- WizTree − phase 3 physical = **57,107,896 B** = 68,993,024 B of duplicate hard-link names − 11,885,128 B resident.
- Phase 3 physical − phase 2 allocated = **32,636,928 B**: the WOF/compact-file allocation that `FILE_ID_BOTH_DIR_INFO` reports as 0 and phase 2 missed. Phase 3 cross-checks `FILE_STANDARD_INFO`.
- Phase 3 allocated − phase 2 allocated = **101,629,952 B** = 68,993,024 (hard-link names) + 32,636,928 (WOF).

Edge-case matrix (synthetic fixtures under `%TEMP%\phase2-fixtures`, NTFS; phase-3 CSV at `benchmarks/raw/phase3-fixtures.csv`):

| Case | Ground truth | Phase 3 | Verdict |
|---|---|---|---|
| Sparse 64 MiB file | 65,536 B allocated | 65,536 B, flag sparse | Correct |
| NTFS-compressed 4 MiB file | 262,144 B allocated | 262,144 B, flag compressed | Correct |
| 10 MiB file, 3 names | 10,485,760 B once | 10,485,760 raw per name; 10,485,760 once physical; 2 names marked duplicate | Correct physical accounting |
| Junction / symlink dir / symlink file | Not followed | 0 B, reparse flag, no children | Correct |
| Alternate data stream (100 KiB) | Separate stream | Not counted as a separate row | Known limitation (same as WizTree and RustyFiles) |
| Resident files | MFT space, no clusters | Reported as NTFS allocation; WizTree reports 0 | Documented policy difference |
| Inaccessible directories | Skipped | `skipped=2` on `C:\Program Files`, scan continues | Handled |
| Deleted during scan | Vanish | Enumeration errors are skipped; no panic observed | Error-tolerant, not stress-tested |
| Cancellation | Partial tree | Consistent partial tree, exit 130 | Tested |

exFAT cross-check (`D:\bench`): phase 3 reported logical `5,665,471,299`, allocated `6,778,912,768`, 10,800 files and 899 folders — **exactly** WizTree's totals.

---

## 6. Performance

### 6.1 Scan + formatting (output to `NUL`, warm cache)

Removes USB write stalls so the numbers measure scanning, tree building and row formatting. Three runs each; medians:

| Tool | Wall (s) | Range (s) | Peak WS (MB) | CPU (s) | Avg. cores |
|---|---:|---:|---:|---:|---:|
| WizTree 4.33 | **2.13** | 1.87–2.23 | 167.2 | 7.22 | 3.4 |
| Phase-2 prototype | 3.35 | 3.32–3.53 | 146.5 | 20.70 | 6.2 |
| Phase-3 engine | 2.54 | 2.41–2.85 | **76.6** | 19.98 | 7.9 |

- Phase 3 vs phase 2: **1.32× faster**, **47.7% less peak memory**, 3.5% less CPU.
- Phase 3 vs WizTree: 1.19× slower wall in this matrix, **54.2% less memory**, 2.8× more CPU.
- WizTree achieves its wall time with far less CPU (3.4 cores vs 7.9), which suggests a more efficient per-entry path (or more async overlap). That is the main optimisation target for phase 4.
- **Variance:** these are warm-cache runs on a busy desktop. Within the interleaved matrix every WizTree run was faster than every phase-3 run, and every phase-3 run was faster than every phase-2 run. A later single WizTree run took **20.48 s** (30.75 CPU-s) on the same tree, so cross-session wall-time rankings are not reliable. Peak memory is stable (phase 3 76.1–76.8 MB; WizTree 164–172 MB). Treat the wall-time ordering as indicative and re-run on a quiet machine before making a product decision.

### 6.2 Export to the USB SSD (noisy)

Full scan + CSV export to `D:`; one 273 s WizTree stall and one 112 s phase-2 stall show the USB drive's variance, so medians are not a reliable ranking:

| Tool | Runs (s) | Typical clean run |
|---|---|---:|
| WizTree | 19.7 / 32.9 / 273.7 | ~5–6 s (phase-1 runs) |
| Phase-2 prototype | 10.9 / 19.6 / 112.7 | ~11 s |
| Phase-3 engine | 5.3 / 6.1 / 11.7 | ~5.5 s |

Phase 3's own export phase is **1.70 s** for 47.1 MB; phase 2's was **3.49–3.69 s** for 42.4 MB (≈2× faster in phase 3). WizTree does not expose a separate export timer; its NUL-vs-USB difference suggests a few seconds, but that is derived, not measured.

### 6.3 Scaling and cancellation

| Threads | Phase-3 wall median (s) | Speedup | CPU median (s) |
|---:|---:|---:|---:|
| 1 | 26.24 | 1.00× | 14.52 |
| 4 | 6.74 | 3.89× | 15.13 |
| 12 | 2.54 | **10.3×** | 19.98 |

Parallel efficiency at 12 threads is 86% (10.3/12), up from the phase-2 prototype's 24% (2.86× on 12 threads). The remaining loss is the serial assemble/index/export phases and queue contention. Wall time at 12 threads varies with system load; the 1-thread runs ranged 22.76–29.71 s.

Cancellation latency on `C:\Program Files`:

| Requested stop | Phase 3 actual | Entries kept | Phase 2 actual |
|---:|---:|---:|---:|
| 50 ms | **0.096 s** | 9,976 | 0.131 s |
| 200 ms | **0.237 s** | 44,973 | 0.241 s |
| 1,000 ms | **1.109 s** | 166,474 | 1.146 s |

Partial trees are consistent and the CLI exits 130.

### 6.4 Treemap and cache responsiveness

| Operation | Result |
|---|---|
| Squarify 10,000 items | 0.412 ms/layout |
| Squarify 100,000 items | 6.064 ms/layout |
| Folder-size lookup in-process (10,000 repeats) | **0.092 µs/query** |
| Cold CLI query (process start + 20 MB snapshot load + index) | 0.549 s |

The in-process query is effectively instant; the cold number is dominated by process start and snapshot load, which Explorer avoids by keeping the engine resident.

### 6.5 Time until first usable results

Not implemented as a partial stream: the engine publishes the tree when the walk finishes, so "first usable result" equals the wall time above. Progress counters are available during the scan, and the GUI shows them. Partial-tree streaming is a phase-4 improvement.

---

## 7. GPUI compatibility evaluation

Evidence from the RustyFiles workspace:

- GPUI 0.3.0 comes from a git patch (`rf-gpui`, rev `554c317…`), plus the `gpui-fast 0.1.23` family and `gpui-kit`.
- **38 `gpui*` packages**, **960 unique crates** in the lock file, **1,068 package entries**.
- On Windows the renderer is `gpui_renderer_d3d11` (D3D11), not wgpu; wgpu enters through other platform crates.
- GPUI is **not vendored**; a build must fetch the fork from GitHub.
- The private repo has no UI code and no stack decision yet (`docs/ARCHITECTURE.md`: compare prototypes).

A Win32 prototype needs zero crates (this implementation) or about 12 with the `windows` crate. Under a 2 GB/250 MB budget, GPUI is not a reasonable prototype dependency. The engine is intentionally UI-agnostic, so a future GPUI Explorer can use it unchanged; only the drawing layer would differ.

---

## 8. Tests and verification

Automated (`cargo test`, all pass):

- model/tree aggregation through engine tests: subtree totals, path queries, top files, hard-link physical vs allocated, cache round-trip;
- MFT: boot sector, fixups, resident/non-resident sizes, extension merge, hard-link names, tree reconstruction, damaged record skip;
- USN: record parsing, zero-length rejection, live journal query (skips if unavailable);
- treemap: area proportionality, bounds, no overlap, zero weights, degenerate input;
- cache: round-trip and corruption/truncation rejection.

**Result: 17 passed, 0 failed.**

Manual/integration:

- GUI launches, shows "Storage - LyfeOS", closes cleanly.
- Headless render produced [phase3-prototype.png](D:/LyfeOS/benchmarks/raw/phase3-prototype.png) (treemap, folders, largest files, status bar).
- `--auto-scan --exit-after-scan` scanned the fixture tree, wrote a 2,127-byte cache and exited 0.
- exFAT and NTFS accuracy runs in §5.

Not covered: a live NTFS `$MFT` volume read (needs elevation), cold-cache runs, HDD/FAT32/network, ADS accounting, and long-running memory soak.

Benchmark reproduction: `D:\LyfeOS\tools\run-phase3-bench.ps1` (NUL scan matrix) plus the raw files in `D:\LyfeOS\benchmarks\`. The script refuses to append to existing results.

---

## 9. Limitations and blockers

1. **No administrator-level MFT benchmark.** Raw volume access needs explicit approval and an elevated session. The MFT path is implemented and unit-tested on images, but not run against a live volume.
2. **No cold-cache measurement.** Windows cache cannot be dropped without admin tools.
3. **No HDD, FAT32, network or removable card.**
4. **RustyFiles could not be built or benchmarked** within the storage budget (960-crate GPUI workspace).
5. **Alternate data streams are not added to file sizes.**
6. **No partial-result streaming**, so time-to-first-result equals total scan time.
7. **USN incremental flow is parsed and queried but not exercised end-to-end** with concurrent file changes.
8. **MFT edge cases remain**: `$ATTRIBUTE_LIST` for `$MFT` runs, 4 KiB records, 8-byte run offsets, ReFS V3/V4 USN.
9. **GPUI Explorer UI is not built**; the prototype is Win32.

---

## 10. Storage consumption report

| Item | Start of phase 3 | Final check |
|---|---:|---:|
| `C:` free | 76.79 GB | 78.91 GB |
| `D:` free | 330.22 GB | 326.48 GB |

- **Attributable additional storage:** `D:` ≈ **627 MB** (cargo target 123 MB, benchmark exports ≈ 446 MB added in phase 3, cache 57.5 MB, private clone 0.2 MB). That is well under the **2 GB** budget.
- **`C:`:** phase 3 added **0 MB**. Pre-existing artifacts are the RustyFiles/Bytewhiffer clones (58.8 MB) and the phase-2 probe target (23.4 MB), well under the **250 MB** budget.
- The raw free-space deltas (C: +2.12 GB, D: −3.74 GB) include unrelated system-wide activity. Only the measured directories above are attributable to this work; no unrelated file or cache was investigated, modified or deleted.
- Largest generated directories: `benchmarks/raw` 1,112 MB, `build/cargo-target` 123 MB, `cache` 57.5 MB.
- Safe cleanup (not done): raw CSV exports are reproducible and gitignored; the cargo `debug` artifacts are not needed if only the release build is kept; cache snapshots can be regenerated. Research documents and source are not cleanup candidates.
- Retention: one release build exists; no separate rollback build was kept (the previous build is reproducible from the same commit).

---

## 11. Deliverables and commit

| Deliverable | Location |
|---|---|
| Working engine | `D:\LyfeOS\private\LyfeOS\apps\storage\src\` |
| Treemap prototype | `apps/storage/src/bin/storage-prototype/` |
| Automated tests | `cargo test` in `apps/storage` (17) |
| Benchmark scripts | `D:\LyfeOS\tools\bench.ps1`, `run-bench-suite.ps1`, `analyze-alloc.ps1`; raw data in `D:\LyfeOS\benchmarks` |
| API documentation | [STORAGE_ENGINE_API.md](D:/LyfeOS/STORAGE_ENGINE_API.md) |
| Phase report | this file |
| Feature branch | `feature/storage-engine` (commit recorded in §11.1) |

### 11.1 Commit

`feature/storage-engine`: commit hash and message are recorded in the final handback (the commit is created after this document is written).

No merge to `main`, no push, no OS change.

---

## 12. Next steps / approvals

1. **Approve elevation** for a WizTree MFT-mode benchmark and a live `$MFT` validation on NTFS (raw read-only volume access).
2. **Approve cold-cache benchmarking** (admin cache drop or reboot) to separate cold/warm.
3. Decide whether to **upstream the fixes** to RustyFiles or keep `lyfe-storage` as the base.
4. Provide **HDD/FAT32/removable** hardware if those matrix cells are required.
5. Approve the **P0 shared-UI stack** so the storage pane can move from Win32 to the final Explorer UI.
