# Search

A lightweight, keyboard-first launcher for apps, files and Windows settings.
Part of the LyfeOS Windows 11 enhancement suite; this is a **standalone
prototype** (P0), not yet an integrated OS component.

- Zero external crates, zero network, zero telemetry. `Cargo.lock` contains
  only `lyfe-search` itself.
- Native Win32 UI (no Chromium/WebView), solid surfaces, no animation.
- Genuine Windows shell icons for apps, file types and folders, extracted
  asynchronously into a bounded LRU cache; original GDI glyphs are the
  fallback until an icon arrives, and a subtle contrast well is added only
  when a monochrome icon would otherwise disappear.
- Sectioned results (Apps → Settings → Folders → Files, empty sections
  omitted) with an adaptive **Best match** section for exact file queries;
  exact filename/path/extension matches get explicit ranking boosts.
- Empty query shows real recent searches and frequently/recently launched
  apps (bounded local history, deduplicated, clearable and disableable) -
  never fabricated entries.
- Optional **storage snapshot** support: streams a versioned read-only feed
  exported from Explorer's storage engine (no second index, no elevation);
  falls back to Everything or the bounded scan when it is absent, stale or
  unreadable.
- File search uses a running [Everything](https://www.voidtools.com/) index
  when present (documented WM_COPYDATA IPC, nothing bundled); otherwise a
  bounded, cancellable quick scan runs only while a query is active.

## Build and run

Requirements: Windows 11, Rust toolchain (stable). No elevation needed.

PowerShell, from `apps/search`:

```powershell
$env:CARGO_TARGET_DIR='D:\LyfeOS\build\cargo-target'
$env:CARGO_INCREMENTAL='0'
cargo build --release
```

The shared `CARGO_TARGET_DIR` convention keeps build output on the D: storage
root and out of Git. The binary is
`D:\LyfeOS\build\cargo-target\release\lyfe-search.exe`.

Run it directly:

```powershell
.\lyfe-search.exe            # shows the window (show_on_start default)
.\lyfe-search.exe --hidden   # background only, global hotkey summons it
```

Single instance per session: a second launch focuses the existing window
(mutex `Local\LyfeOS.Search`). The global hotkey (default `Alt+Space`,
changed in Settings, Shortcuts) toggles the window; a tray
icon offers Show/Hide, Refresh catalog, Edit settings and Exit.

CLI options (`lyfe-search.exe --help`):

| Option | Meaning |
| --- | --- |
| `--toggle` | Show the running window, or hide it if it is in front |
| `--hidden` | Start in the background (hotkey only) |
| `--show` | Show the window even if config says otherwise |
| `--config PATH` | Use a specific configuration file |
| `--query TEXT` | Prefill the search box |
| `--no-everything` | Ignore a running Everything index |
| `--everything-hwnd N` | Connect to a specific Everything IPC window (diagnostics) |
| `--dpi N` | Render at a simulated DPI 48–384 (diagnostics/tests; no display settings are touched) |
| `--debug` | Show latency details in the footer |
| `--test-script PATH` | Run a scripted GUI test (see `src/ui/testscript.rs`) |
| `--log PATH` | Write diagnostics to a file |
| `--dry-run` | Do not launch anything (used by tests) |

## Keyboard shortcuts

Verified against `on_key` in `src/ui/app.rs`.

| Key | Action |
| --- | --- |
| `Alt+Space` | Global hotkey: show/hide the launcher (change it in Settings, Shortcuts) |
| `Down` / `Up` / `PgUp` / `PgDn` / `Home` / `End` | Move from the input into the result list; in the list they move between results and always skip section headers |
| `Enter` | Open the selected result; runs the selected action when the action strip is open |
| `Ctrl+Enter` | Reveal the selected item in Explorer instead of opening it |
| `Tab` | Open the action strip for the selected result |
| `Tab` / `Shift+Tab` (strip open) | Cycle to next / previous action |
| `Left` / `Right` (strip open) | Cycle actions |
| `Esc` | Close action strip, then return focus to input, then clear the query, then hide the window (in that order) |
| `F5` | Refresh the app/settings catalog |
| `Backspace` (list focused) | Return to the input (deletes one character) |
| `Delete` (list focused) | Copy the selected path to the clipboard — deliberately *not* a delete |
| `Ctrl+C` (list focused) | Copy the selected path to the clipboard |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` / `Ctrl+4` | Filter: all / apps / settings / files |
| `Ctrl+Shift+Backspace` | Clear local search/launch history |
| typing (list focused) | Jumps back to the input and types there |

The action strip (opened with `Tab`) offers: Open, Reveal in Explorer, Copy
path, Copy name (for `ms-settings:` results: Copy URI).

## Configuration

File: `%APPDATA%\LyfeOS\Search\config.txt` (created on demand via the tray
menu "Edit settings…"). Format: `key=value`, one per line; `#` and `;`
start comments. Unknown keys or bad values produce a logged warning and the
default is kept — a broken config never stops the launcher.

Verified against `src/ui/config.rs`:

| Key | Default | Notes |
| --- | --- | --- |
| `hotkey` | `Alt+Space` | older place, still read until you choose keys in Settings, Shortcuts; e.g. `Ctrl+Alt+K` |
| `theme` | `auto` | `auto` (follows Windows app theme), `light`, `dark`; high contrast always follows the OS |
| `sources` | `apps,settings,files` | comma-separated subset of `apps`, `settings`, `files` |
| `file_roots` | *(empty = defaults)* | `;`-separated roots for the quick scan; defaults are Desktop, Documents, Downloads, Pictures, Videos, Music and the profile root |
| `scan_budget_ms` | `300` | quick-scan time budget, 20–5000 |
| `scan_max_results` | `40` | quick-scan result cap, 1–500 |
| `result_limit` | `60` | overall result limit, 5–500 |
| `hide_on_blur` | `1` | hide the window when it loses focus |
| `show_on_start` | `1` | show the window at launch |
| `tray` | `1` | show the tray icon |
| `everything` | `1` | use a running Everything index when available |
| `file_scan` | `1` | allow the bounded quick scan as fallback |
| `recent` | `1` | include recent items in local results |
| `history` | `1` | remember searches/launches for the empty-query view (0 disables and hides it) |
| `storage_feed` | *(empty)* | path to a versioned read-only storage feed exported from Explorer's storage engine |
| `storage_max_age_hours` | `24` | reject feeds older than this (0 = no age check) |

Booleans accept `1/0`, `true/false`, `yes/no`, `on/off`.

Usage history (launch counts that boost ranking) is stored locally at
`%APPDATA%\LyfeOS\Search\history.txt`, at most 128 entries, written
atomically; corrupt lines are ignored.

## Architecture

Two targets in one crate (`Cargo.toml`):

- **`search_core`** (library, `src/lib.rs`) — UI-independent search engine:
  - `model.rs` — typed `SearchRequest` / `SearchHit` / `Action` / `Source` /
    `SourceMask` / `ProviderStatus`;
  - `query.rs` — query parsing: plain text, quoted phrases, path hints,
    Everything syntax pass-through;
  - `matcher.rs` — own fuzzy matcher (character-mask rejection, then
    exact/prefix/word/substring, subsequence last; no third-party code);
  - `catalog/` — Start Menu + Desktop + PATH app discovery (bounded directory
    walks, no registry/COM/watcher), a curated static `ms-settings:` catalog
    with aliases, recent items, and history-based ranking boost;
  - `providers/` — optional Everything WM_COPYDATA IPC client
    (`everything.rs`), bounded cancellable quick scan (`filescan.rs`),
    path completion (`path.rs`);
  - `engine.rs` — `SearchService` (local results + activation) and
    `FileSearcher` (`Clone + Send`, streams `FileUpdate`s on a worker thread);
  - `rank.rs` — internal-path downranking, app-title normalization and the
    shared exact filename/path/extension boost;
  - `storage_feed.rs` — versioned read-only Explorer storage feed adapter;
  - `cancel.rs` — generation-based `CancelSource` / `CancelToken`;
  - `history.rs` — bounded local usage history (searches + launches).
- **`lyfe-search`** (Win32 binary, `src/main.rs`, `src/ui/`) — borderless
  top-most tool window, standard `EDIT` input, owner-drawn variable-height
  `LISTBOX` (`LBS_OWNERDRAWVARIABLE | LBS_HASSTRINGS`), global hotkey, tray
  icon, action strip, source filter chips, footer with provider status, and a
  scripted headless GUI test driver. Supporting UI modules: `sections.rs`
  (Best match + grouped rows), `icon_cache.rs` (async bounded shell icons),
  `icons.rs` (SHGetFileInfo extraction), `glyph.rs` (antialiased magnifier and
  spark rasters), `render.rs`, `paint.rs`, `config.rs`, `win32.rs`. The UI is
  just the first consumer of `search_core`; see [SEARCH_API.md](SEARCH_API.md).

## File sources

Decided per query before any work starts (`FileSearcher::source`):

1. **Path completion** — if the query looks like a path (`C:\...`, `\...`,
   `%VAR%\...`): one capped directory listing, synchronous.
2. **Everything** — if enabled and a running Everything instance is found:
   queries its existing index over the documented WM_COPYDATA IPC
   (Everything 1.4/1.5a IPC classes). Nothing is installed, bundled or
   indexed by Search itself. If Everything disappears mid-query, the scan
   fallback takes over.
3. **Storage snapshot** - if `storage_feed` is configured and fresh: stream
   the versioned read-only feed from Explorer's storage engine. Search never
   builds or persists an index; it reads the snapshot with cancellation and
   falls back if it is missing, stale, unreadable or an unsupported version.
   See [STORAGE_ADAPTER.md](STORAGE_ADAPTER.md).
4. **Quick scan** - otherwise, if enabled: a bounded, cancellable walk over
   the configured roots (default 300 ms budget, 150,000 entries max, depth
   24, 4 workers; skips `node_modules`, `.git`, `Windows`, `Program Files`,
   `AppData`, etc.). It runs only while a query is active, persists nothing,
   and reports `partial` status honestly when the budget cut it short.
5. **Off** - empty query or files filtered out: no file work at all.

The footer says when file search is still running, incomplete, missing or
failed; `--debug` adds the backend (`Everything index`, `quick scan`, `path`),
the number of entries scanned and the time taken.

## Privacy

- Local only: no network code, no telemetry, no crash reporting.
- No background indexing of its own and no file watcher; the quick scan runs
  only while a query is active and writes nothing.
- Everything integration talks only to an already-running Everything you
  installed yourself; Search never bundles or starts it.
- Usage history never leaves `%APPDATA%\LyfeOS\Search\history.txt`.
- The only registry access is a read of the Windows app-theme preference
  (`AppsUseLightTheme`); Search writes no registry keys, no services, no
  drivers, no OS settings.

## Tests

```powershell
$env:CARGO_TARGET_DIR='D:\LyfeOS\build\cargo-target'
$env:CARGO_INCREMENTAL='0'
cargo test                    # unit + integration + end-to-end GUI tests
cargo bench --bench search_bench   # prints Markdown benchmark tables
```

- Unit tests live next to the code (`#[cfg(test)]` modules).
- `tests/everything_ipc.rs` exercises the real WM_COPYDATA request/reply path
  against a fake Everything server window (`tests/common/mod.rs`) — no real
  Everything install needed.
- `tests/gui.rs` spawns the real `lyfe-search.exe` and drives it through
  `--test-script` scenarios (posted input through the actual WndProc), with
  `--dry-run` so nothing is launched. Scripted runs are **headless**: the
  window is created but never shown (`--show` exists only for explicit manual
  demos), and screenshots render offscreen. Scripted runs use a per-process
  instance name; the suite is still run serially for stable timing.
- Verified on this checkout (2026-12-19, cargo 1.99.1): the full suite passes
  headlessly (core library, storage feed adapter, UI units, Everything IPC,
  end-to-end GUI, keyboard navigation and ranking edge cases). Headless query
  latency p50 2 ms / p95 4 ms; hidden idle 9.71 MB working set at 0% CPU (see
  [BENCHMARKS.md](BENCHMARKS.md)).

## Packaging

Packaging scripts live in `apps/search/scripts/` (repo convention, same as
`apps/explorer/scripts/`). Reference screenshots `01-empty`, `02-list`,
`03-actions`, `04-files`, `05-dark`, `06-dpi-150`, `07-dpi-200` and
`08-t3-icon` are produced by the scripted GUI driver (`screenshot` command)
and ship in the package — they are deliberately not committed to Git. See
[DESIGN.md](DESIGN.md) for what each shows.

## Known limitations

- Prototype status: no installer, no auto-start registration, no settings UI
  (edit `config.txt` directly).
- Without Everything or a storage feed, file search is a bounded fallback:
  expect `partial` results on large roots; it is not a full-disk index.
- The Explorer storage integration consumes an exported feed. Explorer's
  current snapshot cache is internal and the storage crate is unmerged, so no
  exporter exists yet; the adapter contract is tested with synthetic feeds
  (see [STORAGE_ADAPTER.md](STORAGE_ADAPTER.md)). Search never links or
  modifies the Explorer checkout.
- The settings catalog is curated and static — new Windows settings pages
  must be added to `src/catalog/settings.rs`.
- App discovery is a bounded directory walk refreshed on demand (reused for
  60 s), not a watcher; freshly installed apps appear after `F5` or the
  next show. UWP apps without a Start Menu shortcut are not enumerated.
- Shell icons are extracted asynchronously (one worker, LRU-capped); a
  fallback glyph shows for the first frames until the icon arrives.
- Automated GUI tests are headless by owner policy: they post real input
  messages to the real controls and render offscreen. Physical on-screen DPI
  changes and high-contrast transitions are covered by design and simulated
  DPI renders, not by switching the owner's display settings.
- Everything syntax (`ext:`, `dm:`, ...) is passed through only when
  Everything is the backend; local matching reduces modifiers to their value.
- English-only UI; IME works through the standard EDIT control but candidate
  window positioning is the OS default.
- Accessibility: full keyboard operation, high-contrast support and listbox
  text exposure are in place, but there is no custom UI Automation provider
  (see [DESIGN.md](DESIGN.md) for the gap list).
- Jarvis integration is deferred until Jarvis exists; only the typed contract
  is documented ([SEARCH_API.md](SEARCH_API.md)). No AI, voice or network code
  is included.

## Install / uninstall

Reversible by construction: the app makes no OS settings, registry, service
or driver changes.

- **Run**: copy `lyfe-search.exe` anywhere and run it. Optionally pin it or
  start it with Windows yourself (e.g. a shortcut in `shell:startup`) — the
  app does not do this for you.
- **Uninstall**: exit via the tray menu, delete the exe, and optionally
  delete `%APPDATA%\LyfeOS\Search\` (config + history). Nothing else was
  touched.
