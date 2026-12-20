# Resource engine — adaptive contention management design

Status: design only. No implementation approved. Roadmap phase P4 ("Resource engine — adaptive contention management, no gaming overlays"). Read together with [AGENTS.md](../../AGENTS.md), [ROADMAP.md](../../ROADMAP.md), [docs/ARCHITECTURE.md](../ARCHITECTURE.md) and [docs/JARVIS-HANDOFF-v3.md](../JARVIS-HANDOFF-v3.md).

## 1. Purpose

The resource engine is the policy layer that decides how LyfeOS apps and JARVIS share a constrained machine when demand exceeds supply. It observes pressure signals, classifies the current situation into a small state machine, and emits versioned directives (budgets, throttles, residency tiers) that each app executes itself. It is not a monitor, not an assistant, and not a tweaking tool.

Reference hardware: Ryzen 5 9600X, RX 9060 XT 16 GB VRAM, 16 GB DDR5. RAM is the main constraint; VRAM budgets are per-process targets, not global free memory.

## 2. Goals and non-goals

Goals:
- Keep foreground work (especially games) responsive when LyfeOS apps and JARVIS are active.
- Bound LyfeOS/JARVIS resource consumption with explicit, user-configurable budgets.
- Degrade gracefully and reversibly: throttle, then unload, then go deterministic, then standby.
- Use only supported, documented Windows APIs with least privilege; no elevation by default.

Non-goals (explicit, per AGENTS.md):
- No kernel drivers, DLL injection, API hooking of other processes, or reading/writing foreign process memory.
- No gaming overlays, no interaction with anti-cheat, no changes to game or driver settings.
- No RAM cleaners, standby-list flushing, "memory optimization", aggressive debloat, or other placebo tweaks.
- No duplicating Monitor/Argus telemetry collection or JARVIS inference management (section 4).
- No autonomous action against third-party applications; they are observed through supported signals only.

## 3. Resource signals and supported Windows APIs only

Every signal below maps to a documented Windows API. Anything not listed here is out of scope until separately reviewed.

| Signal | Supported API | Notes |
|---|---|---|
| System memory pressure | `GlobalMemoryStatusEx`, `GetPerformanceInfo`, `CreateMemoryResourceNotification` | Commit charge vs commit limit and available RAM; low/high memory resource notifications are event-driven, not polled. |
| Per-process VRAM budget and usage | DXGI 1.4 `IDXGIAdapter3::QueryVideoMemoryInfo` (`DXGI_QUERY_VIDEO_MEMORY_INFO`), `RegisterVideoMemoryBudgetChangeNotificationEvent` | Per-process budget/current usage, split into dedicated and shared. Not global free VRAM; queried inside the inference worker and combined with Monitor telemetry. Allocated VRAM is not GPU compute load. |
| VRAM reservation by LyfeOS workers | `IDXGIAdapter3::SetVideoMemoryReservation` | Optional, only for our own processes, never approaching total budget. |
| CPU contention | Monitor/Argus telemetry (section 4); `SetProcessInformation` with `ProcessPowerThrottling`/EcoQoS for our own processes | The engine does not run its own system-wide CPU polling loop. EcoQoS applies only to LyfeOS/JARVIS worker processes, never to games or other apps. |
| Foreground application identity | `GetForegroundWindow`, `GetWindowThreadProcessId`, `QueryFullProcessImageName` | Process name/path sign-checked where feasible; basis of game/heavy-app detection (section 5). |
| Fullscreen heuristic | `GetWindowRect`, `GetMonitorInfo` | Foreground window covering a full monitor raises detection confidence; never sufficient alone. |
| Power state | `GetSystemPowerStatus`, `RegisterPowerSettingNotification` | AC/DC and power-scheme changes can shift budgets (e.g. lower caps on battery). |
| LyfeOS worker containment | Job Objects | CPU/RAM caps and deterministic reclamation for our own worker processes. |
| Cross-app signaling | Authenticated per-user local IPC (named pipes with explicit ACL, loopback-only) | Versioned, read-only telemetry in; versioned directives out. No remote access. |

