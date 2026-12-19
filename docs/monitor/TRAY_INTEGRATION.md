# Monitor · Argus tray and graph integration

Research for the P1 Monitor workstream ([ROADMAP.md](../../ROADMAP.md)) on 2026-12-19. This is an evaluation, not product integration; the P1 gate and [issue 3](https://github.com/heylyfe/LyfeOS/issues/3) scope still apply. Upstream: [Ray-lea/Argus](https://github.com/Ray-lea/Argus) v0.9.1 at [`6344fdefdf31cf0af6459530de81d8d256bf0b7c`](https://github.com/Ray-lea/Argus/tree/6344fdefdf31cf0af6459530de81d8d256bf0b7c), AGPL-3.0-or-later. See the [Argus audit](ARGUS_AUDIT.md) for licensing and launcher details.

## Decision

**Use Argus unchanged.** Its native tray, hover card, quick panel, desktop/taskbar monitors and predefined graph styles already provide live CPU, memory, GPU, network and (where supported) temperature monitoring, with click-to-open and configurable layouts. Preserving the exact familiar graph style and layout means not reimplementing them.

- **No companion prototype now.** The only gaps are tray-icon metric variants and temperatures in the hover card. Building a companion would duplicate existing UI and add resident overhead for little gain. The design below is contingency only, and only if the owner needs those readings at a glance.
- **No fork needed.** If one ever becomes necessary, the AGPL options below must be reviewed before any implementation.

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

None of these blocks the request. The desktop and taskbar monitors already show the missing readings, including temperatures where the hardware reports them.

## Recommended configuration (Argus unchanged)

1. Start the verified portable copy with `tools\monitor\Start-Monitor.ps1 -Path <exe> -Launch` after reviewing the launcher's checks.
2. In Argus, open **Components** (Ctrl+7). Pick a tray icon style, keep the hover card, and set the tray refresh rate.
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
- **AGPL fork:** preserve notices, identify modifications and dates, provide Corresponding Source when distributing, and offer source to remote users where section 13 applies. The fork stays under the AGPL; keep LyfeOS separate. Requires an architecture and licensing review before any work.

## Validation status

- Upstream tray, monitor and graph claims were checked against the pinned `resident-mode.md`; nothing was executed.
- No Argus installation, launch or tray session was performed, so visual fidelity, accessibility and overhead remain unmeasured.
- No companion prototype exists, so its overhead and hardware coverage are unverified.

[resident mode](https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/resident-mode.md) · [data and history](https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/settings/data.md) · [performance measurement](https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/development/performance.md)
