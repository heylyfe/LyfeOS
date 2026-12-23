# Launcher design
**Status: prototype. Twenty headless integration tests pass on Linux; formatting and Linux/MSVC-target Clippy pass with warnings denied. The Win32 overlay, Windows Search adapter, shared today adapter, and Windows action adapter pass MSVC-target compile checks only. Nothing has run on Windows, and no GUI, Narrator, DPI, hotkey, focus, toast, timer-delivery, JARVIS, or performance result is claimed.**

## Scope

Launcher is an optional search-first window on top of Windows 11. It opens:

- Windows app shortcuts discovered by the existing Search catalog;
- LyfeOS apps installed by Setup;
- files and folders found by Search's bounded local providers;
- the Setup-installed Workspaces and JARVIS entry points, with their own logos;
- local recent items from earlier successful path activations;
- today's Calendar events and Clock alarms through `TodayProvider`.

It provides fuzzy matching, a row of app logos for an empty query, with recent items first and the next event of today in the search bar, and a ranked result list for typed queries. Quick actions add inline Calculator answers, Clock timers and Notes sticky notes, a Screenshot host shortcut, and deterministic JARVIS Core turns with explicit pending-action confirmation.

### Non-goals

- Replacing Explorer, Start, the taskbar, Snap, default-app choices, or any Windows shell component.
- Administrator rights, services, drivers, injection, global hooks, registry changes by Launcher, or autostart.
- Cloud search, telemetry, crash reporting, Python, Chromium/WebView, or a background index.
- Becoming a timer/notification service, capturing a screenshot automatically, applying saved Workspace layouts, or enabling JARVIS voice/live mode, model providers, microphones, or Full Access.
- Arbitrary command-line execution, package installation, conversions, or web fallbacks.

## Sensible defaults

| Setting | Default | Reason |
|---|---|---|
| Startup | Hidden; no window and no autostart | The user opts in by running the executable and pressing the hotkey. |
| Hotkey | `Ctrl+Space` | `Alt+Space` and `Ctrl+Alt+Space` are rejected because Search reserves them. |
| Empty query | Today items first, up to 8 recent items, then up to 96 total grid items | Shared agenda and recent access without hiding the app grid. |
| Daily adapter | Default `daily-adapter` feature; read-only, maximum 64 today items | Useful agenda without a resident process; opt out with `--no-default-features`. |
| Typed results | 20 | Keeps the list readable and bounded. |
| Recents | 8, maximum configurable value 32 | Small local history; `0` disables recording. Action prompts/results are never recorded. |
| File search | On, using Search's bounded local scanner | Files work without Everything or a new index. |
| File scan budget | 150 ms, configurable from 50 to 1000 ms | Bounds each synchronous provider operation; it is not a measured UI-latency guarantee. |
| Everything IPC | Off and not exposed in Launcher config | No extra process, hidden IPC window, or background index thread. |
| PATH apps | Off | Start Menu and Desktop shortcuts are the predictable app source. |
| Quick actions | On while Launcher runs; quick actions precede normal results | Predictable Enter behavior without a second command palette. |
| Calculator | Bare numeric/operator expressions plus explicit `calc`/`sci` | Inline answers using `daily-core`'s exact decimal crate; explicit errors stay inline. |
| Timers | Setup Clock required; Clock and legacy Daily windows must be closed before writing | Avoids stale in-memory app state overwriting Launcher's clock write. Clock opens after the save. |
| Notes | Shared per-user Documents sticky-note root | Reuses `daily-core` storage; the created relative filename is shown inline. |
| Screenshot | Exact `shot` opens the Setup host; no automatic capture | Keeps capture under the Screenshot app's own controls. |
| JARVIS write/launch | Off; allowed roots empty | No file change or launch without explicit owner opt-in and Core confirmation. |
| JARVIS models/Full Access | No model provider registered; Full Access not exposed | Only the existing deterministic local Core and its confirmation flow are used. |
| Animation | None | No focus, reduced-motion, or constant-rendering work. |
| Theme | Solid Paper/Ink/Cobalt palette; system colors in high contrast | Japanese-inspired, readable, and no glass or blur. |

`Ctrl+Space` can conflict with an IME or another application. Windows `RegisterHotKey` is the final conflict check; failure is reported and Launcher exits rather than silently choosing another shortcut.

## Architecture