Explicitly excluded APIs/techniques: kernel-mode components, image-load callbacks, remote threads, debug registers, `WriteProcessMemory`/`CreateRemoteThread` into other processes, overlay windows injected into games, and any undocumented "game mode" toggles. Windows Game Mode and Game Bar remain user-controlled OS settings; the engine neither changes nor depends on them.

## 4. Relationship to Monitor (Argus) and JARVIS — no duplication

Three separate concerns, three separate owners:

- **Monitor (Argus, P1)** owns observability: process trees, history, sampling (1/2/3/5 s, default 2 s), tray telemetry, manual gaming/idle profiles, and a read-only latest-sample API. The resource engine is a *consumer* of this API. It must not re-implement process enumeration, history storage, or its own always-on polling of the same counters; duplicate polling wastes the very CPU the engine exists to protect. Argus branding and AGPL obligations are preserved; the engine depends on the interface, not the implementation.
- **Resource engine (P4, this document)** owns policy: state classification, budgets, priorities, and directives. It holds no telemetry database and renders no dashboard.
- **JARVIS / AI system (P3)** owns execution of AI-specific policy: its inference manager loads, unloads, and swaps models in isolated worker processes. The engine expresses *what budget and residency tier is allowed now*; JARVIS decides *how* to satisfy it (which specialist to evict, when a load completes, how to cancel in-flight work safely). The engine never loads models, never calls into inference runtimes, and never shares JARVIS's model state. Model state stays separate from execution privileges, as required by the JARVIS handoff.

Other LyfeOS apps (Explorer, Search, Audio, etc.) receive directives through the same versioned IPC and apply them locally (e.g. suspending hidden rendering, lowering scan frequency). Settings owns user preferences and overrides; the engine reads them but does not store a second copy.

Interface rule: all interfaces are versioned and authenticated per-user. The engine fails safe — if Monitor telemetry stops, the engine falls back to its own minimal supported-API signals (section 3) and a conservative state, and says so in its status; it does not silently pretend to have data.

## 5. Game and heavy-app detection without overlays or injection

Detection is passive and local. No code ever enters a game process.

Signals, in increasing confidence:
1. **User-maintained lists**: explicit per-app rules (always gaming / always heavy / never manage) configured in Settings. Highest priority after a manual override.
2. **Foreground identity**: foreground process path/name matches a user list entry.
3. **Fullscreen heuristic**: foreground window covers a full monitor (section 3), raising confidence one level.
4. **Monitor profiles**: Argus manual gaming/idle profiles and its optional conservative automatic detection are inputs, not competitors; where Argus already classifies a session, the engine defers to it rather than running a second classifier.
5. **Load corroboration**: sustained CPU/GPU pressure from Monitor telemetry consistent with interactive load.

Rules:
- A game state requires at least signal 1, or signals 2+3 together, held for a minimum dwell time (hysteresis, section 7). A fullscreen video player must not be mistaken for a game; user lists and dwell time exist for this.
- Detection confidence is visible in the engine status UI. The user can always override the current state manually; overrides win over all automatic classification until cleared or expired.
- Anti-cheat compatibility: because detection uses only foreground-window and process-identity queries from our own process, it performs no interaction with the game. Compatibility still requires physical testing on real titles; no guarantee is made without it (ROADMAP benchmark gate).
- No automatic changes to game settings, and no "optimization" of games. The engine only reduces *LyfeOS/JARVIS* consumption.

## 6. Contention model and budgets

Budgets are user-configurable targets, not guarantees. Initial values from the JARVIS handoff:

| Resource | Normal | Gaming | Severe pressure |
|---|---|---|---|
| JARVIS total private/committed RAM | ≤ 1 GB target | reduced tier | deterministic/standby |
| JARVIS VRAM | ≤ 6 GB target | ≤ 2 GB target | 0 (unloaded) |
| JARVIS standby | ≤ 100 MB RAM, 0 VRAM | same | same |

