# Explorer P0/P1 Report

**Date:** 2026-12-19
**Branch:** `feature/explorer-p0p1`, stacked on `feature/storage-engine` (`95e6d49`); not merged into `main`
**Status:** Working standalone prototype; three design concepts presented; **stopping for design review before choosing the final UI stack**
**Design:** cobalt/sky/paper/lilac/ink, solid surfaces, no blur or continuous rendering, rare ASCII cat

---

## 0. Summary

- Audited the two Explorer upstreams named in the roadmap: **RustyFiles** (MIT, GPUI) and **Arke** (AGPL-3.0, GPUI). No Arke code can be imported without a licensing decision; no RustyFiles UI code was imported either.
- Prototyped a **dependency-free Win32/GDI Explorer** and measured its idle/minimized footprint. GPUI, egui and Slint were **not built** under the 2 GB/250 MB storage budget; they are marked unmeasured rather than given invented numbers.
- Implemented a standalone prototype with **tabs, dual panes, navigation, date grouping, cached folder sizes, list/treemap modes, text preview and safe file operations** (new folder, Recycle Bin delete, copy/move between panes).
- Integrated the `lyfe-storage` engine through its `ExplorerStorage` API and documented an **optional administrator storage mode** with UAC, account authorization and ACL-filtered output. It was not implemented or elevated.
- Presented **three distinct Explorer design concepts** in §4. No final stack was selected.
- 3 Explorer unit tests pass; the storage dependency has 43 tests. Two rendered screenshots and a launch/close check were produced.
- No OS shell replacement, registry change, service or elevation.

---

## 1. Inputs and constraints

