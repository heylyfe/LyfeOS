# Explorer Candidate Report

**Date:** 2026-12-19
**Branch:** `feature/explorer-p0p1` (stacked on `feature/storage-engine`)
**Status:** Working local candidate; Concept B provisionally adopted with single-pane toggle and Storage Canvas (treemap) mode; Win32 retained as the **interim** stack, not a final choice
**Design:** cobalt/sky/paper/lilac/ink, solid surfaces, no blur or continuous rendering, restrained ASCII cat

---

## 0. Summary

- Built a packaged, runnable Explorer candidate at `D:\LyfeOS\dist\explorer-p0p1\lyfe-explorer.exe` (574,976 bytes, SHA-256 `D9743500FABFC8443079D8A66CAF8A6317CE713C4A4195CDC03E0A2EABD48EF2`).
- Implemented tabs, dual panes with single-pane toggle, breadcrumbs, Places sidebar, date grouping, sorting, filtering, multiselect, asynchronous listing and previews with cancellation, per-folder preferences, session persistence, list/treemap modes, cached folder sizes, light/dark themes, DPI awareness and safe multi-select file operations.
- **8 Explorer unit tests** and **43 storage tests** pass.
- Idle and minimized CPU are **0.0 s over 8 s** (below the 15.6 ms timer tick); working set is **75.5 MB idle / 73.1 MB minimized**, private bytes 64.9 / 64.6 MB.
- No throughput benchmark was run: the machine remains at 100% CPU from an unrelated process (`victory-amd`), which was not terminated. The UI-candidate comparison is therefore partial: only Win32 was built.
- Independent review found several must-fix issues; the safety-critical ones were fixed (see §5). Remaining gaps are listed in §8.

---

## 1. Inputs and constraints

Read: `AGENTS.md`, `ROADMAP.md`, `docs/DESIGN.md`, `docs/ARCHITECTURE.md`, `docs/RUST_CANDIDATES.md`, and the storage handoff reports.

- Ordinary UI stays non-elevated; no raw live-volume access or elevation was performed.
- No OS/security changes, no shell replacement, no services, no registry writes.
- Storage limits: 2 GB additional on `D:`, 250 MB on `C:`.
- Work continued on the existing Explorer branch; the storage branch was left intact.

---

## 2. Upstream audit and stack

| Upstream | Licence | Stack | Evidence | Decision |
|---|---|---|---|---|
| **RustyFiles** | MIT | GPUI | 960 unique crates, 38 `gpui*` packages | Design reference only; UI shell not built under budget |
| **Arke** | **AGPL-3.0** | GPUI | 18.6k stars, Rust + GPUI, ~26.9 MB repo | **Not imported**; AGPL needs an explicit licensing decision |
| Win32/GDI | Windows API | native | 0 external crates here | **Interim prototype stack** |

No upstream Explorer code was copied. The engine is independent.

---

## 3. Implemented candidate features

- **Tabs:** new (`+`, Ctrl+T), close (Ctrl+W), switch by click; each tab keeps its own pane pair and active pane.
- **Dual panes:** active pane highlighted; single-pane toggle keeps the pane the user was using visible.
- **Navigation:** address bar + Go, Up, Back/Forward with history, double-click or Enter to descend, breadcrumb segments that navigate directly.
- **Places sidebar:** bookmarks for profile folders and drives; "Add current" persists the current folder.
- **Date grouping:** Today, Yesterday, Earlier this week, Last week, Earlier this month, Last month, Older; collapsible headers; grouping can be turned off.
- **Sorting/filtering:** clickable Name/Size/Modified headers with ascending/descending arrows; per-pane filter box.
- **Multiselect:** Ctrl-click toggles, Shift-click extends, Shift+Up/Down extends, Ctrl+A selects all.
- **Asynchronous listing and preview:** worker threads return results tagged with a request generation; navigating away cancels and stale results are discarded. Previews read at most 32 KiB off the UI thread and detect binary data.
- **Per-folder preferences:** grouping, sort key, direction and view mode are remembered per folder.
- **Session persistence:** tabs, panes, active tab, bookmarks and preferences are saved on exit and restored at startup (`--no-session` to skip). State lives in `LYFE_EXPLORER_STATE` or `%LOCALAPPDATA%\LyfeOS\Explorer\state.txt`.
- **Storage integration:** instant folder sizes from a `lyfe-storage` snapshot (`LYFE_STORAGE_SNAPSHOT`) and a treemap mode using the engine's squarified layout; double-click drills down.
- **Safe file operations:** New folder, Recycle Bin delete, Copy/Move to the other pane. Operations run **outside the App lock** (modal dialogs pump messages), use the shell's progress and collision UI, warn about existing destinations, and honour `FOF_ALLOWUNDO` / `FOF_WANTNUKEWARNING`. The aborted flag is checked and reported. No permanent delete path is offered.
- **Themes:** light/dark toggle. Dark mode is a hue-preserving lightness inversion applied at the GDI boundary, so every existing colour (including mixes) maps coherently.
- **DPI:** per-monitor-v2 awareness when available, falling back to system DPI awareness. Full metric scaling remains a documented gap.
- **Idle behaviour:** no timers, animations or continuous paint loop; only messages trigger work.