- Separate dedicated and shared GPU memory in all accounting; iGPU shared memory is system RAM and is never treated as free.
- Never reserve all spare VRAM; reservations (if used) stay well inside budget.
- CPU: LyfeOS background workers may be marked EcoQoS and capped via Job Objects when the state is gaming or pressure. Foreground LyfeOS apps are never throttled while focused.
- Every budget has a measured baseline (section 9) before it is claimed to be met. Targets that prove infeasible are reduced in scope (smaller models, shorter context, less residency), never hidden in another process.

## 7. State machine, event and priority model

States (from the JARVIS handoff, extended): `standby` / `normal` / `heavy app` / `gaming` / `pressure`. Exactly one state is active at a time.

Events (all from section 3 APIs, Monitor API, or user input):

| Event | Source | Typical effect |
|---|---|---|
| Foreground window changed | `GetForegroundWindow` tracking | Re-evaluate gaming/heavy classification |
| Memory resource notification (low/high) | `CreateMemoryResourceNotification` | Enter/exit `pressure` |
| VRAM budget change | `RegisterVideoMemoryBudgetChangeNotificationEvent` | Re-evaluate VRAM budgets |
| Monitor sample / profile change | Monitor read-only API | Corroborate load, adopt manual profiles |
| Power state change | `RegisterPowerSettingNotification` | Adjust caps on battery |
| User override | Settings / tray | Force or clear a state |
| App directive acknowledgement | IPC | Confirm execution, detect non-compliance |

Priority order (highest wins):
1. **User explicit override** (including emergency stop).
2. **Pressure** (safety of the whole system; can unload even the core model).
3. **Gaming** (protect the foreground interactive workload).
4. **Heavy app** (user-listed or corroborated foreground load).
5. **Normal**.
6. **Standby** (user idle or explicit; minimal footprint).

Arbitration and stability rules:
- **Hysteresis**: each transition has separate enter and exit thresholds plus a minimum dwell time, so a state cannot flap on a single sample.
- **Cooldown**: after a directive that unloads or reloads a model, no opposite directive for a cooldown period; prevents reload storms and model paging during games.
- **In-flight work**: before unloading, JARVIS cancels or safely finishes in-flight tasks; the engine's directive includes a deadline after which the worker is reclaimed via its own process boundary (independent worker processes, Job Objects).
- **Directives are advisory to third parties, mandatory to LyfeOS apps**: LyfeOS apps must acknowledge and comply or report why not; unrelated third-party apps are never commanded.
- Every state transition and directive is logged locally (bounded, clearable) so behavior is auditable and measurable (section 9).

## 8. Model residency coordination (JARVIS)

Policy the engine expresses; JARVIS executes:
- **Normal**: core model resident; specialists resident when budgets permit.
- **Heavy app**: specialists unloaded first (least-recently-used), core retained.
- **Gaming**: core-only or deterministic command router; VRAM capped at the gaming budget; context reduced (e.g. 2k vs 4k) if needed.
- **Pressure**: deterministic commands only or full unload to standby; no GPU compute while idle in any state.
- **Reload**: only after the exit threshold + cooldown, with hysteresis; reloads are staged so a game start never coincides with a model paging storm.
- Reclamation happens through independent worker process exit, not by hoping the runtime frees memory; host private commit, working set, and shared GPU memory are all accounted — mmap or GPU offload does not make host memory disappear.

## 9. Scan throttling