Read at the start of the phase: `AGENTS.md`, `ROADMAP.md` (Explorer is P1; Storage P2), `docs/DESIGN.md` (three Explorer concepts before approval), `docs/ARCHITECTURE.md` (compare native C#/WinUI/WPF/Rust prototypes), `docs/RUST_CANDIDATES.md` (RustyFiles first, Arke AGPL, no WizTree reuse), and the storage handoff documents.

- Ordinary UI is **non-elevated**.
- No live elevated test, raw volume access, cold-cache manipulation, OS/security change or full Explorer redesign.
- Deployment is standalone and reversible: run from the build output; no registry writes or shell replacement.
- Storage: 2 GB additional on `D:`, 250 MB on `C:`.

---

## 2. Upstream audit

| Upstream | Licence | UI | Footprint evidence | Verdict |
|---|---|---|---|---|
| **RustyFiles** `gelenmedya/rustyfiles` @ `66d88495…` | **MIT** | GPUI 0.3 from a git patch | 960 unique crates, 38 `gpui*` packages, D3D11 renderer on Windows | Design ideas reusable with notice; UI shell impractical under budget |
| **Arke** `Koimsurai/Arke` @ main, audited via GitHub API/README | **AGPL-3.0** | GPUI | Rust + GPUI, 18.6k stars, ~26.9 MB repo | **Do not import**: AGPL obligations need an explicit architectural/licensing decision; GPUI also exceeds the storage budget |

- Arke is a mature, feature-rich Explorer (tabs, split view, Quick Look, search index, file-operation engine, 18.6k stars). Its README explicitly notes AGPL obligations apply when distributing a modified version or offering it over a network.
- RustyFiles' MIT licence is compatible with reuse if notices are preserved, but its GPUI stack is the same 960-crate workspace audited in phase 3.
- The private repo has no `LICENSE` file, so the project's own distribution model is unresolved. That decision is a prerequisite for AGPL code.
- **No upstream Explorer code was copied.** The prototype is independent.

---

## 3. UI candidates and measured resource use

| Candidate | Built? | Why | Idle WS | Minimized WS | GPU path |
|---|---|---:|---|---:|---:|---|
| **Win32/GDI (this prototype)** | **Yes** | 0 crates, native, measurable | **76.5 MB** (74.5 MB after 5 s warm-up) | **72.9 MB** | GDI software; no GPU device |
| GPUI (RustyFiles/Arke) | No | 960-crate workspace would exceed the storage budget and needs a git fetch | not measured | not measured | D3D11 on Windows |
| egui/eframe | No | Heavy graphics/windowing dependencies; budget and time | not measured | not measured | wgpu/glow |
| Slint | No | Medium dependency tree; budget and time | not measured | not measured | native renderer |

Measured with `tools/measure-idle.ps1` (8 s samples, hidden counter overhead excluded from the app's CPU):

| State | Working set (median) | Private bytes | CPU over 8 s | CPU % of machine |
|---|---:|---:|---:|---:|
| Idle | 76.5 MB | 64.8 MB | 0.438 s | 0.46% |
| Idle (5 s warm-up) | 74.5 MB | 64.7 MB | 0.266 s | 0.28% |
| Minimized | 72.9 MB | 64.6 MB | 0.328 s | 0.34% |

- The app renders only on demand: no timers, animations or continuous paint loop. Minimizing trims the working set slightly.
- Per-process GPU counters were unavailable in this session. GDI creates no GPU device, so GPU work is zero by construction; no counter number is claimed.
- **The GPUI/egui/Slint rows are unmeasured.** Building them is a separate budget decision.

---

## 4. Three Explorer design concepts (for review)

### Concept A — Paper Ledger (calm single pane)

```
┌ Tabs ─────────────────────────────────────────────┐
│ C:\Users\Nathan\Downloads   +                     │
├───────────────────────────────────────────────────┤
│ < > ^  address                              Go    │
│ Today (12)                                        │
│   report.pdf                 2.1 MB  10:41        │
│   screenshot.png            840 KB  09:12        │
│ Yesterday (4)                                     │
│ ...                                               │
├───────────────────────────────────────────────────┤
│ Preview / details rail            │ Storage: 71%   │
└───────────────────────────────────────────────────┘
```

- One pane, grouped list, optional detail rail, small storage strip.
- Strengths: closest to Explorer habits; lowest implementation risk; excellent for small screens and accessibility.
- Weaknesses: weakest for compare/move workflows and storage analysis.

### Concept B — Dual Pane Studio (prototyped)

```
┌ Tabs ─────────────────────────────────────────────┐
│ C:\Program Files   C:\      +                      │
├───────────────────────────────────────────────────┤
│ < > ^ address         Go  Treemap Single Preview  │
├───────────────────────┬───────────────────────────┤
│ Left: grouped list    │ Right: grouped list       │
│ Today (1)             │ Today (5)                 │
│  NordVPN\   727 MB    │  Program Files\  86 GB    │
│ ...                   │ ...                       │
├───────────────────────┴───────────────────────────┤
│ Preview: selected item          Status bar         │
└───────────────────────────────────────────────────┘
```

- What was built: tabs, dual panes, active-pane model, preview rail, treemap toggle.
- Strengths: copy/move, comparison, storage drill-down, future dual-pane sync.
- Weaknesses: denser; needs careful keyboard and small-window design.

### Concept C — Storage Canvas (treemap first)

```
┌ Tabs ─────────────────────────────────────────────┐
│ Storage: C:\Program Files  +                      │
├───────────────────────────────────────────────────┤
│ breadcrumb: C:\ > Program Files > Epic Games      │
│ ┌───────────────────────────────┬───────────────┐ │
│ │                               │ Folders       │ │
│ │        interactive            │  Epic  62.7G  │ │
│ │          treemap              │  VS     7.1G  │ │
│ │                               │  Office 4.3G  │ │
│ │                               ├───────────────┤ │
│ │                               │ Date groups   │ │
│ │                               │  Today        │ │
│ └───────────────────────────────┴───────────────┘ │
└───────────────────────────────────────────────────┘
```

- Treemap as the primary surface, with a folder/date side list and a details drawer.
- Strengths: best storage-analysis identity; strong for large folders; distinct from Explorer.
- Weaknesses: weaker for routine file management; needs a list fallback; accessibility of tiny cells.

**No concept is selected.** The prototype intentionally implements Concept B so all three can be reviewed against something real.

---

## 5. Implemented prototype

`apps/explorer` (`lyfe-explorer`, zero external crates except the local storage engine):

- **Tabs:** new tab (`+`, Ctrl+T), close (Ctrl+W), switch by click.
- **Dual panes:** side-by-side with an active pane highlighted; single/dual toggle. Each pane has its own path, history and selection.
- **Navigation:** address bar with Go, Up, Back/Forward, double-click a folder, Enter.
- **Date grouping:** Today, Yesterday, Earlier this week, Last week, Earlier this month, Last month, Older; group headers are collapsible. The storage engine's pure `date_group` helper is used with local FILETIME conversion, so Windows' time zone and DST rules apply.
- **Cached folder sizes:** loads a `lyfe-storage` snapshot (`D:\LyfeOS\cache\explorer-demo.snap`) and shows on-disk sizes instantly for folders inside it; `-` elsewhere.
- **Treemap mode:** squarified layout of the current folder, click to select, double-click to descend.
- **Preview:** text preview (first 32 KiB), binary detection, folder summary; a rare ASCII cat when nothing is selected.
- **Safe file operations:** New folder, Delete to Recycle Bin (confirmation, `FOF_ALLOWUNDO`), Copy/Move to the other pane (confirmation). No permanent delete, no overwrite without the shell's own prompt.
- **Status bar:** path, item count, cached-size state, message, view mode and active pane.
- **Keyboard:** Ctrl+T/W, Tab (switch pane), Backspace (up), Alt+Left/Right, F3 preview, F4 view, F5 copy, F6 move, F7 new folder, Delete, arrows, Enter.

Screenshots (rendered headlessly through `WM_PRINTCLIENT`/a DIB):

- `D:\LyfeOS\benchmarks\raw\phase-explorer.png` (details, dual pane, date groups, cached sizes)
- `D:\LyfeOS\benchmarks\raw\phase-explorer-treemap.png` (treemap mode)

The window was also launched interactively and closed cleanly (title `Explorer - LyfeOS`).

---

## 6. Storage-engine integration

- `apps/explorer/Cargo.toml` depends on `lyfe-storage = { path = "../storage" }` (the phase 6 engine on the stacked branch).
- Cached folder sizes: `ExplorerStorage::folder_size(path, Metric::Physical)`.
- Treemap: `lyfe_storage::treemap::squarify`.
- Date grouping: `lyfe_storage::explorer::date_group`.
- Snapshots: `StorageEngine::load_cache` wrapped by `ExplorerStorage::from_engine`.
- No storage code was merged into `main`; the Explorer branch is stacked on the storage branch.

---

## 7. Optional administrator storage mode (design only)

**Not implemented, not tested, not elevated.**

Goal: let a user explicitly request a fast NTFS `$MFT` scan without making ordinary Explorer elevated or exposing other users' files.

1. **Trigger:** a clearly labelled "Scan this drive as administrator" action. Ordinary browsing never elevates.
2. **UAC:** a separate small helper executable requests elevation through the standard Windows consent prompt. The main Explorer process stays medium-integrity. No auto-elevation, no scheduled task, no service.
3. **Scope:** one fixed local NTFS volume/folder per request, passed as a single validated argument. The helper exits after the scan; no persistent elevated process.
4. **Account authorization:** the helper verifies the connecting client SID against its own user; only the interactive owner can request a scan. The named pipe is user-only ACL, first instance, bounded messages.
5. **ACL handling / privacy:** raw MFT metadata includes other users' file names. The helper must evaluate each folder's ACL as the invoking user (impersonation for checks only) and **drop records the user cannot list** before sending anything. It must not open or read file contents, and must never expose another user's names or data. RustyFiles' `listable_folders` approach is the prior art.
6. **Data path:** helper → bounded shared memory/pipe → unprivileged parser, or a hardened parser in the helper with strict caps. The design preference is to parse unprivileged.
7. **Writes:** none. Read-only volume handle, no dismount, no cache drop, no Defender changes.
8. **Logging:** no file names in logs; counts and errors only.
9. **Consent and reversibility:** per-scan consent; the helper leaves no service, task or registry entry. Closing Explorer terminates the helper.

Residual risk to review: raw MFT access is inherently broader than a directory walk; ACL filtering is the privacy boundary and needs its own security review and tests before any implementation. **No live elevated test until the exact scope is separately confirmed.**

---

## 8. Tests and verification

- **Explorer:** 3 unit tests (`groups_are_contiguous_and_counted`, `pane_split_honours_dual_and_preview`, `sizes_are_human_readable`). `cargo test` in `apps/explorer`: **3 passed**.
- **Storage dependency:** 43 tests in `apps/storage` (phase 6).
- **Manual/verification:** headless render in details and treemap modes; interactive launch and clean close; idle/minimized measurement; storage snapshot loaded and folder sizes displayed.
- Not covered: automated UI interaction tests, accessibility/screen-reader checks, file-operation integration tests (they prompt), and elevated storage mode.

---

## 9. Benchmarks and blockers

No new performance benchmark was run. The machine has been at **100% CPU** from an unrelated process (`victory-amd`) throughout the phase; per instructions it was not terminated. The idle/minimized figures in §3 are resource measurements, not a throughput benchmark, and the UI-candidate comparison is incomplete because only Win32 was built.

Blockers:

1. **P0 shared-UI stack decision** is still open; no final UI framework can be selected.
2. **GPUI/egui/Slint cannot be built** within the current storage budget without a separate decision.
3. **Administrator storage mode** needs exact-scope approval and a security review before any elevation.
4. **Benchmark contention** prevents any fair speed comparison.
5. **Arke's AGPL-3.0** licence needs an explicit project licensing decision before any reuse.

---

## 10. Storage consumption

| Item | Start of phase | Final |
|---|---:|---:|
| `C:` free | 78.58 GB | 64.10 GB |
| `D:` free | 307.84 GB | 304.74 GB |

- Attributable to this Explorer phase: **≈110 MB on `D:`** (cargo target +33 MB, cache +31 MB, benchmarks +14 MB, clone +0.1 MB) and **0 MB on `C:`**. That is well under the 2 GB / 250 MB budgets.
- The much larger raw free-space changes on both drives are unrelated system activity; no unrelated file was inspected or deleted.
- Safe cleanup candidates (not deleted): reproducible raw benchmark CSVs, debug build artifacts, regenerable cache snapshots.

---

## 11. Commit

The Explorer prototype and this report are committed on `feature/explorer-p0p1` (stacked on `feature/storage-engine`). No merge to `main`. The hash is in the handback.

---

## 12. Next steps

1. **Design review:** choose Concept A, B or C (or a hybrid) before finalising the UI stack.
2. Approve the P0 UI stack (Win32 native vs GPUI vs egui/Slint) with a measured comparison if the budget allows.
3. Approve the exact administrator-storage scope and security review.
4. Then extend the prototype: rename, multi-select, preview formats, search, per-folder view preferences, and accessibility tests.
