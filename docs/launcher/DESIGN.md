# Launcher design

**Status: prototype. Twelve headless tests pass on Linux; formatting and Clippy pass with warnings denied. The Win32 overlay, Windows Search adapter, and Daily adapter pass MSVC-target compile checks only. Nothing has run on Windows, and no GUI, Narrator, DPI, hotkey, focus, or performance result is claimed.**

## Scope

Launcher is an optional search-first window on top of Windows 11. It opens:

- Windows app shortcuts discovered by the existing Search catalog;
- LyfeOS apps installed by Setup;
- files and folders found by Search's bounded local providers;
- the Setup-installed Workspaces and JARVIS entry points, with their own original icon kinds;
- local recent items from earlier successful launcher activations;
- today's Daily calendar events and clock alarms through `TodayProvider`.

It provides fuzzy matching, an empty-query app grid with today items and recent items first, and a ranked result list for typed queries.

### Non-goals

- Replacing Explorer, Start, the taskbar, Snap, default-app choices, or any Windows shell component.
- Administrator rights, services, drivers, injection, global hooks, registry changes, or autostart.
- Cloud search, telemetry, crash reporting, Python, Chromium/WebView, or a background index.
- Applying saved Workspace layouts or enabling JARVIS voice/live mode. Those apps do not currently expose a safe public launch contract for those operations. Launcher only opens their stable Setup entry point when installed; it does not claim to operate a workspace or start a live assistant.
- Calculator, conversions, web fallbacks, package installation, or arbitrary command-line execution.

## Sensible defaults

| Setting | Default | Reason |
|---|---|---|
| Startup | Hidden; no window and no autostart | The user opts in by running the executable and pressing the hotkey. |
| Hotkey | `Ctrl+Space` | `Alt+Space` and `Ctrl+Alt+Space` are rejected because Search reserves them. |
| Empty query | Today items first, up to 8 recent items, then up to 96 total grid items | Daily agenda and recent access without hiding the app grid. |
| Daily adapter | Default `daily-adapter` feature; read-only, maximum 64 today items | Useful agenda without a resident process; opt out with `--no-default-features`. |
| Typed results | 20 | Keeps the list readable and bounded. |
| Recents | 8, maximum configurable value 32 | Small local history; `0` disables recording. |
| File search | On, using Search's bounded local scanner | Files work without Everything or a new index. |
| File scan budget | 150 ms, configurable from 50 to 1000 ms | Bounds each synchronous query; it is not a measured UI-latency guarantee. |
| Everything IPC | Off and not exposed in Launcher config | No extra process, hidden IPC window, or background index thread. |
| PATH apps | Off | Start Menu and Desktop shortcuts are the predictable app source. |
| Animation | None | No focus, reduced-motion, or constant-rendering work. |
| Theme | Solid Paper/Ink/Cobalt palette; system colors in high contrast | Japanese-inspired, readable, and no glass or blur. |

`Ctrl+Space` can conflict with an IME or another application. Windows `RegisterHotKey` is the final conflict check; failure is reported and Launcher exits rather than silently choosing another shortcut.

## Architecture

```text
apps/launcher/src/
  lib.rs       Launcher<P>: home/query ranking, today/recent boost, activation recording
  today.rs     TodayProvider trait for local agenda result sources
  daily.rs     optional read-only Daily adapter and visible error fallback
  model.rs     Item, ItemKind, RankedItem, LaunchTarget
  config.rs    bounded JSON config and validated hotkey parsing
  fuzzy.rs     local fuzzy scoring for Setup-installed entries
  catalog.rs   Setup install-root discovery through setup_launcher::resolve
  recent.rs    bounded local JSON recents
  search.rs    SearchProvider trait and Windows SearchServiceAdapter
  icon.rs      original 16/32-pixel BGRA geometric icons
  win32.rs     hotkey, window, controls, focus, DPI, image lists, ShellExecuteW
  main.rs      thin executable entry point
```

The core has no Win32 types. `Launcher<P>` accepts a `SearchProvider`, so Linux tests use a fake provider and do not link Search. The production Search adapter is compiled only for Windows because the existing Search crate uses `std::os::windows::fs::OpenOptionsExt`; Search, Explorer, Storage, and their APIs are not edited. A separate optional `TodayProvider` supplies Daily results without coupling the ranking core to Daily.

```rust
pub trait SearchProvider {
    fn apps(&mut self) -> Vec<Item>;
    fn search(&mut self, query: &str, limit: usize, include_files: bool) -> Vec<RankedItem>;
}

pub trait TodayProvider {
    fn today(&mut self) -> Vec<Item>;
}
```

