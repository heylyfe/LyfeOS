# Workspaces (P2): design

FancyZones-inspired multi-monitor window layouts. Code: `apps/workspaces` (`workspaces-core` library crate), with the normal-user window in `apps/workspaces/app`.

## Scope (v1)
- Layouts: grid (1-16 x 1-16) and custom zones, as fractions of a monitor's work area, with a gap in logical pixels.
- Workspace: a named TOML file with monitor slots (by stable device path, each with a layout) and rules (app -> slot + zone).
- Apply on explicit user action (a button, or a hotkey the app registers with `RegisterHotKey`), or, for workspaces with `auto_apply = true`, when the set of connected monitors changes (round 2).
- Dry run (`plan`), undo (`ApplyReport.undo`, `History`), save current arrangement (`capture`), off-screen rescue (`rescue_offscreen`), per-project activation (`Project`) (round 2).
- Verified results: every moved window is re-read and reported as placed, elsewhere, refused, closed, skipped or failed.
- Monitor topology changes: a missing monitor maps to the closest connected one; when it returns, the next apply restores.

## Window

`workspaces-app` stores one TOML file per setup in `%LOCALAPPDATA%\LyfeOS\Workspaces`. Setup cards apply on one click or Enter; arrow keys only select. The same window creates, renames, edits and deletes setups, captures the current windows into the selected setup (excluding the Workspaces window itself), and undoes an apply through the core `History`. A scrollable results view reports every placed, skipped or failed window. Files are validated as a set and replaced atomically. The window uses `design_tokens::ui` and `IconKind::Workspaces`, needs no administrator rights, and adds no hotkeys, auto-apply, hooks or background work. Setup installs it as the `workspaces` component through `scripts/build-pack.ps1`.

[OFFSCREEN preview, not a Windows runtime capture](window-preview.svg).

## Non-goals (v1)
- Drag-to-snap, Shift-drag overlays, low-level mouse or keyboard hooks, DLL injection, WinEvent hooks into other processes.
- Automatic placement when a window opens (needs an always-on window hook; candidate for an opt-in later, see RESEARCH.md).
- Launching apps that are not running (Terminal or Setup adapters, through `Project`).
- Visual drag-and-drop layout editing (the window edits the existing TOML contract as text).
- **Future decision, not built:** separate desktops (Windows virtual desktops) and isolated graphical sessions. These are different ideas from layouts (ROADMAP.md) and need their own design; the Sandbox design covers isolation.

## Data model
| Type | Meaning |
|---|---|
| `Rect` | Physical pixels, Win32 `RECT` style. |
| `ZoneFrac` | `left/top/right/bottom` fractions 0..1. Edges, not sizes, so shared edges round to the same pixel. |
| `Layout` | `grid {columns, rows, gap}` or `custom {zones, gap}`. |
| `Workspace` | `name`, optional `hotkey`, `monitors: [MonitorSlot]`, `rules: [Rule]`. |
| `MonitorSlot` | `id` label, `device_path`, optional `last_work_area`, `layout`. |
| `Rule` | `exe` (full path, or file name only), optional `class` (exact) and `title` (`*`/`?` wildcard), `monitor` slot id, `zone` index. First match wins. |

Validation on load names the bad rule or monitor: unknown slot, zone out of range, duplicate slot id, invalid layout, empty exe, bad hotkey, unknown TOML keys.

### Geometry
Zone edges are rounded to pixels first, then each zone is inset by half the gap on every side (gap scaled by `dpi / 96`). Neighbours are exactly one gap apart, the outer margin is half a gap, and a gapless grid covers the work area with no holes. Rotated monitors need nothing special: Windows reports their work area already rotated. Property tests (seeded generator, 13 000 random cases) check no overlap, exact gaps and full coverage.

### Round 2 additions
| Type | Meaning |
|---|---|
| `Plan` / `PlannedMove` | What apply would do; `execute(plan)` does it. Automation shows the plan as its dry run. |
| `Snapshot` / `History` | Frames and min/max state before an apply; restore is verified. In memory only (window handles do not survive a restart). |
| `capture(...) -> Workspace` | Current arrangement as a workspace file. |
| `pick_workspace`, `TopologyWatcher` | Which `auto_apply` workspace fits the connected monitors; debounce (1.5 s stable) fed by `WM_DISPLAYCHANGE` in the app, no polling. |
| `is_offscreen`, `rescue_offscreen` | A window is off-screen when no monitor's work area shows 64 x 32 logical px of its title strip. Rescue centres it on the primary work area, shrunk to fit. |
| `Project` | `workspace` + optional `terminal_session` + `audio_preset`. `TerminalSessions` and `AudioPresets` traits are implemented by adapters in those apps, so this crate depends on neither. Steps run layout, terminal, audio; each reports `Done`, `Failed`, `NotConnected` or `NotUsed`. |
| `Workspace::validate_set` | Unique names, no hotkey used twice (`Ctrl+Alt+1` = `alt+ctrl+1`). Device paths must be non-empty and unique within a workspace. |

