# Monitor · Argus tray and graph integration

Research for the P1 Monitor workstream ([ROADMAP.md](../../ROADMAP.md)) on 2026-12-19. This is an evaluation, not product integration; the P1 gate and [issue 3](https://github.com/heylyfe/LyfeOS/issues/3) scope still apply. Upstream: [Ray-lea/Argus](https://github.com/Ray-lea/Argus) v0.9.1 at [`6344fdefdf31cf0af6459530de81d8d256bf0b7c`](https://github.com/Ray-lea/Argus/tree/6344fdefdf31cf0af6459530de81d8d256bf0b7c), AGPL-3.0-or-later. See the [Argus audit](ARGUS_AUDIT.md) for licensing and launcher details.

## Decision

**Correction (2026-12-19):** one tray indicator is enough; its hover or right-click panel should carry temperatures plus CPU/GPU/RAM readings. The fork candidate in [FORK_CANDIDATE.md](FORK_CANDIDATE.md) adds those panel readings and exact 1/2/3/5-second intervals while keeping Argus's graphs and layout.

**Use Argus unchanged.** Its native tray, hover card, quick panel, desktop/taskbar monitors and predefined graph styles already provide live CPU, memory, GPU, network and (where supported) temperature monitoring, with click-to-open and configurable layouts. Preserving the exact familiar graph style and layout means not reimplementing them.

- **No companion prototype now.** The visual gaps are tray-icon metric variants and temperatures in the hover card; exact 3-second sampling is also unavailable (see below). Building a companion would duplicate existing UI and add resident overhead for little gain. The design below is contingency only, and only if the owner needs those readings at a glance.
- **Fork status:** superseded by [FORK_CANDIDATE.md](FORK_CANDIDATE.md). A local AGPL fork candidate now exists for exact 1/2/3/5-second intervals and tray temperature/GPU-memory readings; the AGPL options below still apply before any distribution.

## Native capabilities (verified)

Verified against [System Tray, Monitors, and Shortcuts](https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/resident-mode.md) at the pinned commit.

| Capability | Native behavior |
|---|---|
| Tray icon | App icon (default), Trend, Share, Number, or Runner (speed by CPU, color by memory). Configured on the Components page (Ctrl+7). |
| Hover card | On by default: live CPU, memory, GPU, network receive/send and click hints. Disabled, it falls back to a tooltip with CPU and memory. |
| Clicks | Left click shows or hides the window. Right click opens the quick panel by default. |
| Quick panel | 60-sample graph cards for CPU, memory, GPU and network, the three busiest processes, and Open, Pause, Tray settings and Exit. A conventional menu is selectable. |
| Desktop monitor | Off by default. Panel with List, Curves or Gauges styles, or a Strip. Selectable per-device readings include CPU, GPU, memory and disk temperatures where supported; memory temperature requires kernel sensors. |
| Taskbar monitor | Off by default. Same selectable readings with Labels, Curves, Capsules or Large figures styles. |
| Sampling | Refresh rate in the tray from 0.5 to 30 seconds (5 default). History and rules continue while hidden. Visible desktop or taskbar monitors and open hover cards or quick panels use the foreground refresh rate, normally one second. |
| Graphs | Predefined styles with configurable colors, thresholds, opacity and ordering. The pinned guide documents no arbitrary layout editor. |

## Genuine gaps

- The tray icon cannot independently show GPU, numeric RAM or temperature; it is CPU-centric with memory color only in the Runner style.
- The hover card and standard tooltip show usage but no temperatures.
- There is no documented tray style with multiple independently selectable numeric readings; Runner combines CPU speed with memory color only.
- Sampling cannot be set to exactly 3 seconds. Native choices are 0.5, 1, 2 and 5 seconds in the foreground, and 0.5, 1, 2, 5, 10 or 30 seconds minimized and in the tray.

None of these blocks the request. The desktop and taskbar monitors already show the missing readings, including temperatures where the hardware reports them.

## Sampling intervals and persistence

Requested: exactly 1, 2, 3 and 5 seconds, persisted, with a suggested 2-second default. Native Argus offers:

| Mode | Selectable | Default |
|---|---|---|
| Foreground | 0.5, 1, 2, 5 s | 1 s |
| Minimized | 0.5, 1, 2, 5, 10, 30 s | 5 s |
| Tray | 0.5, 1, 2, 5, 10, 30 s | 5 s |

- 1, 2 and 5 seconds are native in every mode. 3 seconds is unavailable: [background validation](https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/crates/argus-app/src/settings.rs) rejects 3000 ms and restores 5000 ms, and the [foreground selector](https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/src-gpui/src/frontend/pages/settings/data.rs) does not list it.
- **Recommendation:** use 2 seconds for foreground, minimized and tray. Accept 1 or 5 where 2 is unsuitable, and never silently substitute 2 seconds for a requested 3.
- **Persistence is Argus's own.** Foreground `interval` lives in `%APPDATA%\dev.argus.taskmanager\preferences.json`; `minimizedInterval` and `trayInterval` live in `settings.json`. The launcher stays stateless. Configure through Settings and Components so validation and migration run.
- **Sampling is not repaint.** Sampling acquires measurements and feeds history and rules; repainting displays cached samples. Hidden or minimized windows stop drawing and release renderer caches while sampling continues, and chart animation (Smooth, Balanced, Power saving, Off) is presentation only. Visible desktop or taskbar monitors and open hover cards or quick panels force foreground sampling. Pausing UI updates keeps five-second history and rule sampling, and the Runner icon animates independently at 25-500 ms.
- **No duplicate polling.** Argus is the sole collector. Its [opt-in MCP interface](https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/settings/ai-access.md) returns existing samples over stdio and a same-user pipe without triggering extra Windows sampling, but it needs a running instance, AI access and can expose process data. No documented lightweight snapshot subscription exists, so a companion would either duplicate collection or depend on MCP. Keep the native tray.

## Recommended configuration (Argus unchanged)

1. Start the verified portable copy with `tools\monitor\Start-Monitor.ps1 -Path <exe> -Launch` after reviewing the launcher's checks.
2. In Argus, open **Components** (Ctrl+7). Pick a tray icon style, keep the hover card, and set the tray and minimized refresh rates to 2 seconds where offered. Set the foreground interval on the data settings page.
3. Enable the **Taskbar monitor** or **Desktop monitor** for GPU, RAM and temperature readings. Choose only the readings you need, reorder them, and pick a familiar style. A visible monitor raises sampling to the foreground rate, so turn it off when idle.
4. Keep the privileged service, administrator startup, sign-in startup, kernel sensors, Task Manager replacement and AI access (MCP) off for this use. Memory temperature stays unavailable without kernel sensors.
5. Exit from the tray menu when finished. The launcher registers nothing and has no uninstall state.

## Contingency: optional tray companion (not implemented)

If the owner later needs configurable CPU/GPU/RAM/temperature readings in the tray icon itself, a small companion could be prototyped under `tools/monitor/tray/` with Rust, `tray-icon` and `windows-rs`:

| Module | Responsibility |
|---|---|
| `src/main.rs` | Tray icon, menu, event loop and exit |
| `src/sampler.rs` | Counter-provider trait and sampling scheduler |
| `src/windows.rs` | PDH, memory and optional CIM providers |
| `src/tooltip.rs` | Pure formatting and length limits |
| `src/config.rs` | Validated user settings |
| `src/launch.rs` | Integration with the verified launcher |
| `tests/sampling.rs` | Injected counters and a fake clock |

- **Metrics:** PDH CPU utilization, busiest GPU engine per adapter, physical memory, and temperatures only from sensors that reliably identify the component. Never infer CPU temperature from generic thermal zones. Show `N/A` for missing, denied or stale readings.
- **UI:** tray icon with tooltip and Open, Pause, Settings and Exit actions. Click-to-open targets Argus now and Monitor later. No overlays, drivers, elevation, service or automatic startup.
- **Config:** `%LOCALAPPDATA%\Monitor\tray.json`, default sampling every five seconds.
- **Tests:** scripted samples for warm-up, missing counters, permission failures, multiple GPUs, invalid values, recovery, tooltip truncation and pause/resume; launching mocked. DPI, contrast, Narrator and Explorer-restart recovery need a real Windows session.
- **Benchmark:** compare no companion, paused and active sampling at 1, 5 and 10 seconds. Use identical idle conditions, a two-minute warm-up and three ten-minute runs per configuration. Record CPU-time deltas, median and peak working set, sampling latency p50/p95 and timer wakeups where ETW is available. Offline tests cannot establish hardware coverage, real wakeups or gaming impact.

This stays a design. Implementing it requires the owner to confirm the gaps matter and the P1 work to be approved.

## AGPL options if a fork or extension becomes necessary

- **Separate executable (recommended):** the companion contains no Argus code, assets or binaries and only starts or observes the separate program. Lowest risk.
- **Documented read-only MCP:** optional integration through Argus's MCP interface. It requires a running instance, explicit consent and AI access enabled, and can expose process paths, titles and history. Keep it off by default and review the coupling before distribution.
- **AGPL fork:** preserve notices, identify modifications and dates, provide Corresponding Source when distributing, and offer source to remote users where section 13 applies. The fork stays under the AGPL; keep LyfeOS separate. For a 3-second interval the relevant code is `BACKGROUND_INTERVALS` and `DEFAULT_BACKGROUND_INTERVAL` in `crates/argus-app/src/settings.rs`, the foreground selector in `src-gpui/src/frontend/pages/settings/data.rs`, plus i18n, validation, migration and persistence tests. Requires an architecture and licensing review before any work.

## Validation status

- Upstream tray, monitor, graph and interval claims were checked against the pinned documentation and source; the 3-second rejection is covered by an upstream validation test.
- Runtime, 2026-12-19, non-elevated: the installed `C:\Program Files\Argus\argus.exe` matches the pinned x64 hash (`Get-FileHash`). Argus was already running as `argus-taskmgr-ui`, whose token elevation was checked with a read-only token query and found non-elevated, alongside the elevated `ArgusPrivileged` service; kernel sensors were on and the foreground interval was 2000 ms. Interval benchmarks were blocked because a running instance hands off new starts and the running app was not terminated. An aborted benchmark attempt temporarily modified `settings.json`; the original settings and preferences files were restored, and the running instance was left untouched.
- Exploratory idle baseline over a 60-second window, as process CPU-time deltas: UI 0.266 s CPU (0.44% of one core), 37.4 MB working set and about 1690 handles; service 0.125 s (0.21%) and 5 MB. These are uncontrolled observations, not the benchmark protocol. The app's own log at 13:01 UTC separately reports about 15.8 MB private working set for a minimized window.
- When the instance may be stopped, benchmark 1, 2 and 5 seconds in foreground, minimized and tray states: five-minute warm-up, fifteen-minute measurement, three randomized repeats, recording CPU seconds, mean and peak working set, wakeups, actual sampling interval and lateness, with repaint measured separately. Back up and restore Argus settings around it.
- Visual fidelity, accessibility and gaming impact remain unmeasured; no companion prototype exists, so its overhead and hardware coverage are unverified.

[resident mode](https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/resident-mode.md) · [data and history](https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/settings/data.md) · [performance measurement](https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/development/performance.md)