The default `daily-adapter` feature maps Daily's local events and alarms to `CalendarEvent` and `Alarm` items. It reads files but creates no directories and delivers no notifications. Missing Daily data produces no items; corrupt data produces a visible `Daily unavailable` result. Activating either kind opens only Daily's stable Setup `launch.exe` with no arguments, never an ICS file or command line. Daily must run separately for reminders.

The adapter converts only Search `App`, `File`, and `Folder` hits with `Action::OpenPath`. Settings, recent-search pseudo-actions, and URI actions are not accepted by Launcher. Search remains responsible for its matching, ranking, cancellation, and bounded file scan; Launcher does not call Explorer or Storage.

The overlay uses a standard Win32 edit control and list-view control. The list view switches between icon mode for the empty-query grid and report mode for typed results. This keeps arrows, selection, keyboard activation, and platform accessibility in the native control instead of implementing a custom inaccessible canvas.

## Setup app discovery and activation

Setup installs each app under:

```text
%LOCALAPPDATA%\Programs\LyfeOS\<id>\launch.exe
%LOCALAPPDATA%\Programs\LyfeOS\<id>\launch.json
%LOCALAPPDATA%\Programs\LyfeOS\<id>\current.json
%LOCALAPPDATA%\Programs\LyfeOS\<id>\releases\<release>\payload\...
```

Launcher scans at most 128 immediate child directories. It accepts only valid Setup-style ids, real directories, regular non-symlink `launch.exe` files, and app roots for which the existing public `setup_launcher::resolve` succeeds. Invalid, incomplete, or broken installs are omitted rather than shown as runnable.

The displayed item keeps `<id>\launch.exe` as its target. Setup's resolver validates the active release during discovery, while activation uses the stable launcher so an Updater release switch does not invalidate the item. No release path is cached and no payload is modified. `launch.json` has no display-name field, so Launcher uses known app-name mappings and otherwise humanizes the Setup id.

Activation is only `ShellExecuteW("open", path)` with no user-supplied parameters and the target's parent as the working directory. There is no `cmd.exe`, PowerShell, command-string parsing, elevation verb, URI action, or shell replacement. A return value above 32 records the recent item; it is not proof that the target created a window or completed its task.

## Query and recent behavior

- Empty query returns today items first, then existing recent items, then alphabetized Windows and Setup apps, deduplicated by stable id and truncated to the grid limit. Recent targets that no longer exist are omitted.
- Typed query combines ranked today items, Search hits, and locally fuzzy-scored Setup apps. Exact and prefix matches outrank subsequence matches; every whitespace-separated term must match the title or keywords. Today items receive a small ranking boost.
- A recent id receives a small ranking boost. Results are deduplicated and truncated.
- Recents are recorded only after successful shell activation, newest first, with duplicate ids removed.
- `%APPDATA%\LyfeOS\Launcher\recents.json` uses format `launcher-recents-v1`, is capped at 64 KiB on load, and stores item metadata and paths locally. Invalid or oversized data is ignored rather than crashing startup.
- `launcher.exe --clear-recents` writes an empty bounded history and exits. Set `recent_limit` to `0` to disable future recording.

The recent file is a small direct JSON write, not an atomic or power-loss-journalled store. An interrupted write can invalidate the history, which then loads as empty; app launches and user files are not affected. Atomic replacement is a later hardening item, not a claim made here.

## Configuration

`%APPDATA%\LyfeOS\Launcher\config.json` is optional. Missing fields use defaults; unknown fields, invalid hotkeys, and files over 16 KiB are errors rather than silently ignored.

```json
{
  "hotkey": "Ctrl+Space",
  "recent_limit": 8,
  "result_limit": 20,
  "grid_limit": 96,
  "file_search": true,
  "scan_budget_ms": 150
}
```

Limits are clamped to recent 0–32, results 1–50, grid 1–200, and scan budget 50–1000 ms. Hotkeys require Ctrl or Alt, one non-modifier key, and no duplicate components. Letters, digits, function keys F1–F24, Space, Enter, Tab, editing keys, and arrows are supported. Windows-logo hotkeys are not accepted.

`launcher.exe --config PATH` selects another config file. `--show` explicitly opens the window once after startup; without it the process waits hidden for the hotkey.

## Focus, keyboard, and lifecycle

| Input | Behavior |
|---|---|
| Configured hotkey | Opens on the monitor containing the previous foreground window; presses again to hide. Focus is taken only for this explicit invocation. |
| Typing | Requeries synchronously and switches from grid to report mode. |
| Down from search | Moves focus to the first result. |
| Arrows in results | Native list-view navigation, including grid navigation. |
| Tab | Switches between search and results. |
| Enter / double-click | Activates the selected item. |
| Esc | Hides the window and attempts to restore the previous foreground window. The hidden hotkey process remains alive. |
| Focus loss | Hides without calling `SetForegroundWindow`, avoiding a focus-fighting loop. |
| Ctrl+Q / Alt+F4 | Hides, destroys the window, unregisters the hotkey, and exits. |