### Round 3 additions
| Type | Meaning |
|---|---|
| `game_pause` / `PauseReason` | Game-safe mode. Paused when a D3D exclusive-fullscreen app runs, a fullscreen window comes from a game folder, or the window in front is fullscreen (borderless games, videos). `label()` gives the badge text ("Paused for game: game.exe"). Apply, snap, rescue, undo, auto-apply and the context switch all check it first and do nothing while paused. Minimised games and background fullscreen videos do not pause. |
| `snap_focused` / `smart_zone` / `WindowKind` | A hotkey moves the focused window one zone left, right, up or down, crossing to the next monitor at the edge. When several zones qualify, the app kind decides: browsers take the widest, editors the largest, terminals the tallest and narrowest, chat and media the smallest. Same checks and undo as apply. |
| `Project` (context switch) | One action: layout, then terminal session, then folders (`FolderOpener`, an Explorer adapter), then audio preset, then an optional Echo desktop-agent task (`DesktopAgent`, `EchoAgent`; see [ECHO.md](ECHO.md)). Paused while a game runs, because launching apps would steal focus. |
| `HeadlessDesktop`, `Monitor::virtual_screen`, `HeadlessDesktop::mirror` | The engine with no real display: tests, previews, dry runs, and planning for a screen that is not connected (`virtual:` device paths never match a real monitor). |
| `layout_preview`, `MotionSpec` | Animation model; spec in [ANIMATION.md](ANIMATION.md). |

### Decision: "headless or on a virtual screen"
Workspaces never moves a window to another desktop, session or screen that the user can't see. Options considered:
| Option | Verdict |
|---|---|
| Windows virtual desktops (Task View) | Rejected. The documented `IVirtualDesktopManager` can only move a process's *own* windows; moving other apps needs undocumented COM that breaks between Windows builds (RESEARCH.md). It is also not isolation: same session, same input, same clipboard. |
| A separate Win32 desktop object (`CreateDesktop`) in the user's session | Not in Workspaces. Moving an existing window between desktops is impossible (a window belongs to its thread's desktop). Only processes started there run there, which is a launch decision, not a layout one. |
| Virtual display driver (IddCx) | Rejected, matching the Sandbox design (docs/sandbox/ARCHITECTURE.md §5.1, A-11): a virtual monitor is part of the same desktop, so it is visual only, needs a driver, and some anti-cheat reacts to virtual display devices. |
| **Chosen:** agent and sandbox windows run headless inside Sandbox's own non-interactive window station (Sandbox Tier 1, PR #40/#47). They never appear on Marie's desktop, so Workspaces can't and doesn't touch them. Workspaces itself is headless-capable: `HeadlessDesktop` runs the same engine with virtual screens for tests, previews and dry runs. A future Sandbox viewer window is a normal window, so a Workspaces rule can place it on a secondary monitor. |

## Windows APIs (documented only)
| Need | API |
|---|---|
| Monitors | `EnumDisplayMonitors`, `GetMonitorInfoW` (work area, GDI name), `GetDpiForMonitor` (effective DPI) |
| Stable monitor id | `QueryDisplayConfig` + `DisplayConfigGetDeviceInfo` (source GDI name -> target `monitorDevicePath`) |
| Windows | `EnumWindows`, `IsWindowVisible`, `GetWindow(GW_OWNER)`, `GetWindowLongPtrW`, `GetClassNameW`, `GetWindowTextW`, `DwmGetWindowAttribute` (`DWMWA_EXTENDED_FRAME_BOUNDS`, `DWMWA_CLOAKED`), `MonitorFromWindow` |
| Process identity | `GetWindowThreadProcessId`, `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)`, `QueryFullProcessImageNameW`, `OpenProcessToken` + `GetTokenInformation(TokenElevation)` |
| Moving | `GetWindowPlacement` / `SetWindowPlacement` (restore min/max), `GetWindowRect`, `SetWindowPos(SWP_NOZORDER|SWP_NOACTIVATE)` |
| Games | `SHQueryUserNotificationState` (`QUNS_RUNNING_D3D_FULL_SCREEN`) |
| Hotkey | `RegisterHotKey` / `UnregisterHotKey` (thread-bound guard) |
| Focused window (round 3) | `GetForegroundWindow` |
| Window state, hung apps (round 2) | `IsIconic`, `IsZoomed`, `IsHungAppWindow`, `SetWindowPlacement` (`SW_SHOWMAXIMIZED`, `SW_SHOWMINNOACTIVE`, `SW_SHOWNORMAL`) |