```text
apps/launcher/src/
  lib.rs       Launcher<P>: home/query ranking, quick dispatch, today/recent boost, activation, recents
  today.rs     TodayProvider trait for local agenda result sources
  daily.rs     optional read-only shared today adapter and visible error fallback
  model.rs     Item, ItemKind, RankedItem, LaunchTarget
  actions.rs   ActionBackend, CoreActions, quick parsing, daily-core/JARVIS helpers
  config.rs    bounded JSON config, JARVIS opt-ins, validated hotkey parsing
  fuzzy.rs     local fuzzy scoring for Setup-installed entries
  catalog.rs   Setup install-root discovery through setup_launcher::resolve
  recent.rs    bounded local JSON recents with action-entry filtering
  search.rs    SearchProvider trait and Windows SearchServiceAdapter
  system.rs    lazy Windows daily-core/JARVIS adapters and Clock/legacy-Daily timer guard
  icon.rs      which app logo each item shows
  look.rs      where the logos, the big result, the small ones and the answer go, and how they are drawn
  backdrop.rs  the two floating shapes: smooth corners, edge and shadow
  win32.rs     hotkey, window, controls, focus, DPI, image lists, ShellExecuteW
  main.rs      thin executable entry point
```

The core has no Win32 types. `Launcher<P>` accepts a `SearchProvider`, so Linux tests use a fake provider and do not link Search. Search, Explorer, and Storage are not edited. The production Search adapter is compiled only for Windows because the existing Search crate uses Windows file-sharing APIs. A separate optional `TodayProvider` supplies shared results without coupling the ranking core to a particular app.

```rust
pub trait SearchProvider {
    fn apps(&mut self) -> Vec<Item>;
    fn search(&mut self, query: &str, limit: usize, include_files: bool) -> Vec<RankedItem>;
}

pub trait TodayProvider {
    fn today(&mut self) -> Vec<Item>;
}
```

The default `daily-adapter` feature maps `daily-core` local events and alarms to `CalendarEvent` and `Alarm` items. It reads files but creates no directories and delivers no notifications. Missing apps are omitted independently; corrupt data produces a visible `Daily unavailable` result. Events open Calendar's stable Setup `launch.exe`, alarms open Clock's, always with no arguments and never an ICS file or command line. The respective app must run separately for reminders.

The adapter converts only Search `App`, `File`, and `Folder` hits with `Action::OpenPath`. Settings, recent-search pseudo-actions, and URI actions are not accepted by Launcher. Search remains responsible for its matching, ranking, cancellation, and bounded file scan; Launcher does not call Explorer or Storage.

`ActionBackend` is the equivalent boundary for timer, note, and JARVIS operations. `CoreActions<B>` joins a real `daily_core::Daily<B>` and `JarvisCore`; tests use Notifications' `FakeBackend` and JARVIS mock tool adapters. Windows `SystemActions` constructs the shared core and JARVIS lazily and independently, so a toast/AUMID or JARVIS initialization failure does not break ordinary search. Initialization errors are cached until Launcher restarts.

The overlay uses a standard Win32 edit control and list-view control. The list view holds every item, its text and the selection, so screen readers get them from a native control. `look.rs` paints the whole panel over it and decides where each item is, and `win32.rs` handles the arrow keys and the mouse, because a list view cannot show one big result above a row of small ones. A screen reader therefore gets the right names and selection, but the item positions that the list view reports are not the painted ones.

The main window is cut to two rounded shapes, which on Windows gives jagged corners. `backdrop.rs` puts a second window behind it with the smooth corners, the edge and the shadow. That one takes no clicks and no focus, and is only drawn again when the size or theme changes.

## Setup app discovery and path activation

Setup installs each app under:

```text
%LOCALAPPDATA%\Programs\LyfeOS\<id>\launch.exe
%LOCALAPPDATA%\Programs\LyfeOS\<id>\launch.json
%LOCALAPPDATA%\Programs\LyfeOS\<id>\current.json
%LOCALAPPDATA%\Programs\LyfeOS\<id>\releases\<release>\payload\...
```

Launcher scans at most 128 immediate child directories. It accepts only valid Setup-style ids, real directories, regular non-symlink `launch.exe` files, and app roots for which the existing public `setup_launcher::resolve` succeeds. Invalid, incomplete, or broken installs are omitted rather than shown as runnable.

The displayed item keeps `<id>\launch.exe` as its target. Setup's resolver validates the active release during discovery, while activation uses the stable launcher so an Updater release switch does not invalidate the item. No release path is cached and no payload is modified. `launch.json` has no display-name field, so Launcher uses known app-name mappings and otherwise humanizes the Setup id.

