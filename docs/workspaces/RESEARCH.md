# Workspaces: research (round 2, 2026-12-20)

How other tools handle layouts, monitor changes, hotkeys and games, and what LyfeOS copies or skips. Versions are the latest tags on 2026-12-20. Nothing below was copied as code; only ideas.

## Sources

| Tool | URL | Version / commit | Licence | Use for us |
|---|---|---|---|---|
| PowerToys FancyZones + Workspaces | https://github.com/microsoft/PowerToys | tag `v0.103.3501`, main `956d3637` | MIT | Ideas; code could be reused with the MIT notice, but none is |
| Windows 11 Snap Layouts / Snap Groups | built into Windows; https://learn.microsoft.com/windows-hardware/design/device-experiences/windows-11-ultimate-desktop | Windows 11 | Proprietary (part of Windows) | Coexist, never replace |
| komorebi | https://github.com/LGUG2Z/komorebi | tag `v0.1.41`, master `72aa4c97` | Komorebi License 2.0 (source-available: personal use, no redistribution of derived works, paid licence for work use) | Ideas only; code must not be used |
| GlazeWM | https://github.com/glzr-io/glazewm | tag `v3.10.1`, main `5709ad0a` | GPL-3.0 | Ideas only; GPL stays out of the main binary |
| AquaSnap | https://www.nurgo-software.com (Nurgo Software) | 1.24.1 | Proprietary (free personal, paid Professional) | Ideas only |
| VirtualDesktopAccessor | https://github.com/Ciantic/VirtualDesktopAccessor | tag `2024-12-16-windows11`, `ceb64884` | MIT | Shows the cost of undocumented APIs |
| MScholtes VirtualDesktop | https://github.com/MScholtes/VirtualDesktop | tag `V1.21`, `a725cbd3` | MIT | Same |
| Documented virtual desktop API | https://learn.microsoft.com/windows/win32/api/shobjidl_core/nn-shobjidl_core-ivirtualdesktopmanager | Windows 10+ | Windows SDK | The only virtual-desktop API we may use |

## What each does

**FancyZones (PowerToys).** Per-monitor zone layouts from templates (columns, rows, grid, priority grid) or a free canvas, with spacing. Shift-drag snapping works by watching every window move system-wide (hooks). Win+Ctrl+Alt+number switches layouts; an option overrides Win+arrows to move the focused window between zones. Remembers each app's last zone and can move new windows there. Has an excluded-apps list. It keeps zone history per monitor (and per virtual desktop), so plugging a monitor back in restores its layout.

**PowerToys Workspaces** (since 0.84). Captures the running apps and their positions on every monitor into a named workspace. Launching it starts missing apps with saved arguments and moves windows that are already open. Each workspace can get a desktop shortcut.

**Windows Snap Layouts / Snap Groups.** Built in: hover the maximise button or press Win+Z, pick a layout; snapped sets come back as a group from the taskbar. Settings > System > Display > Multiple displays has "Remember window locations based on monitor connection" and "Minimize windows when a monitor is disconnected". So Windows already moves windows back when a monitor returns.

**komorebi.** Rust tiling window manager. It watches windows with WinEvent hooks and has no built-in hotkeys: whkd or AutoHotkey send commands to its CLI. Per-monitor workspaces. Rules (ignore, float, manage, workspace) match exe, class or title with strategies such as equals, starts with, contains or regex. Monitors are told apart by hardware ids rather than index. Its docs describe restoring a reconnected monitor's workspaces; we did not check that in code.

**GlazeWM.** Rust i3-style tiling manager (GPL-3.0). Workspaces are predefined and can be bound to a monitor *by index* (0 = leftmost). Keybindings run command lists and support binding modes. Window rules match process, class or title and can ignore or float windows. Fullscreen behaviour is configurable.

**AquaSnap.** Drag-based snapping, docking, stretching and tiling, plus keyboard shortcuts. It hooks window dragging. Closed source.

**Virtual desktop managers.** Windows documents only `IVirtualDesktopManager`: is a window on the current desktop, which desktop is it on, and move *your own* window. Switching, creating or moving other apps' windows between desktops needs the undocumented `IVirtualDesktopManagerInternal`. VirtualDesktopAccessor ships a new build for each Windows release because those interfaces change.

## Copy (built in round 2)

| Idea | From | LyfeOS version |
|---|---|---|
| Layout follows the monitor set | FancyZones, komorebi | `pick_workspace` chooses the `auto_apply` workspace that best fits the connected device paths. `TopologyWatcher` waits until the set is stable for 1.5 s, because docks fire several changes. Off by default, because Windows already restores positions on reconnect and the two would fight. |
| Monitors by hardware id, never index | komorebi (GlazeWM's index binding breaks when cables swap) | Already in round 1: `monitorDevicePath`. |
| Save the current arrangement | PowerToys Workspaces | `capture` writes a workspace: one slot per monitor and one rule per app at its nearest zone. |
| Undo | None of them do this well | `ApplyReport.undo` plus `History` (10 deep) restore frames and the maximised/minimised state, verified. |
| Off-screen rescue | Common complaint in all of them after unplugging | `rescue_offscreen` finds windows whose title bar cannot be grabbed and centres them on the primary monitor. |
| Per-project setups | PowerToys Workspaces launching apps | `Project` = workspace + Terminal session + Audio preset. Terminal and Audio plug in through traits. `preview` is the dry run Automation needs. |
| Skip hung apps | Lesson from hook-based managers freezing | `IsHungAppWindow` -> `Skipped(NotResponding)`. |

## Skip

| Idea | Why |
|---|---|
| Drag-to-snap (FancyZones, AquaSnap) | Needs system-wide hooks on window dragging. Input hooks can add lag and are what anti-cheat looks for. |
| WinEvent hooks to react to every new window (komorebi, GlazeWM, FancyZones "move new windows") | Always-on watching of every window. Could be an opt-in later with its own performance budget. |
| Full tiling (komorebi, GlazeWM) | A different product. LyfeOS keeps floating windows and arranges them on request. |
| Switching or creating virtual desktops | Undocumented COM that breaks with Windows updates. Our enumeration already skips cloaked windows on other desktops. |
| Regex rule matching (komorebi, GlazeWM) | `*`/`?` wildcards cover real titles without a regex dependency or catastrophic patterns. |
| Launching missing apps (PowerToys Workspaces) | Belongs to Terminal (sessions) and Setup (app locations). The project trait is where it plugs in. |
| Replacing Snap Layouts | Windows' own feature stays. LyfeOS never changes its settings. |

## Next candidates (not built)
1. Move the focused window to the neighbouring zone with a hotkey (FancyZones' Win+arrow override, but on our own hotkey). Needs `GetForegroundWindow` and a direction search over zones.
2. Opt-in "place new windows in their zone" using `SetWinEventHook(EVENT_OBJECT_SHOW, WINEVENT_OUTOFCONTEXT)`. Out-of-context means no injection. Needs a performance budget and a game check before it ships.
3. Per-virtual-desktop layouts using only the documented `GetWindowDesktopId`.