Every backend call runs under `SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2)` so all rectangles are physical pixels. Zones are the visible frame; the backend adds back the invisible resize borders before `SetWindowPos`.

## Game and anti-cheat safety
- If a Direct3D exclusive-fullscreen app is running, apply does nothing and says so.
- Fullscreen windows (no caption, covering their monitor) are skipped.
- Game-safe mode (round 3) pauses every action; see "Round 3 additions".
- Hung windows are skipped (`IsHungAppWindow`): moving them could block the caller.
- Auto-apply on a monitor change goes through the same checks, so a running fullscreen game blocks it too.
- Elevated windows are skipped (UIPI would refuse); if the process cannot be queried at all it is treated as elevated.
- A shipped deny list (`DenyList::default()`) skips anti-cheat services (EAC, BattlEye, Vanguard, FACEIT, ...), launchers (Steam, Epic, Battle.net, Riot, EA, Ubisoft, GOG, Xbox, Rockstar) and anything under common game folders (`steamapps\common`, `Epic Games`, `XboxGames`, ...). The deny list wins over a user rule.
- No hooks, no injection, no reading other processes' memory. Only window-manager calls any app can make.

## Failure handling
| Situation | Result |
|---|---|
| Window closes mid-apply | `WindowClosed`, others continue |
| App enforces a minimum size / moves itself | `Elsewhere { wanted, actual }` with the re-read rectangle |
| Crossing to a monitor with other DPI | one retry, then `Placed` or `Elsewhere` |
| Access denied | `Refused` |
| Monitor missing at start | `remaps` lists slot -> stand-in monitor |
| Monitor added/removed during apply | `topology_changed = true`; re-apply |
| No monitor / layout too small for the monitor | error, nothing moved |

Success is never taken from a return code: `Placed` means the re-read frame is within 2 px of the zone on every edge.

## Performance budget
- Idle: zero. No thread, timer, hook or polling loop; the crate does nothing until called. Auto-apply is driven by the app's `WM_DISPLAYCHANGE` message plus one settle timer.
- Apply: one window enumeration plus two calls per matching window. Target under 100 ms for 30 matching windows, excluding the apps' own repaint. Not yet measured on hardware.
- Memory: proportional to the number of windows; well under 1 MiB.

## Test plan
- Round 2: hostile configs (NaN/inf zones, overflowing numbers, unknown layout kinds, empty or duplicate device paths, bad hotkeys, binary garbage), 100 kB strings and 10 000 rules, and seeded fuzzing: 2 000 random topologies with unplugs mid-apply and misbehaving windows (checks every matching window is reported once, `Placed` equals the real frame, undo restores), 5 000 resolve runs, 2 000 rescue runs.
- Linux (`cargo test`): layout properties, TOML validation, and `FakeDesktop` scenarios: window closes mid-apply, minimum size, DPI rescale retry, refused/elevated/fullscreen/deny-listed windows, exclusive-fullscreen block, missing monitor remap and restore, monitor unplugged mid-apply, mixed DPI, rotated monitor.
- Windows compile check: `cargo check --target x86_64-pc-windows-msvc --all-targets`.
- Owner hardware test: [OWNER-TEST.md](OWNER-TEST.md). No Windows runtime, multi-monitor or game result is claimed until it is run.

Comparison with FancyZones, Snap Layouts, komorebi, GlazeWM, AquaSnap and virtual-desktop tools: [RESEARCH.md](RESEARCH.md).

## Upstream record: PowerToys FancyZones
- URL: https://github.com/microsoft/PowerToys (FancyZones under `src/modules/fancyzones`)
- Commit consulted: `956d363754a5f3b2fb8bc5a2fdcc3c41fe4c0707` (main, 2026-12-20)
- Licence: MIT. Obligations if code is ever copied: keep the copyright and MIT notice. No code was copied; only the idea (zones as fractions, grid/canvas layouts, gaps, per-monitor layouts) is reused, so there are no notice obligations today.
- Why build our own: FancyZones is C++ inside the PowerToys runner and relies on system-wide hooks for drag-to-snap, which v1 deliberately avoids. Workspaces needs a small Rust library with a testable engine, explicit apply, game safety and verified results that other LyfeOS apps can call. Forking would bring the whole PowerToys runner and settings stack.

## Dependencies
`serde` 1.0.230 and `toml` 0.9.12 (both MIT OR Apache-2.0); on Windows `windows` 0.101.0 (MIT OR Apache-2.0). Full resolved list: docs/THIRD_PARTY.md, "apps/workspaces".