Screenshots:

- [phase5-explorer.png](D:/LyfeOS/benchmarks/raw/phase5-explorer.png) — details, dual pane, sidebar, breadcrumbs, date groups, cached sizes, preview cat.
- [phase5-explorer-treemap.png](D:/LyfeOS/benchmarks/raw/phase5-explorer-treemap.png) — Storage Canvas mode.
- [phase5-explorer-dark.png](D:/LyfeOS/benchmarks/raw/phase5-explorer-dark.png) — dark theme.

---

## 4. UI candidates and measured resource use

| Candidate | Built | Idle WS | Minimized WS | Idle CPU (8 s) | GPU |
|---|---:|---:|---:|---:|---|
| **Win32/GDI candidate** | **Yes** | **74.7 MB** | **73.2 MB** | **0.0 s** | GDI software; no GPU device |
| GPUI (RustyFiles/Arke) | No | not measured | not measured | not measured | D3D11 |
| egui/eframe | No | not measured | not measured | not measured | wgpu/glow |
| Slint | No | not measured | not measured | not measured | native renderer |

Measured with `tools/measure-idle.ps1` (5 s warm-up, 8 s samples). Private bytes: 64.7 MB idle, 64.6 MB minimized. Per-process GPU counters were unavailable in this session, so no GPU number is claimed; the Win32 candidate creates no GPU device.

**The comparison is incomplete by budget, not by choice:** building the GPUI workspace (960 crates) or the other frameworks would exceed the allowed storage and time. No numbers were invented for them.

---

## 5. Independent review and fixes

A subagent reviewed the current implementation read-only. Must-fix findings and their resolution:

| Finding | Resolution |
|---|---|
| Modal `MessageBox`/`SHFileOperationW` called while holding the global App mutex → re-entrant deadlock | File operations are queued as `PendingOp`; the WndProc releases the lock, runs confirmation and the shell call outside it, then re-locks to reload. Re-entrant calls are guarded. |
| `FOF_NOCONFIRMATION` could silently overwrite and permanently delete when the Recycle Bin is unavailable | Removed for delete; `FOF_WANTNUKEWARNING` added; collision pre-check and confirmation for copy/move; aborted flag reported |
| Tab could activate an invisible pane in single mode; collapsing discarded the active pane | Tab toggles only in dual mode; collapsing swaps the active pane into slot 0 |
| Stale hit-test indices could panic after tab close / re-list | Bounds guards added for tab, row, tree-cell and group actions |
| Address edit trapped Tab/Escape | Message loop intercepts Tab/Escape from the EDIT children and returns focus |
| Blocking file read in `WM_PAINT` for previews | Preview is generated off-thread with request generations |
| Reload reset selection/scroll after file operations | Selection is restored by path after re-listing |
| DPI unhandled | Process DPI awareness enabled; full scaling remains open |
| Pane/tab indices used for async results | Async completions carry request generations and are applied only if they still match |

Remaining review items are recorded in §8 rather than hidden.

---

## 6. Tests and verification