Ordinary path activation is only `ShellExecuteW("open", path)` with no user-supplied parameters and the target's parent as the working directory. There is no `cmd.exe`, PowerShell, command-string parsing, elevation verb, URI action, or shell replacement. A return value above 32 records an eligible recent item; it is not proof that the target created a window or completed its task.

## Quick actions

Quick actions are parsed before ordinary Search/Setup ranking. Their prompts, inline answers, and confirmation items have `action:` ids and non-path or explicitly excluded targets. They are filtered both when recording and when loading recents.

| Query | Behavior | Persistence and limits |
|---|---|---|
| `2+2`, `2^3`, `sqrt(9)` | Bare numeric/operator expressions try `daily-core` Standard mode; `^` or alphabetic expressions can fall back to Scientific mode. The answer appears as `= ...` inline. | No file write and Enter performs no further action. Bare expressions intentionally take precedence over ordinary hits. |
| `calc <expression>`, `sci <expression>` | Uses `daily-core` `parse_command` and `evaluate_text`; explicit errors appear as inline Calculator error items. | No file write. Expressions retain the core's length, syntax, and numeric limits. |
| `timer 10m [label]` | Uses `daily-core` `parse_command`/`Command::TimerStart`. Enter saves through the core, then returns Setup Clock's stable `launch.exe` to open. | Clock must be installed before any write. The timer label/deadline is intentionally stored in `%APPDATA%\LyfeOS\Daily\clock.json`, not Launcher recents. |
| `note <text>` | Derives a control-character-free title from the first line, capped at 80 chars, and calls `daily-core` `Command::NoteNew` with the original text. | The note is intentionally written under the shared `Documents\LyfeOS Notes\Sticky Notes` root. The inline result reports the created relative filename. This action does not open Notes or require a Setup Notes target. |
| `shot` | Finds Setup id `screenshot` and opens its stable host. A missing install produces an inline unavailable item. | No automatic capture and no recent entry. |
| `ask JARVIS: <prompt>` | Enter calls `JarvisCore::handle_text`; the response is an inline JARVIS result. | No model provider, persistent memory, or action-journal path is configured. Core audit/action history is bounded in memory. |

Shared-core/Notifications initialization must succeed before timer or note execution, including Setup's existing per-user `LyfeOS.Notifications` AUMID registration for the Windows toast backend. Launcher does not register that AUMID itself. Initialization failure is shown rather than claiming the action succeeded.

### Timer ownership and failure behavior

Clock timers fire only while Clock runs and ticks; Launcher does not become a background timer service. Clock currently has no single-instance mutex or cross-process clock locking. Before a timer write, Windows `SystemActions` therefore refuses to proceed if it finds Clock's `LyfeOS.Clock.Window` or the legacy combined app's `LyfeOSDailyWindow` window. The error explicitly says that no timer was created. The owner must keep both closed until the save/open sequence finishes; a separate Clock CLI process can still race the file, so this guard is not a lock.

If Launcher saves the timer but Clock's stable launcher subsequently fails to open, Launcher warns that the timer **was already created**, replaces the selected action with a non-retryable inline item, and tells the owner to open Clock manually rather than entering the same timer again. This warning path has not run on Windows.

### JARVIS confirmation and permissions

A pending Core turn produces clickable Yes/No items. While that pending id is present, typed `yes`/`oui` and `no`/`non` produce the same confirmation targets. Activation calls only `JarvisCore::confirm(id, ...)` or `JarvisCore::deny(id)`; wrong, consumed, and replayed ids return Core errors and do not execute the action. A successful turn clears Launcher's pending id. Escape hides Launcher but does not deny the Core action; Core's existing confirmation timeout still applies.

`jarvis_enable_write` and `jarvis_enable_launch` default to false and `jarvis_allow_roots` defaults to empty. Write/launch also requires an appropriate allowed root and Core's pending confirmation. The Windows adapter supplies `NativeLauncher` but leaves Search and Monitor adapters unavailable. No Full Access setting is exposed. Configuration is read at startup, so permission changes require a Launcher restart.

## Query and recent behavior