- **Event-driven first**: memory resource notifications, DXGI budget-change events, power notifications, and foreground-change tracking replace polling wherever a supported event exists.
- **Adaptive sampling**: where sampling is unavoidable (e.g. consuming Monitor's latest-sample API), the engine's own request rate follows the state: fastest in `normal`, reduced in `heavy app`, minimal in `gaming`/`pressure`, near-zero in `standby`. It never exceeds Monitor's own sampling cadence and never runs a second system-wide poller.
- **LyfeOS app scans** (Search indexing, Storage scans, Explorer previews) take directives to defer, reduce scope, or pause on battery/gaming/pressure; hidden rendering is suspended per AGENTS.md.
- **No GPU busy loops**: no keepalive polling of GPU counters from the engine; VRAM signals come from DXGI events and Monitor.
- The throttle state itself is logged so its cost and effect are measurable rather than assumed.

## 10. Measurement plan (no placebo claims)

AGENTS.md forbids fake benchmarks and placebo tweaks; ROADMAP defines the hardware and metrics. This plan makes every claim falsifiable.

1. **Baseline before build**: measure the stock system and each app (Monitor, then JARVIS prototype) with the engine absent. No effect is claimed without a pre-engine baseline on the same machine, same versions, same workload.
2. **Controlled conditions**: identical repeated workloads under engine `off` / `standby` / `normal` / `gaming` / `pressure`, plus JARVIS off/standby/core/specialists. One variable changes at a time.
3. **Metrics**: game FPS, 1% lows, frame-time p95/p99 and stutter; CPU/GPU utilization; RAM (private bytes, commit, working set of the full process tree); dedicated vs shared GPU memory; disk and power; stability. Report variance across repetitions, not best runs.
4. **Pre-registered targets**: the section 6 budgets and JARVIS acceptance targets (standby <100 MB, normal <1 GB, gaming ≤2 GB VRAM, routine command accuracy >98% on a held-out bilingual suite, zero unauthorized actions) are written down before testing. Results are reported against them, including failures; targets are not retroactively redefined.
5. **Placebo controls**:
   - A no-op build (engine present, directives disabled) is measured to detect measurement bias and placebo effects in the test setup itself.
   - Any candidate technique must name its mechanism in advance (which API, which resource, which directive). Techniques without a plausible mechanism — standby-list cleaning, "RAM optimization", registry tweaks — are excluded by rule, not by failed experiment.
   - Allocated VRAM is never reported as GPU load, and freed cache is never reported as freed need; only metrics tied to user-visible outcomes (frame times, responsiveness, available commit) count as improvements.
6. **Anti-placebo review**: every claimed win in a PR must cite the command, workload, repetitions, variance, and the mechanism. "Feels faster" is not evidence. Negative and neutral results are published with the same prominence as positive ones.
7. **Gaming validation**: physical testing on real titles with anti-cheat present; no claim of zero regressions or anti-cheat compatibility without it. Headless/isolated testing only until then, per current roadmap gates.
8. **Reporting template**: hardware, OS/build versions, driver versions, engine and app versions, workload scripts, raw results, variance, and limitations accompany every benchmark claim.

## 11. Risks and mitigations

| Risk | Mitigation |
|---|---|
| Misclassifying a game (fullscreen video, launcher) | User lists, dwell time, visible confidence, manual override; defer to Monitor profiles |
| Reload storms / model paging during games | Hysteresis, cooldown, staged reloads, in-flight cancellation with deadline |
| Engine itself becomes overhead | Event-driven signals, adaptive sampling, no duplicate polling, standby near-zero; engine cost included in every benchmark |
| Telemetry source failure | Fail-safe conservative state with own minimal supported-API signals; visible status |
| Budget infeasible on 16 GB RAM | Reduce residency/scope honestly; report failure against pre-registered targets |
| Scope creep into "system optimization" | Non-goals in section 2 are enforced in review; no third-party app actuation |

## 12. Open questions

- Exact directive schema and versioning for the IPC interface (to be coordinated with Monitor and JARVIS interface owners before implementation).
- Whether DXGI budget-change notifications are reliable enough on the target driver, or need a slow fallback sampler (measure, don't assume).
- Default dwell times, cooldowns, and hysteresis thresholds — set from measurements in section 10, not guesswork.
- Interaction with the P3 Sandbox resource caps: shared budget accounting or separate domains.

## 13. Definition of done for the eventual implementation

Per AGENTS.md and ROADMAP: working build, tests, accessibility, license compliance, performance baseline measured per section 10, reversible installation, documented limitations, and a feature-branch PR. No merge without approval. This document authorizes no code.