- `cargo test` in `apps/explorer`: **8 passed** (selection model, grouping, pane layout, size formatting, state round-trip/corruption, breadcrumbs, column layout).
- `cargo test` in `apps/storage`: **43 passed**.
- Headless renders verified in details, treemap and dark themes.
- Interactive window launch/close verified.
- Idle/minimized resource measurements in §4.
- File-operation self-test: not automated (the shell UI is interactive); the safety-critical code was reviewed and the modal-lock structure fixed. Manual smoke testing on a synthetic fixture is the next step.

---

## 7. Benchmarks and blockers

No throughput benchmark was run. The machine has been at **100% CPU** from an unrelated process (`victory-amd`) throughout; it was not terminated. Under that load, wall-time comparisons are meaningless, so only resource measurements and correctness checks are reported.

Blockers:

1. **Quiet machine** for repeatable benchmarks.
2. **GPUI/egui/Slint build budget** for the UI comparison.
3. **Accessibility**: no UI Automation/MSAA provider yet; screen-reader support is a known gap.
4. **Administrator storage mode**: design only; requires exact-scope approval and a security review.
5. **P0 shared-UI stack decision**: Win32 is interim only.
6. **Arke AGPL-3.0**: licensing decision required before any reuse.

---

## 8. Remaining issues / known limitations

- No UI Automation or MSAA provider; custom-drawn controls are not screen-reader accessible.
- Fixed pixel metrics: DPI awareness is enabled but layout/fonts do not scale per monitor.
- No rename, drag-and-drop, right-click context menu, tooltips, scrollbar or file-open action.
- Treemap has no drill-up affordance beyond breadcrumbs/Back.
- File operations rely on the shell UI; no custom progress dialog and no automated integration test.
- MV3/V4 USN, ADS on directories, OneDrive placeholders and long paths beyond `SHFileOperationW` limits are not specially handled.
- Per-folder grouping is stored, but grouping by created date/type/size is not.
- Sidebar bookmarks cannot be removed from the UI.
- Dark mode is derived by colour inversion; the child EDIT controls remain system-coloured.
- The UI is a prototype, not a final Explorer stack.

---

## 9. Storage consumption

| Item | Start of Explorer phase | Final |
|---|---:|---:|
| `C:` free | 78.58 GB | 64.10 GB |
| `D:` free | 307.84 GB | 304.74 GB |

- Attributable to the Explorer work: **≈110 MB on `D:`** (build target, cache, benchmark exports) and **0 MB on `C:`**. This is well under 2 GB / 250 MB.
- The much larger raw free-space changes are unrelated system activity; no unrelated file was inspected or deleted.
- Safe cleanup candidates (not deleted): reproducible raw CSVs, debug build artifacts, regenerable cache snapshots.

---

## 10. Commit

Committed on `feature/explorer-p0p1` and pushed to the private repository after the diff audit and test run. No merge to `main`. The hash is in the handback.

---

## 11. Phase 6 visual redesign

The previous visual design was rejected. The presentation layer was rebuilt in the same Win32/GDI candidate; the storage engine, data model and file operations were not replaced.

### 11.1 What changed

- **Metrics:** tabs 38 px, toolbar 52 px, 26 px rows, 200 px sidebar, 330 px preview, 8 px gutters between panes, a 28 px status bar and a 900x560 minimum layout.
- **Tabs:** folder-name labels, active surface with a cobalt underline, close button and a plus button, all with larger hit targets.
- **Toolbar:** flat icon-and-label buttons drawn with GDI primitives (no glyph/emoji icons): back, forward, up, go, list/treemap, dual/single, preview, group, new, delete, copy, move, theme. No bordered text-button row.
- **Sidebar:** "Quick access" section, per-item folder/drive icons, ancestor-aware active state with a cobalt thread, and a ghost "Add current folder" row.
- **Details list:** folder/file icons, 26 px rows, no zebra striping, selection and focused-selection states with an accent thread, group headers as a label plus hairline rule, and non-overlapping responsive name/size/date columns.
- **Treemap:** semantic categories (Folders, Documents, Media, Code, Other) with a legend, paper gutters instead of per-cell ink frames, category labels/sizes only when they fit, and a clear selection treatment.
- **Preview:** file tile, name, path, Kind/Size/Modified metadata, divider and monospace body; the ASCII cat appears only in the empty state.
- **Status bar:** quiet paper bar with counts, selection count, cache state, view and active pane - no saturated cobalt band.
- **Dark mode:** toggle retained; the derived dark palette is verified visually but still uses lightness inversion rather than a full token theme (documented limitation).
- **DPI:** per-monitor-v2 awareness is requested at startup; full metric scaling per monitor is still outstanding.
- The two design skills were loaded and applied. The named "GPT-6.3 Astra LOW" worker model is not available in this harness, so the UI-spec review was done by the available general subagent.