- Empty query returns today items first, then existing recent items, then alphabetized Windows and Setup apps, deduplicated by stable id and truncated to the grid limit. Recent targets that no longer exist are omitted.
- Typed query combines ranked today items, Search hits, and locally fuzzy-scored Setup apps unless a quick action matches first. Exact and prefix matches outrank subsequence matches; every whitespace-separated term must match the title or keywords. Today items receive a small ranking boost.
- A recent id receives a small ranking boost. Results are deduplicated and truncated.
- Recents are recorded only after successful ordinary `ShellExecuteW` activation, newest first, with duplicate ids removed. Inline items, action ids, timers, notes, calculator answers, JARVIS turns/confirmations, and the `shot` action are excluded even if their target is a path.
- `%APPDATA%\LyfeOS\Launcher\recents.json` uses format `launcher-recents-v1`, is capped at 64 KiB on load, and stores eligible item metadata and paths locally. Invalid, oversized, or action-shaped entries are ignored rather than crashing startup or reintroducing quick-action text.
- `launcher.exe --clear-recents` writes an empty bounded history and exits. Set `recent_limit` to `0` to disable future recording.

The recent file is a small direct JSON write, not an atomic or power-loss-journalled store. An interrupted write can invalidate the history, which then loads as empty; app launches and user files are not affected. Atomic replacement is a later hardening item, not a claim made here.

## Configuration

`%APPDATA%\LyfeOS\Launcher\config.json` is optional. Missing fields use defaults; unknown fields, invalid hotkeys, relative JARVIS roots, more than 16 roots, and files over 16 KiB are errors rather than silently ignored.

```json
{
  "hotkey": "Ctrl+Space",
  "recent_limit": 8,
  "result_limit": 20,
  "grid_limit": 96,
  "file_search": true,
  "scan_budget_ms": 150,
  "jarvis_allow_roots": [],
  "jarvis_enable_write": false,
  "jarvis_enable_launch": false
}
```

Limits are clamped to recent 0–32, results 1–50, grid 1–200, and scan budget 50–1000 ms. JARVIS roots must be absolute, are sorted/deduplicated, and are capped at 16. Hotkeys require Ctrl or Alt, one non-modifier key, and no duplicate components. Letters, digits, function keys F1–F24, Space, Enter, Tab, editing keys, and arrows are supported. Windows-logo hotkeys are not accepted.

`launcher.exe --config PATH` selects another config file. `--show` explicitly opens the window once after startup; without it the process waits hidden for the hotkey.

## Focus, keyboard, and lifecycle

| Input | Behavior |
|---|---|
| Configured hotkey | Opens on the monitor containing the previous foreground window; presses again to hide. Focus is taken only for this explicit invocation. |
| Typing | Requeries synchronously. The rest of the best match's name shows after the typed letters, as a hint only. |
| Down from search | Moves focus to the first result. |
| Arrows | Left and Right move along the row, Down goes to the small results or the next ones, Up goes back, and from the logos to the event in the search bar. With text typed, Left and Right in the search line move the text cursor. |
| Tab | Switches between search and results. |
| Enter / click | Activates the selected path or quick action. Inline calculator answers do nothing further; note/JARVIS responses replace the result list. |
| Esc | Hides the window and attempts to restore the previous foreground window. The hidden hotkey process and any Core pending timeout remain alive. |
| Focus loss | Hides without calling `SetForegroundWindow`, avoiding a focus-fighting loop. |
| Ctrl+Q / Alt+F4 | Hides, destroys the window, unregisters the hotkey, and exits. |

A per-user `Local\LyfeOS.Launcher` mutex prevents two hotkey owners. A second explicit launch posts a show message to the existing window. The message loop blocks in `GetMessageW` while hidden; Launcher adds no timers, render callbacks, or animations. Clock and Calendar own their independent ticks after they open.

During path activation, blur dismissal is suppressed until `ShellExecuteW` returns. Successful path activation hides without restoring the old window so the newly opened app can take focus. Action-result list replacement suppresses the edit control's change notification, clears the query without triggering a requery, and returns focus to the edit control so `yes`/`no` can be typed. Failed actions keep Launcher open and show an error; message-box activation is guarded against blur dismissal. These focus paths need physical owner testing.

## Visual design and accessibility

- Solid Paper surface, Ink text, Cobalt accents, and Slate secondary text from the shared design tokens.
- No DWM blur, acrylic, live shader, or continuous animation. The surfaces are solid; only the shadow behind them is see-through.
- Every LyfeOS app shows its own logo, drawn in memory at 16 and 32 pixels from the SVG text files in `crates/design-tokens/art/logos`. Files, folders, open windows and other apps have a logo each. A LyfeOS part without one shows the plum blossom. There are no third-party assets.
- Per-monitor DPI v2, monitor work-area placement, DPI-scaled controls and fonts, and suggested-rectangle handling on `WM_DPICHANGED`.
- Standard edit/list-view controls provide keyboard focus, selection, and platform accessibility. High contrast switches text and surfaces to system colors. Icons remain decorative and every item also has a text label.
- There is no reduced-motion setting because there is no animation to reduce.

