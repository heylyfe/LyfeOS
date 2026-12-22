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

`workspaces-app` (Setup id `workspaces`) shows every setup as a card with a small map of its windows, and has tabs for [parked windows](#parked-windows) and [chats with coding agents](#chats-with-coding-agents). For setups it has three pages:

- **Setups:** click a card, or press Enter on it, to open it. The dots on a card, or Edit, change it. "Save open windows" makes a new setup without the Workspaces window itself.
- **Edit:** name, the saved apps (take one out, or give it a file, folder or web page to open), "Where I left off", web pages, folders and files that open too, two switches (start closed apps, minimise all other windows), "Use my open windows" and Delete.
- **Opening:** one line for each thing with its result: already open, opened, or why not. "Try again" repeats only the chosen one. Undo puts back every window that was moved or minimised.

Files, shared with Control Centre through `saved.rs`:

| File | Holds |
|---|---|
| `%APPDATA%\LyfeOS\Workspaces\*.toml` | The layout: screens, zones, apps |
| `%APPDATA%\LyfeOS\Workspaces\Projects\*.toml` | What else opens (`Project`), under the same file name. Not written when there is nothing to keep |
| `%USERPROFILE%\Documents\LyfeOS Notes\Projects\*.md` | The project's note in Notepad's folder. Its first line is "Where I left off" on the card. Made only when you write that line or press Open note; it stays when a setup is deleted |

### Opening a setup (`open.rs`)

1. Stop if a game is running.
2. Minimise the other windows, only if the setup says so. Nothing is ever closed.
3. Put the windows that are open already in their places.
4. Start what is missing, then folders, files and web pages. One failure does not stop the rest.
5. For 20 seconds at most, look four times a second for new windows, and place each one when it appears. It goes on for two seconds after the last one, because some apps show a splash screen first. Then it stops watching. There is no hook and nothing in the background.

Safety: only whole local paths to `.exe` files start, straight from the process call and never through a shell; Store apps start by their id. Nothing is started as administrator. File types that can run code are refused (`AssocIsDangerous`). Web pages must be `http` or `https` and open in one new Brave window. Games, launchers and anti-cheat are never started, moved or minimised.

### Two windows of one app

`capture` saves one place for each window. Titles tell them apart when they still match; otherwise windows and places are paired in order, so two browser windows can swap. Extra windows stay where they are. If an app has one saved place, all its windows go there. Window classes that change with every start (WPF and Windows Forms) are not saved.

### Open by name

`workspaces.exe --open "name"` opens a setup, in the window that is open already if there is one. Launcher finds setups by name. JARVIS understands "open setup coding" and "open my coding setup", and asks first every time, in Full Access too.

### Hotkeys and Helper

A setup can have a hotkey, typed in its Edit page. Helper owns all hotkeys, so nothing else has to run: it reads them from the setup files, and Workspaces tells it when one changed. A key that another app has is left alone, and Helper's menu says so.

### Parked windows

`Ctrl+Alt+Down` (Helper) or "Park a window" sets a window aside; `Ctrl+Alt+Up` shows the parked ones as cards. Clicking one brings it back.

- A parked window is only minimised, so Windows itself knows its place and it is on the taskbar too. If Workspaces closes or crashes, nothing is lost. One that comes back from the taskbar leaves the list.
- What is kept: one small file for each in `%LOCALAPPDATA%\LyfeOS\Parked` with the window, its program, title and time.
- Cards show Windows' own live picture (`DwmRegisterThumbnail`), only while that tab is open. Windows may keep only a title bar of a minimised window; then the card shows the app's icon. No picture is ever saved.
- One whose chat needs you comes first.
- Games, launchers, fullscreen, administrator and untitled windows are left alone, and nothing is parked while a game runs.

### Picture in picture

"Keep in view" shows a live picture of a window in a small one that stays on top (`workspaces.exe --view`). It can be moved and sized, but not clicked through: a click brings the real window forward. It closes with the real window and hides while something fills the screen. A minimised window has no live picture, so the picture stands still then.

### Drop-down terminal

`Ctrl+Alt+Enter` (Helper) runs `wt -w _quake`, Windows Terminal's own drop-down window; the same key puts it away. It takes the top half of the screen and there is one. Windows gives that window no mark, so Helper knows it by its place: in front, at the top, as wide as the screen and not as high.

### Chats with coding agents

The tabs Chats, Working and Settled follow chats in Claude Code and Codex, wherever they run on this PC. The idea of settling a chat comes from [T3 Code](https://github.com/pingdotgg/t3code) (MIT; idea only, no code copied).

| Tab | Holds |
|---|---|
| Chats | Your turn: chats that need you first, then finished and failed ones |
| Working | Chats whose agent runs now. They go to Chats when they finish, fail or need you |
| Settled | Out of the way: settled by hand (with 5 seconds to undo) or after 7 quiet days. A new message brings one back. A chat that works or waits for you never settles |

Clicking a chat brings its window forward, or opens it again in a terminal (`claude --resume`, `codex resume`) when it was closed. Windows Terminal cannot be told which tab to show, so with several tabs only the window comes forward.

**How it knows.** The agents' own hooks, never the text in a terminal. The Agents page shows the exact line before a switch adds it to `%USERPROFILE%\.claude\settings.json` or `%USERPROFILE%\.codex\hooks.json`; switching off takes out only that line. A settings file that cannot be read is left alone. Codex runs a new hook only after you trust it with `/hooks`. The line starts `workspaces-hook.exe`, a copy in `%LOCALAPPDATA%\LyfeOS\Chats\bin`, because an update moves the app itself. Turn the agents off before you uninstall.

**What is kept.** One small file for each chat in `%LOCALAPPDATA%\LyfeOS\Chats`: the first line typed, what the agent asks, folder, state, and its process and window. Never commands or answers. Forgotten after 30 days, when Claude Code deletes the chat itself. Reports are untrusted: read up to 8 MB, ids checked, text cut to one plain line of 160 characters.

**"Needs you" cards.** When a chat asks for something, `workspaces-cards.exe` shows a card above the taskbar with agent, question, project and waiting time, at most three. Clicking jumps to the chat; the cross hides the card until it asks something else. It never answers, approves or takes the focus, shows nothing over a fullscreen app, and hides while that chat's window is in front. It ends by itself when no chat needs you, so nothing stays in the background.

**Known limits.** After you approve a long step, the chat says "Needs you" until that step ends, because the agents report no earlier event. Agents inside WSL are not followed.

## Non-goals (v1)
- Drag-to-snap, Shift-drag overlays, low-level mouse or keyboard hooks, DLL injection, WinEvent hooks into other processes.
- Automatic placement when a window opens (needs an always-on window hook; candidate for an opt-in later, see RESEARCH.md).
- Visual drag-and-drop layout editing: arrange the real windows and press "Use my open windows".
- Reading or saving browser tabs, and closing other apps.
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

## Review changes
A chat's card has a **Review** button, and the bottom row has the same for the keyboard. It starts the [Review](../review/DESIGN.md) app with the chat's folder. Both are left out when Review is not installed. Workspaces itself never starts Git.