### 11.2 Verification

- Screenshots: `D:\LyfeOS\benchmarks\raw\phase6-explorer.png` (details), `phase6-explorer-treemap.png`, `phase6-explorer-dark.png`.
- Tests: 8 Explorer unit tests and 43 storage tests pass.
- Idle: 74.7 MB working set, 64.7 MB private, 0.0 s CPU over 8 s.
- Minimized: 73.2 MB working set, 64.6 MB private, 0.0 s CPU over 8 s.
- No throughput benchmark: the machine remained at 100% CPU from an unrelated process, which was not terminated.

### 11.3 Remaining issues

- Dark mode is a derived inversion; contrast is visually checked but not token-audited (the independent spec recommends a real light/dark token table).
- Full per-monitor DPI scaling and `WM_DPICHANGED` are not implemented.
- No UI Automation/MSAA provider; screen-reader support is still a known gap.
- No custom scrollbar, rename, drag-and-drop, context menu or tooltips.
- The administrator storage mode remains design-only and requires exact-scope approval.
- The GPUI/egui/Slint candidates remain unbuilt under the storage budget.

---

## 12. Commit

Committed on `feature/explorer-p0p1` and pushed to the private repository after the diff audit and test run. No merge to `main`. The hash is in the handback.

---

## 13. Phase 7 - approved Windows 11 Explorer information architecture

The user approved a familiar-but-better Explorer hierarchy. It is now implemented:

- **Three-row chrome:** tab strip (34 px), navigation row with Back/Forward/Up/Refresh + address + Go + Search (40 px), and a compact command bar (36 px).
- **Single wide file pane by default.** Preview, dual pane and treemap/storage analysis are optional toggles, not the default.
- **Command bar:** New, Cut, Copy, Paste, Rename, Delete, Sort, View, Storage, More. Cut/Copy/Paste use an in-app clipboard routed through the safe pending-operation path; Rename reuses the address field; Sort cycles Name/Size/Date; View cycles Details/Icons/Treemap; Storage jumps to the treemap; More opens shortcut help outside the App lock.
- **Left navigation:** Quick access (Home, Desktop, Downloads, Documents, Pictures) and This PC (drives), with ancestor-aware highlighting and "Add current folder".
- **Details view:** Name/Size/Modified columns, collapsible Today/Yesterday/... groups, cached folder sizes, folder/file icons, focused selection.
- **Icon grid view** and **treemap mode**, both navigable.
- Custom GDI icon set for navigation, commands, sidebar and rows; paper-white surfaces, thin separators, pale-cobalt selection, quiet status bar.
- Light/dark toggle, DPI awareness, on-demand rendering only.

Screenshots: `phase7-explorer.png` (default details), `phase7-explorer-icons.png`, `phase7-explorer-treemap.png`, `phase7-explorer-preview.png` (optional preview + dual pane).

Verification:

- 8 Explorer tests and 43 storage tests pass.
- Idle: 76.8 MB working set, 64.8 MB private, 0.0 s CPU over 8 s.
- Minimized: 73.1 MB working set, 64.6 MB private, 0.0 s CPU over 8 s.
- No throughput benchmark: the machine remained at 100% CPU from an unrelated process, which was not terminated.

Remaining issues: dark mode is still a derived inversion rather than a token-audited theme; full per-monitor metric scaling and `WM_DPICHANGED` are pending; no UI Automation provider; no context menu, share action, custom scrollbar, drag-and-drop, or toolbar hover states; the administrator storage mode is design-only and needs exact-scope approval.

Storage: `C:` 78.58 → 63.58 GB free and `D:` 307.84 → 298.69 GB free across the broader session; attributable Explorer work is about 145 MB on `D:` and 0 MB on `C:` (cargo target, benchmark exports, cache, package). Unrelated free-space changes are not attributable and no unrelated file was deleted.