Narrator announcements, visible focus, 100%/200% DPI, high-contrast transitions, keyboard-only use, and focus restoration are **not verified** until the owner test runs on Windows.

## Privacy, safety, and reversibility

Launcher reads user-selected local app/file locations and writes its small config/recents files under `%APPDATA%\LyfeOS\Launcher`. The shared core intentionally writes timer state to `clock.json` and note text to the chosen sticky-note file. Approved JARVIS write/launch actions can affect only the owner's explicitly allowed roots and still require Core confirmation. Launcher configures no cloud fallback, model provider, telemetry, crash reporting, persistent JARVIS memory, or JARVIS action-journal path. Quick-action prompts and responses are not copied to Launcher recents or query logs; note text and timer labels persist only because the owner activated those quick actions.

To reverse the feature:

1. Press Ctrl+Q or Alt+F4 in Launcher, or end `launcher.exe` in Task Manager. Exiting unregisters the hotkey and closes the per-user mutex.
2. Run `launcher.exe --clear-recents` if desired.
3. Delete `%APPDATA%\LyfeOS\Launcher\config.json` and `recents.json` to remove Launcher's settings and history. Deleting config also removes JARVIS opt-ins; otherwise set both flags to false and empty the roots.
4. Remove only test notes/timers/files/folders created during owner testing through the new apps or the filesystem. Do not delete real notes or clock history as part of Launcher rollback.
5. Remove the per-user Launcher executable through the same Setup/module process used to install it. Launcher creates no shell or registry registration; Setup owns any app/AUMID registration and its own rollback.

Windows Defender, Windows Update, Secure Boot, TPM, drivers, Store, Xbox/Game Pass, and anti-cheat components are not touched.

## Verification and known limits

Locally completed on Linux:

- `rustfmt` scoped to Launcher sources: clean.
- `cargo test --locked`: 20 integration tests passed across quick actions and shared today results.
- `cargo clippy --locked --all-targets -- -D warnings`, with and without default features: passed.
- `cargo check --locked --all-targets --target x86_64-pc-windows-msvc`: passed as a compile check only.
- `cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings`: passed; this is still not a Windows runtime result.

Tests cover hotkey validation and reserved shortcuts, config bounds and malformed input, fuzzy matching, Setup release switches and stable targets, broken/symlinked installs, persistent bounded recents and action-entry filtering, home/query merging, file-search toggling, original icons, inline calculator precedence, timer install gating and real shared clock persistence, real shared note creation, Screenshot targeting, JARVIS approve/deny/wrong-id/replay behavior, default-deny launch policy, recents exclusion using fake notification/tool backends, fake and real `TodayProvider` ranking, zone-sensitive shared results, separate Calendar/Clock activation targets, and visible adapter-error fallback. Linux and MSVC `--no-default-features` checks cover building without the today adapter.

Not verified or not implemented:

- Nothing ran on Windows. No Windows binary was linked or executed here.
- Real Start Menu shortcuts, Setup installations, file scanning, Workspaces, JARVIS, global hotkeys, focus restoration, Narrator, high contrast, DPI, toast registration/delivery, timer firing, Screenshot hosting, and shell activation need the owner test.
- The running-Clock/legacy-Daily window guards and post-save open-failure warning have only been compile-checked. Clock has no cross-process clock lock, so a separate CLI/window race remains possible.
- JARVIS write/launch opt-ins and their physical effects are not tested. No live model, voice, microphone, or Full Access path is enabled.
- Query and Core work are synchronous on the UI thread. The 150 ms scanner budget limits one provider operation but does not bound total input-to-paint latency; no performance baseline or memory measurement exists.
- Saved Workspace layouts are not listed or applied, Screenshot is not automatically captured, and JARVIS live voice is not enabled.
- Today results open Calendar or Clock generally, not a specific event or alarm. Launcher does not deliver reminders, and Calendar shows text agendas rather than a graphical month grid.
- Recent writes are not atomic and there is no cross-process recent-history coordination; the single-instance mutex covers the normal Launcher UI only. A persistence failure does not block activation and may leave history only in memory or invalidated on disk.
- No screenshots, working-set measurements, cold-open timings, or anti-cheat/game compatibility claims are made.

See [OWNER-TEST.md](OWNER-TEST.md) for the physical verification and rollback checklist. Exact crate versions, licenses, upstreams, and scope are in [apps/launcher/SBOM.md](../../apps/launcher/SBOM.md) and [docs/THIRD_PARTY.md](../THIRD_PARTY.md).