A per-user `Local\LyfeOS.Launcher` mutex prevents two hotkey owners. A second explicit launch posts a show message to the existing window. The message loop blocks in `GetMessageW` while hidden; there are no timers, render callbacks, or animations.

During activation, blur dismissal is suppressed until `ShellExecuteW` returns. Successful activation hides without restoring the old window so the newly opened app can take focus. Failed activation keeps Launcher open and shows an error. Escape restoration uses the normal Windows foreground rules and can be denied by Windows; this needs physical owner testing.

## Visual design and accessibility

- Solid Paper surface, Ink text, Cobalt accents, Slate secondary text, and Sky/Lilac/Mint/Butter/Rose icon backgrounds from the shared design tokens.
- No layered window, DWM blur, acrylic, transparency effect, live shader, or continuous animation.
- Eight original geometric icon families are generated in memory at 16 and 32 pixels: Windows app, LyfeOS app, file, folder, Workspaces, JARVIS, calendar event, and alarm. There are no icon files or third-party assets in Git.
- Per-monitor DPI v2, monitor work-area placement, DPI-scaled controls and fonts, and suggested-rectangle handling on `WM_DPICHANGED`.
- Standard edit/list-view controls provide keyboard focus, selection, and platform accessibility. High contrast switches text and surfaces to system colors. Icons remain decorative and every item also has a text label.
- There is no reduced-motion setting because there is no animation to reduce.

Narrator announcements, visible focus, 100%/200% DPI, high-contrast transitions, keyboard-only use, and focus restoration are **not verified** until the owner test runs on Windows.

## Privacy, safety, and reversibility

Launcher reads user-selected local app/file locations and writes only its two small files under `%APPDATA%\LyfeOS\Launcher`. It has no network code, telemetry, credentials, logs of queries, or cloud fallback. Recent file paths can be sensitive; they stay in the user's profile and can be cleared with `--clear-recents`.

To reverse the feature:

1. Press Ctrl+Q or Alt+F4 in Launcher, or end `launcher.exe` in Task Manager. Exiting unregisters the hotkey and closes the per-user mutex.
2. Run `launcher.exe --clear-recents` if desired.
3. Delete `%APPDATA%\LyfeOS\Launcher\config.json` and `recents.json` to remove Launcher's settings and history.
4. Remove the per-user Launcher executable through the same Setup/module process used to install it. No shell or registry rollback is needed because Launcher creates neither.

Windows Defender, Windows Update, Secure Boot, TPM, drivers, Store, Xbox/Game Pass, and anti-cheat components are not touched.

## Verification and known limits

Locally completed on Linux:

- `rustfmt` scoped to Launcher sources: clean.
- `cargo test --locked`: 12 integration tests passed; no tests failed.
- `cargo clippy --locked --all-targets -- -D warnings`: passed.
- `cargo check --locked --all-targets --target x86_64-pc-windows-msvc`: passed as a compile check only.
- An additional MSVC-target Clippy pass with warnings denied also passed; it is still not a Windows runtime result.

Tests cover hotkey validation and reserved shortcuts, config bounds and malformed input, fuzzy matching, Setup release switches and stable targets, broken/symlinked installs, persistent bounded recents, home/query merging, file-search toggling, original icon generation, fake and real `TodayProvider` ranking, zone-sensitive Daily results, and visible adapter-error fallback. Linux and MSVC `--no-default-features` checks cover building without the Daily adapter.

Not verified or not implemented:

- Nothing ran on Windows. No Windows binary was linked or executed here.
- Real Start Menu shortcuts, Setup installations, file scanning, Workspaces, JARVIS, global hotkeys, focus restoration, Narrator, high contrast, DPI, and shell activation need the owner test.
- Query work is synchronous on the UI thread. The 150 ms scanner budget limits one provider operation but does not bound total input-to-paint latency; no performance baseline or memory measurement exists.
- Saved Workspace layouts are not listed or applied, and JARVIS live voice is not enabled.
- Today results open Daily generally, not a specific event or alarm. Launcher does not deliver reminders, and Daily shows text agendas rather than a graphical month grid.
- Recent writes are not atomic and there is no cross-process recent-history coordination; the single-instance mutex covers the normal Launcher UI only. A persistence failure does not block activation and may leave history only in memory or invalidated on disk.
- No screenshots, working-set measurements, cold-open timings, or anti-cheat/game compatibility claims are made.

See [OWNER-TEST.md](OWNER-TEST.md) for the physical verification and rollback checklist. Exact crate versions, licenses, upstreams, and scope are in [apps/launcher/SBOM.md](../../apps/launcher/SBOM.md) and [docs/THIRD_PARTY.md](../THIRD_PARTY.md).