---

## 14. Release blocker: UI-thread deadlock ("Not Responding")

**Symptom:** after two clicks in `C:\Program Files` with cached sizes loaded, Windows reported "Explorer - LyfeOS (Not Responding)".

**Reproduction:** `D:\LyfeOS\tools\repro-explorer-hang.ps1` drives the real window: it writes text into the search/filter EDIT (an `EN_CHANGE` notification) and then posts `Tab` to switch panes. Before the fix the window stopped answering `WM_NULL` within 1 s; after the fix it reports "No hang".

**Root cause:** the UI thread held the non-reentrant `Mutex<App>` (static `APP`) while calling `SetWindowTextW` on the filter EDIT. The EDIT synchronously sends `WM_COMMAND(EN_CHANGE)` to its parent; the parent's handler tried to lock the same mutex, so the UI thread waited on itself forever. The same class existed for `SetFocus` (Ctrl+L/Ctrl+F, Go, Escape) and `MoveWindow` in `relayout`.

**Fix (structural, not a timeout):**

- Address/filter text, focus (edit, filter, main) and edit geometry are now recorded as pending and applied by `flush_edits(hwnd)` **after** the App lock is released.
- `WM_DESTROY`/`WM_NCDESTROY` do not flush against destroyed windows.
- Async listing completions are bounds-checked by tab/pane before use.
- New-folder and rename filesystem I/O, and state-file saving, run outside the lock.
- Address override is consumed only when the address sync is actually pending.
- No modal or shell call is made while the lock is held.

**Evidence:**

- Deterministic repro: hang before, "No hang" after, on the exact `C:\Program Files` + cache scenario.
- `D:\LyfeOS\tools\stress-explorer.ps1`: 200 real GUI events (double-click navigation, Up, F2 + address + Go rename, view/preview toggles, repeated resizes, random clicks and keys, sidebar and tab-area activity) under 100% CPU contention: **PASS**, maximum `WM_NULL` response **4.6 ms**, median **0.2 ms**.
- 8 Explorer tests and 43 storage tests pass.
- Independent review found the remaining `SetFocus`/`MoveWindow` paths; they are fixed above.

**Remaining limitations:** the shell copy/move/recycle UI is modal by design but runs outside the lock; no UI Automation provider; per-monitor metric scaling is still incomplete; hover/focus styling is partial.


---

## 15. Bughunt after the release blocker

The `bughunt` skill was applied to the candidate: reproduce first, minimise, fix the cause, add a regression test, re-verify.

| Defect | Severity | Evidence | Status |
|---|---|---|---|
| UI-thread re-entrancy deadlock ("Not Responding") | **Blocker** | Deterministic GUI repro hung before the fix, answers after it (§14) | Fixed and re-verified |
| Pre-1970 timestamps collapsed to 1970 | Major (data correctness) | Failing regression test: expected `116443872000000000`, got `116444736000000000` | Fixed in `system_time_to_ft`; test passes |
| Sizes above 1 PB stopped at the PB unit | Minor | `fmt_size(u64::MAX)` reported `16.0 PB` instead of `16.0 EB` | Fixed; unit test added |
| Stale hit rectangles could activate the hidden pane in single-pane mode | Minor | Independent review found `active = 1` possible while `dual == false` | Guarded for row/group/tree-cell/breadcrumb actions |
| A rename target survived Escape or navigation and could hijack the next Go | Minor | Independent review traced `rename_target` lifecycle | Cleared on Escape and on navigation |

Verification after the fixes:

- Explorer tests: **10 passed** (8 layout/API + pre-1970 + exabyte); storage tests: **43 passed**.
- GUI stress: **150 events PASS**, max `WM_NULL` response **5.7 ms**, median **0.2 ms** under 100% CPU contention (an earlier 200-event run: max 4.6 ms).
- Deterministic hang repro: "No hang" on `C:\Program Files` with cached sizes.
- Independent review pass 2: **no must-fix deadlock items**; it confirmed every message-dispatching Win32 call now runs outside the lock.

Remaining known limitations: `navigate()` still calls `is_dir()` under the lock (a slow network path could freeze the UI briefly); dark mode is a derived inversion; per-monitor metric scaling is incomplete; no UI Automation provider; no context menu, tooltips, drag-and-drop or custom scrollbar; administrator storage mode remains design-only.


