# Workspaces (P2): design

FancyZones-inspired multi-monitor window layouts. Code: `apps/workspaces` (`workspaces-core` library crate).

## Scope (v1)
- Layouts: grid (1-16 x 1-16) and custom zones, as fractions of a monitor's work area, with a gap in logical pixels.
- Workspace: a named TOML file with monitor slots (by stable device path, each with a layout) and rules (app -> slot + zone).
- Apply on explicit user action only (a button, or a hotkey the app registers with `RegisterHotKey`).
- Verified results: every moved window is re-read and reported as placed, elsewhere, refused, closed, skipped or failed.
- Monitor topology changes: a missing monitor maps to the closest connected one; when it returns, the next apply restores.

## Non-goals (v1)
- Drag-to-snap, Shift-drag overlays, low-level mouse or keyboard hooks, DLL injection, WinEvent hooks into other processes.
- Automatic re-apply when a window opens or a monitor is plugged in (needs an event design; would be opt-in).
- Launching apps that are not running.
- Layout editor UI (the TOML format is the contract a later UI writes).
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

Every backend call runs under `SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2)` so all rectangles are physical pixels. Zones are the visible frame; the backend adds back the invisible resize borders before `SetWindowPos`.

## Game and anti-cheat safety
- If a Direct3D exclusive-fullscreen app is running, apply does nothing and says so.
- Fullscreen windows (no caption, covering their monitor) are skipped.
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
- Idle: zero. No thread, timer, hook or polling loop; the crate does nothing until `apply` is called.
- Apply: one window enumeration plus two calls per matching window. Target under 100 ms for 30 matching windows, excluding the apps' own repaint. Not yet measured on hardware.
- Memory: proportional to the number of windows; well under 1 MiB.

## Test plan
- Linux (`cargo test`): layout properties, TOML validation, and `FakeDesktop` scenarios: window closes mid-apply, minimum size, DPI rescale retry, refused/elevated/fullscreen/deny-listed windows, exclusive-fullscreen block, missing monitor remap and restore, monitor unplugged mid-apply, mixed DPI, rotated monitor.
- Windows compile check: `cargo check --target x86_64-pc-windows-msvc --all-targets`.
- Owner hardware test: [OWNER-TEST.md](OWNER-TEST.md). No Windows runtime, multi-monitor or game result is claimed until it is run.

## Upstream record: PowerToys FancyZones
- URL: https://github.com/microsoft/PowerToys (FancyZones under `src/modules/fancyzones`)
- Commit consulted: `956d363754a5f3b2fb8bc5a2fdcc3c41fe4c0707` (main, 2026-12-20)
- Licence: MIT. Obligations if code is ever copied: keep the copyright and MIT notice. No code was copied; only the idea (zones as fractions, grid/canvas layouts, gaps, per-monitor layouts) is reused, so there are no notice obligations today.
- Why build our own: FancyZones is C++ inside the PowerToys runner and depends on a global low-level mouse hook and WinEvent hooks for drag-to-snap, which v1 deliberately avoids. Workspaces needs a small Rust library with a testable engine, explicit apply, game safety and verified results that other LyfeOS apps can call. Forking would bring the whole PowerToys runner and settings stack.

## Dependencies
`serde` 1.0.230 and `toml` 0.9.12 (both MIT OR Apache-2.0); on Windows `windows` 0.101.0 (MIT OR Apache-2.0). Full resolved list: docs/THIRD_PARTY.md, "apps/workspaces".