---

## 16. Post-bughunt continuation

- **Responsiveness:** `navigate()` no longer performs `is_dir()` (or any filesystem access) on the UI thread. The listing worker validates the path and reports errors; stale results are discarded by request generation and path.
- **Slow/unavailable path test:** the GUI stress harness navigates to the non-routable `\\192.0.2.1\share`, immediately navigates back, and probes responsiveness for 2 s. The worker may block; the UI stayed responsive and the final address was the fixture, proving cancellation/stale-result handling.
- **Native context menu:** right-click on a row or empty space opens a Win32 popup menu (Open, Open in new tab, Copy, Cut, Paste, Rename, Delete, New folder, Refresh) with enable/disable states. `TrackPopupMenu` runs outside the App lock; file opening runs through the deferred-operation queue.
- **Tooltips:** hovering icon-only controls shows a small label tooltip.
- **Scrollbar:** the details view draws a proportional thumb with page-up/page-down regions when the list overflows.
- **Explicit dark tokens:** the base palette now maps to explicit light/dark tokens (`PAPER`, `WHITE`, `INK`, `COBALT`, `SKY`, `LILAC`, `MUTED`, `DANGER`) instead of pure inversion; mixed colours still derive by hue-preserving lightness inversion. A WCAG contrast test checks ink, muted text and selection text in both themes. EDIT controls are themed through `WM_CTLCOLOREDIT`.
- **Verification:** 11 Explorer tests and 43 storage tests pass. GUI stress: **150 events PASS**, maximum `WM_NULL` response **5.0 ms**, median **0.1 ms** under 100% CPU contention (earlier 200-event run: 4.6 ms). The deterministic hang repro still reports no hang.
- **Remaining:** drag-and-drop (internal or OLE) is not implemented; per-monitor metric scaling/`WM_DPICHANGED` is still incomplete; no UI Automation provider; the context menu is not automated (it is a modal shell loop) and was code-reviewed only; hover styling is tooltip-only.
- **Storage:** `C:` 61.59 GB / `D:` 305.68 GB free. Project directories total ~1.49 GB; this continuation added ~10 MB on `D:` and 0 MB on `C:`, within the 2 GB / 250 MB limits.


---

## 17. Navigation/moving foundations audit and DPI/drag continuation

### Upstream source audit (read-only, no code imported)

- **RustyFiles (MIT)** `crates/rf-win/src/fastcopy.rs` (110 KB): same-volume moves are renames (instant); cross-volume moves copy then delete; `CopyFile2` progress callback with pause, speed limit and cancel; restartable copies with a journal; collision resolution and a conflict list; job ordering.
  `fileops.rs` (83 KB): shell `IFileOperation`, quiet retry, Recycle Bin in halves, `rename_no_replace`, a cancellation tracker and optional permanent delete. `listing.rs` (20 KB) and `nameindex.rs` (99 KB) are the enumeration/index foundations.
- **Arke (AGPL-3.0)** `crates/platform/src/windows/fast_copy.rs` (106 KB), `fast_move.rs` (24 KB), `fileops.rs` (17.5 KB), `shell_drop.rs`, `virtual_drop.rs`, `op_summary.rs`, `taskbar_progress.rs`. Its architecture doc describes a platform layer behind neutral types. **No Arke code was used**; only the independently implemented ideas (same-volume rename, operation summary, cancellation) were considered.

### Independently implemented here

- **Same-volume move fast path:** `fast_move` renames items when source and destination share a volume and the target name is free; colliding or cross-volume items fall back to the shell's collision UI. RustyFiles' MIT-licensed principle was the reference, with attribution already in `NOTICE.md`; no RustyFiles code was vendored.
- **Synthetic benchmark** (`lyfe-explorer --ops-bench`, 400 files × 4 KiB, same volume, under the existing CPU contention): **rename 142 ms vs shell move 1.638 s** (~11.5× faster). Both measured back-to-back in the same conditions; absolute times are contention-affected.
- **Verified cross-volume copy** (C: → D:, 64 KiB, byte-for-byte), **collision safety** (existing destination preserved, `FOF_RENAMEONCOLLISION`), and **same-volume fast move** in automated tests on temp fixtures.
- **Internal drag/drop** between panes/folders with a drag threshold, target highlight, Shift = move, and the existing confirmation/collision pipeline. A real GUI test drags `dropme.txt` onto a folder, confirms the dialog, and verifies content: **PASS**. External OLE drop is not implemented.
- **Per-monitor DPI foundation:** layout metrics now go through `dscale`/`row_h()`/`tab_h()`/`bar_h()`/`status_h()`/`preview_w()`/`sidebar_w()` accessors; fonts are created at the current DPI; `WM_DPICHANGED` applies the suggested window rect and recreates fonts; `--dpi N` renders at a chosen scale for verification. 144-DPI render verified (`phase9-explorer-144dpi.png`). Some fixed paddings/icon sizes remain unscaled.
- **Hover states** for tabs, toolbar buttons, sidebar items, list rows and treemap cells, in addition to tooltips.
- **Context menu GUI test:** the native `#32768` popup opens on right-click and dismisses with Escape: **PASS**. Item activation through posted key events was not reliable and is not claimed; the `apply_menu` dispatch is code-reviewed.

### Verification

- 16 Explorer tests and 43 storage tests pass.
- GUI stress: 120 events PASS, max `WM_NULL` response 12.6 ms, median 0.1 ms under 100% CPU contention.
- Drag/drop GUI test PASS; context-menu open/dismiss PASS.
- No benchmark against RustyFiles or Arke themselves: building their GPUI workspaces would exceed the storage budget (and Arke is AGPL).

### Remaining

- External OLE drag/drop (Explorer ↔ our app) is not implemented.
- UI Automation/MSAA provider is still absent; keyboard and contrast are the current accessibility surface.
- DPI scaling covers major metrics and fonts, not every padding/icon.
- Context-menu item activation is not automated.
- Arke reuse requires a licensing decision; none was made.


---

## 18. External drop, DPI scaling and context-menu activation

- **External file drop:** the window registers `DragAcceptFiles` and handles `WM_DROPFILES` for multiple paths. The drop point chooses a folder under the cursor (or the active pane), Shift means move, and the operation goes through the existing confirmation/collision pipeline. HDROP parsing is factored into `read_hdrop` and unit-tested with an in-process DROPFILES block. A cross-process drop from real Explorer is implemented but not automated (manual verification pending).
- **Per-monitor DPI:** layout metrics (rows, tabs, nav/command bars, status bar, sidebar, preview), column limits and fonts go through `dscale`; `WM_DPICHANGED` applies the suggested window rect and recreates fonts; `--dpi N` renders at a chosen scale. Verified at 96 and 144 DPI (`phase9-explorer-144dpi.png`). Remaining fixed paddings/icon sizes are documented.
- **Context menu:** a real GUI test opens the native `#32768` popup and dismisses it with Escape: **PASS**. Synthetic mouse activation of a menu item was attempted and **not observed** (`PARTIAL`); the command dispatch path is code-reviewed but not GUI-automated.
- **Internal drag/drop** (phase 17) remains a real GUI PASS with the confirmation dialog automated and content verified.
- **Tests:** 17 Explorer tests and 43 storage tests pass.
- **Not implemented in this increment (reported gaps):** a custom async copy/move engine with its own progress, cancel and conflict UI (the shell currently supplies progress/conflicts and user-driven cancel), a full UI Automation/MSAA provider, preview/thumbnail caching, and operation undo. Network responsiveness is handled by async listing with stale-result rejection; there is no timeout on a blocked worker.
- **Benchmarks:** same-volume move 142 ms vs shell 1.638 s (400 files); GUI stress 120 events, max 12.6 ms, median 0.1 ms under contention.
- **Licences:** no Arke code; no RustyFiles code vendored. RustyFiles is MIT (attribution preserved), Arke is AGPL-3.0 (unused pending a licensing decision). No new external crates.
- **Storage:** `C:` 103.77 GB / `D:` 313.08 GB free at the final check. Attributable Explorer artifacts remain roughly 150 MB on `D:` and 0 MB on `C:`; free-space fluctuations come from unrelated activity. No unrelated file was deleted.

