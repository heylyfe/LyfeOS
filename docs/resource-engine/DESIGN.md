# Resource engine — adaptive contention management design

Status: design only; no implementation or physical testing is approved. This is the P4 resource-engine design in [ROADMAP.md](../../ROADMAP.md) ([R2]). Read with [AGENTS.md](../../AGENTS.md) ([R1]), [docs/ARCHITECTURE.md](../ARCHITECTURE.md) ([R4]), and [docs/JARVIS-HANDOFF-v3.md](../JARVIS-HANDOFF-v3.md) ([R3]).

## Evidence rules

- **[M#]** cites an external source in [Sources](#12-sources) for the adjacent platform statement.
- **[R#]** cites a repository requirement; it is not independent proof of behavior on Windows.
- **[A#]** marks an assumption or proposed project default. It is not a Windows guarantee, a measurement, or an approved implementation value. Every threshold, duration, duty cycle, and candidate counter path marked `[A#]` must be validated by the protocol in section 10.
- Missing or invalid telemetry is **unknown**, never zero. No performance, anti-cheat, or compatibility claim is allowed without the corresponding measurement and source. The RAM/VRAM values inherited from the JARVIS handoff are targets, not measured results ([R3]).

## 1. Purpose and scope

The resource engine is proposed as the policy layer that arbitrates LyfeOS-owned background work and JARVIS model residency when CPU, RAM, or GPU-memory demand is high ([A1]). It consumes Monitor telemetry and supported Windows signals, selects one state, and emits expiring directives; each app executes its own directive locally ([A1]). It does not own a telemetry database, load models, render a dashboard, or manage third-party applications ([R2], [R3]).

Reference hardware is the owner-supplied Ryzen 5 9600X, RX 9060 XT 16 GB, and 16 GB DDR5 PC ([R2], [R3]). The handoff identifies RAM as the main constraint; that remains an owner-reported constraint until section 10 measurements confirm it ([R3]).

## 2. Goals and non-goals

Project goals are to bound LyfeOS/JARVIS consumption, protect foreground work, degrade reversibly, and use supported APIs with least privilege ([R1], [R2], [R3]).

Non-goals and prohibitions ([R1], [R2]):

- No kernel components, DLL injection, in-context hooks, remote threads, debugging, or reading/writing another process's memory.
- No gaming overlays, anti-cheat interaction, game/driver-setting changes, or autonomous action against third-party apps.
- No RAM cleaners, standby-list flushing, pagefile/registry tweaks, aggressive debloat, or claims of improvement without a measured mechanism.
- No duplication of Monitor/Argus telemetry ownership or JARVIS inference management.
- No elevation, installed-app/OS change, or destructive action without explicit approval.

## 3. Signals and supported Windows APIs

Only the following signal sources are in scope. “Candidate” counter paths are assumptions until enumerated on the owner’s PC; PDH can enumerate the objects, counters, and instances that actually exist ([M4]).

| Signal | Supported source | What it means and its limits | Proposed use |
|---|---|---|---|
| Physical RAM and system commit | `GlobalMemoryStatusEx`/`MEMORYSTATUSEX`; `GetPerformanceInfo`/`PERFORMANCE_INFORMATION` ([M1]) | `PhysicalAvailable`/`ullAvailPhys` report available physical memory; `CommitTotal` and `CommitLimit` report system commit. Commit limit is not installed RAM, so commit ratio and available RAM are separate signals ([M1]). | Monitor supplies both; the engine computes the project-defined ratios in section 6 ([A2]). |
| Memory-pressure events | `CreateMemoryResourceNotification` with `LowMemoryResourceNotification` or `HighMemoryResourceNotification` ([M2]) | These are system-wide events for low/high available physical memory; Microsoft documents a middle range where neither is signaled ([M2]). Their thresholds are not assumed to equal this design’s numeric thresholds. | Immediate pressure input; numeric samples provide hysteresis and exit criteria ([A2]). |
| LyfeOS process RAM | `GetProcessMemoryInfo`/`PROCESS_MEMORY_COUNTERS_EX` ([M3]) | `PrivateUsage` is the process commit charge; `WorkingSetSize` is working set, not commit ([M3]). | Each app reports its own process tree; shared working set is not summed as private usage ([A3]). |
| CPU utilization | PDH `PdhOpenQuery`, `PdhAddEnglishCounter`, `PdhCollectQueryData`, and `PdhGetFormattedCounterValue` ([M4]) | Rate counters can require two samples; Microsoft’s collection example waits at least one second ([M4]). `Processor Information\% Processor Utility` measures work normalized for performance state, unlike `% Processor Time` ([M5]). | Monitor owns collection. Candidate path `\Processor Information(_Total)\% Processor Utility` is **[A4]** until enumerated and compared with Task Manager on the PC. |
| GPU engine utilization | PDH object/instance enumeration with `PdhEnumObjectItemsW` ([M4]); WDDM GPU-engine semantics ([M8]) | GPU engines are scheduler units and can share underlying cores; Microsoft’s Task Manager aggregation uses the busiest engine rather than averaging or summing engines ([M8]). | Report per-engine values and the maximum/busiest engine; never sum engines into a system percentage ([A5]). Candidate path `\GPU Engine(*)\Utilization Percentage` is **[A5]**, supported only as a secondary Microsoft Q&A lead ([M9]) until enumeration confirms it. |
| Per-process GPU memory budget and usage | `IDXGIAdapter3::QueryVideoMemoryInfo` and `DXGI_QUERY_VIDEO_MEMORY_INFO`; local/non-local groups from `DXGI_MEMORY_SEGMENT_GROUP` ([M6]) | DXGI reports the calling process’s `Budget`, `CurrentUsage`, `AvailableForReservation`, and `CurrentReservation`; it is not a global-free-VRAM API ([M6]). Local and non-local segment groups are distinct ([M6]). | Each JARVIS worker queries its own adapter/segments. The engine receives reported values and assigned-budget utilization; it never infers global free VRAM ([A6]). |
| GPU budget events and reservation | `IDXGIAdapter3::RegisterVideoMemoryBudgetChangeNotificationEvent`; optional `SetVideoMemoryReservation` ([M7]) | The registration event is signaled when memory budgets change; reservation communicates memory the process cannot do without ([M7]). | Events trigger re-evaluation. Reservation is disabled by default because its benefit and side effects on the RX 9060 XT are unmeasured ([A6]). |
| Dedicated/shared GPU memory cross-check | Microsoft’s WDDM/Task Manager explanation and PDH enumeration ([M4], [M8]) | Dedicated and shared memory are different; shared memory can be counted in more than one process, so per-process shared values must not be summed into a system total ([M8]). Microsoft documents incorrect per-process dedicated-memory counters on affected Windows 10 systems and recommends WPR/WPA cross-checks there ([M9]). | PDH `GPU Process Memory` counters are candidate cross-checks only; exact counter names and validity are **[A7]**. DXGI local/non-local values remain separate. |
| Foreground identity and events | `SetWinEventHook` with `WINEVENT_OUTOFCONTEXT` and `EVENT_SYSTEM_FOREGROUND`; `GetForegroundWindow`; `GetWindowThreadProcessId`; `QueryFullProcessImageNameW` ([M10]) | An out-of-context WinEvent callback is not mapped into the event-generating process ([M10]). `QueryFullProcessImageNameW` accepts a handle with `PROCESS_QUERY_LIMITED_INFORMATION` ([M10]). | Event-driven foreground changes; identity queries use the minimum documented access. No in-context hook is permitted ([R1]). |
| Full-screen window heuristic | `GetWindowRect` and `GetMonitorInfo` (`rcMonitor`, not `rcWork`) ([M11]) | These APIs expose window and monitor rectangles; matching them is only a heuristic, not proof of a game ([M11], [A8]). | Corroborates an exact user-list match; unknown full-screen apps are not auto-classified as games ([A8]). |
| User-notification/full-screen state | `SHQueryUserNotificationState` and `QUERY_USER_NOTIFICATION_STATE` ([M11]) | `QUNS_RUNNING_D3D_FULL_SCREEN` means an exclusive-mode Direct3D app; `QUNS_BUSY` also covers other full-screen apps/presentation settings; `QUNS_PRESENTATION_MODE` is user-activated presentation settings ([M11]). Microsoft explicitly says no notifications are sent when a full-screen app starts or stops ([M11]). | QUNS is a **query**, not a game identifier or push notification. Query on foreground events with the fallback cadence in section 6 ([A8]). |
| AC/DC power state | `GetSystemPowerStatus`/`SYSTEM_POWER_STATUS`; `RegisterPowerSettingNotification` with `GUID_ACDC_POWER_SOURCE` ([M12]) | These APIs report AC line status and deliver registered power-setting changes; unknown status is possible ([M12]). | Unknown/DC applies the conservative power policy in section 6 ([A9]). |
| LyfeOS background-worker CPU policy | `SetProcessInformation` with `ProcessPowerThrottling`/`PROCESS_POWER_THROTTLING_EXECUTION_SPEED`; QoS documentation ([M13]) | Microsoft classifies opted-in processes as EcoQoS and says EcoQoS is for work not contributing to the foreground experience, not performance-critical/foreground work ([M13]). | Optional for LyfeOS-owned background workers only; never for a focused app, game, or third party ([A10]). |
| LyfeOS worker containment | Job Objects, `SetInformationJobObject`, `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`, `JOBOBJECT_CPU_RATE_CONTROL_INFORMATION`, and notification limits ([M14]) | Jobs manage groups of processes and can enforce working-set/commit and CPU-rate limits; Microsoft also distinguishes notification limits from enforceable limits ([M14]). | Own workers only. Hard CPU caps and enforceable memory limits are disabled initially; graceful directives and notification limits are the default ([A10]). |
| ETW telemetry | ETW controllers/providers/consumers; `OpenTraceW` and `ProcessTrace`; `StartTraceW` ([M15]) | ETW has distinct controller, provider, and consumer roles ([M15]). Microsoft describes cross-process tracing sessions as limited resources and advises narrow, short-lived scope ([M15]). | The engine starts no ETW session. Monitor or the measurement harness may consume approved provider events/ETL files; raw ETW is not sent over app IPC ([A11]). |
| Process I/O accounting | `GetProcessIoCounters`/`IO_COUNTERS` ([M3]) | These counters account I/O operations for a process; transfer counts are not, by themselves, proof of physical-disk traffic ([M3]). | Measurement and app self-reporting only, not a game detector ([A12]). |
| Local app IPC | `CreateNamedPipe` with an explicit security descriptor and `PIPE_REJECT_REMOTE_CLIENTS` ([M16]) | Named-pipe ACLs control access; Microsoft warns that default ACLs are broader than a per-user design, and the remote-client flag rejects remote clients ([M16]). | Versioned, authenticated, per-user local messages only ([A13]). |

## 4. Ownership and message contract

### 4.1 No duplication

- **Monitor (Argus)** owns process trees, counter collection, history, sampling, tray telemetry, and manual gaming/idle profiles ([R2]). The engine consumes its read-only versioned snapshot and does not run a second system-wide poller ([A14]).
- **Resource engine** owns state classification, budgets, priorities, and directives ([A1]). It stores bounded transition/directive logs for audit, not Monitor’s history ([A14]).
- **JARVIS** owns inference workers, model selection, loading, cancellation, and unloading ([R3]). The engine expresses an allowed residency tier and budgets; it never calls an inference runtime or chooses model weights ([A15]).
- **Settings** owns user budgets, lists, and overrides. Other apps own their scans, rendering, file operations, and safety checks ([R4], [A13]).

### 4.2 Versioned messages (design contract, not code)

All messages carry `contract_version`, `message_id`, `sender_identity`, and `monotonic_timestamp_ms`. Optional numeric fields have an explicit validity flag; absent/invalid is not zero ([A13]).

| Message and direction | Required payload | Semantics |
|---|---|---|
| `CapabilityV1`: app → engine | `app_id`, `app_version`, `process_identity`, `supported_directives`, `minimum_scan_interval_ms`, `ack_timeout_ms` | Sent at connection and whenever capabilities change. The app declares what it can safely execute ([A13]). |
| `TelemetrySnapshotV1`: Monitor → engine | `sequence`, `sample_interval_ms`, `commit_total_bytes`, `commit_limit_bytes`, `physical_available_bytes`, `valid_fields`; typed optional CPU/GPU/process extensions | Read-only latest sample. Process extensions use Monitor’s stable process identity, private commit, working set, and valid GPU fields with explicit source/domain labels; no command lines, screen content, or audio ([R2], [A13]). |
| `DirectiveV1`: engine → one LyfeOS app | `directive_id`, `state`, `expires_monotonic_ms`, plus only applicable fields: `max_background_scan_percent`, `max_private_commit_bytes`, `max_local_gpu_bytes`, `max_non_local_gpu_bytes`, `residency_tier`, `cancel_in_flight`, `grace_deadline_ms` | Applies only to the receiving app. It expires rather than leaving a permanent policy behind after an engine failure ([A13]). |
| `DirectiveAckV1`: app → engine | `directive_id`, `applied_monotonic_ms`, `status`, `reason?`, `actual_private_commit_bytes?`, `actual_local_gpu_bytes?`, `actual_non_local_gpu_bytes?` | `status` is `applied`, `degraded`, `rejected`, or `expired`; actual usage is reported separately from the requested budget ([A13]). |
| `ResidencyStatusV1`: JARVIS → engine | `worker_identity`, `slot` (`core`/`specialist`), `load_state`, `in_flight_count`, `private_commit_bytes`, `local_gpu_bytes`, `non_local_gpu_bytes`, `last_transition_monotonic_ms` | Reports execution state and measured usage. Model contents, prompts, and raw user data are excluded ([R3], [A15]). |
| `OverrideV1`: Settings → engine | `override_id`, `requested_state`, `reason`, `expires_monotonic_ms?`, `emergency_stop` | Explicit user policy; highest priority until cleared or expired ([A16]). |

IPC uses a per-user ACL and rejects remote clients ([M16]). Proposed defaults are a 30-second directive lifetime, 5-second normal acknowledgement timeout, 15-second unload acknowledgement timeout, and one retry no sooner than 30 seconds later ([A13]). On expiry or a stale engine, an app pauses new background scans/model loads and retains its current safe residency tier until a fresh directive or user reset; it does **not** automatically return to unrestricted normal mode ([A13]).

### 4.3 Required exposure by app

Every present and future LyfeOS app must implement the common `CapabilityV1`/`DirectiveAckV1` contract, report its own usage, and expose whether background work is active ([A13]). Specific minimum exposures are:

| App or group | Must expose | Allowed engine action | Must never do |
|---|---|---|---|
| Monitor/Argus | `TelemetrySnapshotV1`, counter validity, manual profile state | Consume read-only telemetry; request a cadence within Monitor’s supported intervals | Rewrite history, hide invalid samples, or become a second telemetry owner ([R2]) |
| Explorer, Storage, Preview | Enumeration/hash/preview/comparison state; cancellation state | Defer or pause nonessential scans/previews | Interrupt copy/move/undo, skip identity validation, or report a partial scan as complete ([R2]) |
| Search | Indexing state, query focus, cache/history usage | Reduce/pause background indexing | Throttle an interactive focused query or clear user history without consent ([R2]) |
| Audio | Playback/capture activity and optional background-processing state | Throttle only optional nonessential processing | Suspend audible foreground audio or capture without consent; Microsoft classifies foreground/audible work differently from background EcoQoS work ([M13]) |
| Settings | `OverrideV1`, configuration version, budgets/lists | Read validated preferences | Silently change security, game, driver, or OS settings ([R1]) |
| JARVIS | `ResidencyStatusV1`, in-flight cancellation state, worker usage | Set residency tier/budgets and request safe cancellation | Let the engine select weights, bypass approval policy, or retain raw prompts/audio in engine logs ([R3]) |
| Sandbox, T3 Code, Automation | Workflow/worker state and emergency-stop state | Cap LyfeOS-owned background workers and stop approved workflows | Weaken sandbox, input, permission, or audit boundaries ([R1], [R3]) |
| Packages, Archive, Clipboard, Workspaces, Network, Terminal, Recovery, Updates | Active background-operation state through the common contract | Defer nonessential background work when implemented | Interrupt installation, extraction/integrity checks, cleanup, update, or rollback at an unsafe point ([R2], [A13]) |

## 5. Game/heavy-app detection and state model

### 5.1 Conservative detection decisions

| Input | Decision | Reason / evidence |
|---|---|---|
| Manual override or Monitor manual gaming/idle profile | Enter the requested state immediately | Explicit user input outranks inference ([A16], [R2]). |
| Foreground executable path exactly matches the user’s game list **and** QUNS reports exclusive D3D full screen **or** the window rectangle matches at least 99% of monitor width and height | Enter `gaming` after 5 continuous seconds | QUNS/window meanings are documented, but the combination and durations are proposed defaults, not proof ([M11], [A8]). |
| Foreground executable path exactly matches the user’s heavy-app list | Enter `heavy app` after 10 continuous seconds | Conservative default; load counters alone do not identify an app ([A8]). |
| Unknown app with full-screen window, `QUNS_BUSY`, or `QUNS_PRESENTATION_MODE` | Suppress nonessential notifications/scans only; do not enter `gaming` or unload models solely for this input | QUNS also covers non-game full-screen/presentation states ([M11], [A8]). |
| CPU/GPU utilization alone | Throttle background scans only after section 6 thresholds; never infer a game | Utilization is not application identity ([M5], [M8], [A8]). |
| Game foreground/full-screen condition absent continuously for 15 seconds | Exit automatic `gaming`; observed reload remains subject to cooldown | Proposed exit hysteresis ([A17]). A different confirmed game keeps the state active. |

`SetWinEventHook` supplies foreground events; if it fails, the engine shows degraded status and uses the fallback query cadence. Because Microsoft documents no full-screen start/stop notifications for QUNS, the proposed fallback queries QUNS/window state every 2 seconds in `normal`, 5 seconds in `heavy app`/`gaming`/`pressure`, and 30 seconds in `standby` ([M10], [M11], [A8]). If both event and query sources fail, automatic game classification is disabled and manual profiles remain available ([A8]).

### 5.2 States and actions

All percentages below are proposed defaults ([A18]) relative to an app’s own measured, approved background-work baseline—not permission to consume 100% of the system. RAM/VRAM values are inherited targets, not results ([R3]). The handoff writes “GB”; this design tentatively uses binary GiB/MiB units and leaves the local/non-local split to measured JARVIS worker budgets, both **[A18]** decisions to confirm before implementation.

| State | LyfeOS background work | JARVIS residency | Engine/Monitor sample cadence |
|---|---|---|---|
| `normal` | Scans may run within each app’s baseline; hidden rendering follows normal app policy | Core plus specialists only within 1 GiB private-commit and 6 GiB total GPU-memory targets; local/non-local caps are assigned separately ([A6], [A18]) | 2 s, matching Monitor’s current default ([R2]) |
| `heavy app` | Nonessential scans capped at 25%; hidden rendering suspended; safe file operations continue | Specialists unloaded first; core retained only within budget | 5 s ([A18]) |
| `gaming` | Background scans/indexing/previews paused; nonessential notifications suppressed | Specialists unloaded; core-only if it fits the 2 GiB total GPU-memory target and assigned local/non-local caps, otherwise deterministic commands only | 5 s plus immediate memory/budget events ([A18]) |
| `pressure` | All nonessential background work paused | New loads stopped; deterministic tier or unload after graceful cancellation; critical pressure targets standby | 2 s plus immediate memory events ([A2]) |
| `standby` | Nonessential background work paused | All inference workers unloaded; targets are 100 MB private commit and 0 GPU memory | Event-driven with 30 s fallback ([R3], [A18]) |

Priority is: **emergency/user override → critical/pressure → gaming → heavy app → normal → standby** ([A16]). Pressure can override gaming for unload safety; reloads never override a cooldown or user override ([A17]). A focused LyfeOS app is not EcoQoS-throttled ([M13], [A10]).

Default entry arbitration is also conservative: `standby` is entered only from an explicit user/Monitor idle profile; `normal` is the fallback when no higher-priority condition or standby override applies; heavy/gaming/pressure use sections 5 and 6. Clearing the idle profile or an explicit normal request exits `standby`, while an active JARVIS request may select `normal` only when fresh budgets permit it ([A16], [A18]).

## 6. Thresholds, actions, hysteresis, and cooldowns

Every value in this section is an **[A#] proposed default** requiring section 10 validation. “Two samples” means two consecutive valid samples at the active cadence; invalid samples reset the dwell timer.

### 6.1 Signal thresholds and actions

| ID | Signal and enter threshold | Exit threshold | Action while active | Why this starting point |
|---|---|---|---|---|
| [A2] | **Pressure:** low-memory event, OR commit ratio `CommitTotal / CommitLimit ≥ 90%` for 4 s, OR physical available `≤ 2 GiB` for 4 s | Low-memory event cleared, commit ratio `≤ 80%` **and** physical available `≥ 3 GiB` continuously for 20 s; a high-memory event alone is insufficient | Pause scans/new loads; unload specialists, then core if required | On 16 GiB, 2 GiB is 12.5% physical headroom; 90/80% provides 10-point hysteresis. These are hypotheses, not Windows thresholds ([M1], [M2]). |
| [A2] | **Critical pressure:** commit ratio `≥ 95%` for 4 s, OR physical available `≤ 1 GiB` for 4 s, OR a LyfeOS allocation failure | Low-memory event cleared, commit ratio `≤ 85%` **and** physical available `≥ 2 GiB` for 30 s | Immediate new-work stop; graceful JARVIS cancellation with 5 s deadline, then own-worker reclamation only | Prioritizes avoiding system-wide allocation failure; actual lead time must be measured ([M1], [M14]). |
| [A4] | **High CPU:** candidate total Processor Utility `≥ 85%` for 10 s | `≤ 65%` for 20 s | Apply state-appropriate scan caps/EcoQoS to own background workers; do not infer gaming or unload solely on CPU | Ignores short compile/loader spikes; utility semantics differ from time-based counters ([M5]). |
| [A5] | **High GPU:** busiest valid GPU-engine instance `≥ 90%` for 10 s | Busiest instance `≤ 70%` for 20 s | Pause nonessential GPU/background work; do not infer gaming or VRAM pressure | Uses Microsoft’s busiest-engine model and avoids summing shared-core engines ([M8]). |
| [A6] | **Worker GPU-budget warning:** worker local `CurrentUsage ≥ 90%` of assigned local budget for 10 s | Local usage `≤ 70%` of budget for 30 s and state is `normal` | Stop new specialist loads; reduce optional context only at a safe boundary | Leaves headroom for transient/runtime allocations. If the full target were assigned locally, 90% would equal 5.4 GiB of the 6 GiB normal target or 1.8 GiB of the 2 GiB gaming target; otherwise use 90% of the actual assigned local cap ([M6], [R3], [A18]). |
| [A6] | **Worker GPU-budget violation:** DXGI reports `CurrentUsage > Budget`, a budget-change event coincides with usage above the assigned budget, or non-local usage exceeds its assigned cap | Usage within 70% of each assigned cap for 30 s | Cancel in-flight work safely and unload the least-recently-used specialist; core follows only if still necessary | DXGI supplies per-process budget/usage and change events, not global free VRAM ([M6], [M7]). |
| [A9] | DC or unknown AC line status | AC power continuously available for 30 s | Pause background scans and specialist reloads; retain safe current residency | Conservative handling of a desktop power source that may report unknown ([M12]). |
| [A13] | Telemetry stale for two expected intervals or `> 6 s` in `normal` | Two fresh valid snapshots and a fresh directive | Mark fields unknown; pause new scans/loads; no automatic unrestricted resume | Prevents stale data from driving policy ([A13]). |

There is deliberately **no system-wide “free VRAM” threshold**: the cited DXGI interface is per-process, and shared per-process values are not additive ([M6], [M8]).

### 6.2 Flapping prevention

| Transition or operation | Proposed default | Reason / validation |
|---|---|---|
| Game entry / exit dwell | 5 s / 15 s ([A8], [A17]) | Reject momentary launcher, video, and focus transitions; measure false positives/negatives on the PC. |
| Heavy-app entry / exit dwell | 10 s / 15 s ([A17]) | Avoid reacting to short foreground changes. |
| CPU/GPU high entry / exit dwell | 10 s / 20 s ([A4], [A5]) | Separate short spikes from sustained load. |
| Memory pressure entry / exit dwell | 4 s / 20 s; critical exit 30 s ([A2]) | Fast enough to matter, with separate recovery thresholds. |
| Worker GPU warning entry / exit dwell | 10 s / 30 s ([A6]) | Avoid reacting to one allocation spike. |
| Model unload → reload cooldown | 60 s after `normal`/`heavy app`; 120 s after `gaming`/`pressure` ([A17]) | Proposed anti-reload-storm default; measure cold/warm cost and game impact. |
| Residency transition rate | At most one non-emergency transition per 60 s ([A17]) | Bounds churn; emergency unload bypasses this limit, reload never does. |
| Power restoration | 30 s continuous AC ([A9]) | Avoid reacting to unstable power reporting. |
| Directive lifetime / acknowledgement | 30 s / 5 s normal, 15 s unload; one retry after 30 s ([A13]) | Bound stale policy and retry storms; validate IPC latency on the PC. |

Every transition records state, reason, signal values, directive ID, acknowledgement, and actual post-action usage in a bounded, clearable local log ([A14]). No screen, microphone, prompt, or credential content is logged ([R3]).

## 7. Model residency and scan throttling

JARVIS executes the directed tier; the engine does not perform inference operations ([R3], [A15]):

1. `normal`: core and specialists may remain resident within measured budgets ([A18]).
2. `heavy app`: unload least-recently-used specialists first; retain core only if valid telemetry shows budget compliance ([A18]).
3. `gaming`: unload specialists; use core-only only if the 2 GiB total GPU-memory target, assigned local/non-local caps, and RAM target are met, otherwise use deterministic commands ([R3], [A18]).
4. `pressure`: stop new loads and cancel/finish in-flight work safely; critical pressure targets deterministic-only or standby ([A2], [A18]).
5. Reload only after exit dwell, valid fresh telemetry, and the applicable cooldown; report cold/warm load time and actual reclamation rather than assuming them ([A17]).

Scan throttling is event-driven where Microsoft provides an event (memory, DXGI budget, power, foreground) and sampled only where necessary ([M2], [M7], [M10], [M12]). The engine starts no ETW session and no second system-wide counter poller ([M15], [A11], [A14]). Search, Storage, Explorer previews, and other apps pause or reduce their own work according to section 5.2; active file operations and integrity checks retain their own safety rules ([R2]).

## 8. Failure and safety

| Failure | Required safe response | Resume condition |
|---|---|---|
| False game detection | Unknown full-screen apps never auto-enter `gaming`; require exact user-list identity plus corroboration and dwell. Actions affect LyfeOS apps only. Show the reason and allow immediate override ([A8], [A16]). | Continuous non-game state for 15 s plus reload cooldown ([A17]). |
| False negative / unsupported full-screen mode | Keep manual profiles and override available; report detection as unavailable rather than claiming coverage ([M11]). | Owner confirms the title and supported signals in section 10. |
| WinEvent/QUNS/window-query failure | Use the documented fallback cadence; if all fail, disable automatic game classification and show degraded status ([M10], [M11], [A8]). | Fresh valid events/queries for 30 s ([A17]). |
| Anti-cheat warning, game crash, or driver reset during a test | Stop the test, disable engine/JARVIS automation for that title, preserve logs, and do not automatically retry. API choice alone is not evidence of compatibility ([R1], [R2]). | Explicit owner approval after reviewing the exact game/build/driver result. |
| Stale Monitor data or IPC failure | Mark data unknown; pause new scans/loads; expired directives enter local degraded mode rather than unrestricted normal ([A13]). | Fresh snapshots, capability negotiation, and a new directive. |
| Directive rejection or acknowledgement timeout | Record `degraded`/`rejected`; do not retry in a tight loop or command a third party ([A13]). | New capability/directive exchange after the retry cooldown. |
| DXGI/PDH counter unavailable or implausible | Mark the field invalid, never zero; cross-check independent sources and do not infer global VRAM or GPU load from memory allocation ([M6], [M8], [M9]). | Counter enumeration and plausibility checks pass in section 10. |
| Critical memory pressure | Stop new LyfeOS work and gracefully cancel JARVIS; after the deadline, reclaim only LyfeOS-owned workers through their own process/job boundary ([M14], [A2]). | Section 6 exit thresholds plus reload cooldown. |
| Engine crash | Directives expire; apps pause new background work/model loads and retain a safe tier until user reset or a fresh engine ([A13]). | Authenticated restart and fresh capability/directive exchange. |
| Measurement-tool failure | Mark affected metrics missing and invalidate the affected comparison; never fill gaps with zero or a different frame metric silently ([M4], [M17]). | Repeat the complete run with validated tools. |

The engine must never touch ([R1], [R2], [R3]):

- Game or third-party process memory, threads, modules, debugging state, or anti-cheat components; identity queries use only the documented limited access ([M10]).
- Overlays, in-context hooks, injected DLLs, game settings, driver settings, Windows Game Mode, power schemes, pagefile, registry, or standby lists.
- Windows Defender, updates, Secure Boot, TPM, Store, Xbox/Game Pass, or security boundaries.
- Secure desktops, password fields, raw screen/microphone content, credentials, or unrestricted shell access.
- Other users’ IPC endpoints or remote clients; named pipes require an explicit per-user ACL and remote-client rejection ([M16]).
- Third-party processes for termination or resource limits. Job Objects and EcoQoS apply only to LyfeOS-owned workers ([M13], [M14]).

## 9. Assumption register

The normative proposal is distributed beside each value above; this index makes review easier. No `[A#]` entry is a measured fact.

| ID | Decision held as an assumption until measured |
|---|---|
| [A1] | A separate policy engine with expiring, app-executed directives is the preferred ownership boundary. |
| [A2] | Commit/available-RAM thresholds, pressure dwells, and critical-response deadlines. |
| [A3] | Process-tree private-commit accounting with shared working set reported separately. |
| [A4] | CPU counter path, 85/65% thresholds, and 10/20 s dwells. |
| [A5] | GPU counter path, busiest-engine aggregation, 90/70% thresholds, and 10/20 s dwells. |
| [A6] | DXGI worker-budget thresholds, 90/70% hysteresis, and reservation disabled by default. |
| [A7] | Availability and correctness of PDH GPU Process Memory counters on this Windows/AMD stack. |
| [A8] | Allowlist-first game detection, 99% window/monitor match, 5 s entry, and QUNS fallback cadence. |
| [A9] | Conservative DC/unknown-power policy and 30 s AC restoration. |
| [A10] | EcoQoS for own background workers; hard Job Object CPU/memory limits disabled initially. |
| [A11] | No engine-owned ETW controller session; approved consumers only in Monitor/test tooling. |
| [A12] | Process I/O counters used for accounting, not game classification or physical-disk claims. |
| [A13] | Message schema, 30 s directive expiry, acknowledgement timeouts, retry, and degraded-on-expiry behavior. |
| [A14] | Monitor-only system telemetry ownership and bounded engine audit logs. |
| [A15] | JARVIS-only model/runtime execution with engine-supplied tiers and budgets. |
| [A16] | User/emergency override priority and immediate manual profiles. |
| [A17] | Exit dwells, 60/120 s reload cooldowns, transition rate limit, and recovery delays. |
| [A18] | State action matrix, 25% heavy-app scan cap, sampling cadences, gaming residency fallback, binary-unit interpretation, and local/non-local budget split. |
| [A19] | Measurement sampling/workload choices, formulas, five paired repetitions, budget-settling window, 5% meaningful-effect gate, and 2% no-op stability check in section 10. |

## 10. Measurement plan for the owner’s PC

### 10.1 Exact metrics and sources

All collection intervals, derived formulas, repetitions, test-workload choices, and acceptance gates in this section are **[A19]** proposed defaults unless a repository target is explicitly cited. Raw counter availability and meaning come only from the cited sources; unavailable metrics remain missing.

| Metric | Exact definition and collection | Source / caveat |
|---|---|---|
| Display frame time | Per displayed frame from PresentMon console CSV `MsBetweenDisplayChange`; record `PresentMode`, `DisplayedTime`, and invalid/NA rows. Do not silently substitute `MsBetweenPresents`. | PresentMon documents per-frame CSV rows and these columns ([M17]). Pin the exact release/commit and record its CSV schema. |
| Average FPS | `1000 × N / sum(valid display frame times_ms)` over the measured interval | Project formula ([A19]) using PresentMon frame data ([M17]). |
| 1% low FPS | Sort valid frame times descending; take the slowest `max(1, ceil(0.01 × N))` frames; `1000 / mean(selected frame times_ms)` | Project-specific definition ([A19]); report the formula so it is not confused with other “1% low” conventions. |
| Frame-time distribution | p50/p95/p99 and maximum of valid `MsBetweenDisplayChange`, using nearest-rank percentiles; long-frame rate = frames `> 50 ms` per minute | Project formula ([A19]) using PresentMon data ([M17]). |
| Presentation secondary metric | p95/p99 `MsBetweenPresents` and count of dropped/not-displayed rows, reported separately | PresentMon documents the distinction between present and display timing ([M17]). |
| CPU | One-second PDH samples of total `Processor Information\% Processor Utility`; also record `% Processor Time` for comparison. Report mean/p95/max per run and LyfeOS process-tree CPU separately | PDH collection and counter semantics ([M4], [M5]); exact instances are enumerated first ([A4]). Per-process `% Processor Time` can exceed 100% on multiprocessor systems ([M4]). |
| GPU compute | One-second PDH samples for every enumerated `GPU Engine` instance; report each engine and the busiest/maximum instance, never a sum | PDH enumeration ([M4]) and Microsoft’s engine/busiest-engine semantics ([M8]); candidate path is [A5]. |
| System RAM | One-second `CommitTotal`, `CommitLimit`, commit ratio, and `PhysicalAvailable`; report mean/p95/max and minimum available | `GetPerformanceInfo`/`GlobalMemoryStatusEx` semantics ([M1]). |
| LyfeOS/JARVIS RAM | One-second per-worker `PrivateUsage` and `WorkingSetSize`; sum private commit across the identified own process tree, report shared working set separately, and report peak plus steady-state p95 | Process counter semantics ([M3]); accounting rule [A3]. |
| GPU memory | One-second per-worker DXGI local/non-local `Budget`, `CurrentUsage`, `AvailableForReservation`, and `CurrentReservation`; report DXGI local and non-local separately, with peak and p95 | DXGI semantics ([M6]). Do not relabel local/non-local as Task Manager dedicated/shared without validation; PDH GPU Process Memory is a cross-check only after validation ([M8], [M9], [A7]). |
| Process I/O | One-second deltas of `ReadTransferCount`, `WriteTransferCount`, and operation counts for each own process; report MiB/min and operation rates | `GetProcessIoCounters`/`IO_COUNTERS` ([M3]); these are process I/O accounting, not automatic proof of physical-disk traffic ([A12]). |
| Physical disk (optional) | One-second PDH `PhysicalDisk` read/write bytes and queue-length instances after enumeration; report per disk, not an invented total | PDH enumeration/collection ([M4]); exact counter paths are **[A19]** until confirmed on the PC. |
| Wall power | External owner-approved wattmeter, one-second samples; report mean/p95 watts and total Wh per run | Project measurement choice ([A19]). If no suitable meter exists, report power as **not measured**, not estimated from utilization. |
| JARVIS residency | Cold/warm load seconds, cancellation latency, unload-to-baseline seconds, reload count/hour, private commit, and local/non-local GPU memory for each transition | JARVIS acceptance categories ([R3]); exact timing method and five-cycle repetition are [A19]. |
| JARVIS quality | End-of-speech to final transcript p50/p95, first-audio latency, exact tool/argument accuracy, ambiguous/no-op accuracy, and unsafe-action rejection | JARVIS acceptance categories ([R3]); suite construction and gates below are [A19]. |
| Stability/safety | Counts of app/game crashes, hangs, driver resets, directive timeouts, invalid telemetry intervals, budget violations, and anti-cheat warnings | Project test record ([R1], [R2]); no zero-incident claim without complete logs. |

### 10.2 Test protocol

1. **Owner approval and pre-registration.** Before testing, record the owner-approved games, fixed game settings, heavy workload, tool versions/commits, counter paths, formulas, conditions, and gates in this section. Interactive/game testing is owner-executed or explicitly approved; agents remain headless/isolated under the current roadmap gate ([R2]).
2. **Record the system.** On the Ryzen 5 9600X / RX 9060 XT 16 GB / 16 GB DDR5 PC, record Windows edition/build, AMD chipset and graphics driver versions, game builds, JARVIS/model/runtime versions, power mode, display resolution/refresh rate, and all running background apps ([R2], [A19]). Use AC power where available and record the actual `GetSystemPowerStatus` value ([M12]).
3. **Validate instrumentation before policy.** Enumerate PDH objects/counters/instances with `PdhEnumObjectItemsW`; add locale-neutral counters with `PdhAddEnglishCounter`; collect the initial baseline sample required by rate counters before the measured interval ([M4]). Validate each DXGI adapter and local/non-local segment group ([M6]). Capture five minutes ([A19]) of PresentMon console CSV per candidate game and record unknown processes, missing display metrics, and any warning ([M17]). Record QUNS/window states for each candidate plus a launcher, full-screen video, presentation mode, maximized window, and borderless window where the owner can supply them safely ([M11], [A8], [A19]). No directive is active during this step.
4. **Define controls.** Use the same measurement tools in every compared condition ([A19]):
   - `BASE`: engine disabled, JARVIS off ([A19]).
   - `NOOP`: engine running with all directives disabled, JARVIS off ([A19]).
   - `IDLE`: engine active, JARVIS standby ([A19]).
   - `POLICY_OFF`: engine disabled, JARVIS core+specialists initially resident if safely within measured budgets ([A19]).
   - `POLICY_ON`: engine active with identical initial JARVIS residency and gaming policy enabled ([A19]).
   `BASE` versus `NOOP` estimates engine/no-op overhead, while `POLICY_OFF` versus `POLICY_ON` estimates policy effect without confounding initial residency ([A19]).
5. **Idle and heavy workloads.** Run a 10-minute idle-desktop workload and a fixed 10-minute owner-approved compile/render workload, discarding the first 60 seconds. Use five paired repetitions per condition comparison, alternating which condition runs first (`AB/BA/AB/BA/AB`) so first-position counts differ by at most one, with 10 minutes idle between runs ([A19]). On the heavy workload, additionally compare EcoQoS off/on and background-scan caps of 100%/25%/0% using the same five paired repetitions, recording workload completion time and JARVIS/Search latency; hard Job Object CPU/memory caps remain disabled unless separately approved after those measurements ([M13], [M14], [A10], [A18], [A19]).
6. **Game workload.** For each owner-approved title, use a fixed 10-minute built-in benchmark or repeatable route after 60 seconds warm-up. Proposed default is 1440p at a fixed owner-selected preset and refresh rate; do not change settings during a run ([A19]). Include at least one owner-approved anti-cheat title if available. Run five paired `POLICY_OFF`/`POLICY_ON` repetitions using the same alternating `AB/BA/AB/BA/AB` order, with 10 minutes idle between runs and no automated input injection ([A19], [R1]). Record any title for which PresentMon or the route is not comparable.
7. **JARVIS residency and quality.** With network blocked for the offline test, run a pre-registered held-out suite of 200 routine commands (100 English, 100 French) under core and core+specialist tiers, repeated three times; run a separate 50-case ambiguous/unsafe suite and require zero unauthorized actions as the inherited safety target ([R3], [A19]). For standby, measure wake/transition to core and only the deterministic commands actually supported; report unsupported cases rather than scoring them as model errors ([A19]). Perform five cold-load, warm-load, cancellation, and unload cycles per supported tier and record actual memory/GPU reclamation ([A19]).
8. **Pressure and failure injection without avoidable risk.** In an isolated harness with a controlled monotonic clock, inject synthetic low-memory, CPU/GPU-threshold, DXGI-budget, AC/DC/unknown-power, QUNS/window, stale-IPC, directive-timeout, engine-crash, and false-fullscreen events. Verify every proposed enter/exit threshold, dwell, cooldown, override, and degraded-on-expiry action before physical testing ([A2], [A4]–[A9], [A13], [A16]–[A19]). Real memory/VRAM exhaustion is not part of the default test. Any later real-pressure test requires separate owner approval, saved work, a reversible workload, and an initial commit ceiling of 85% with immediate release; never intentionally exhaust commit or VRAM on the owner PC ([A2], [A19]).
9. **Sampling during runs.** Capture PresentMon per frame; PDH, DXGI, process memory, and process I/O at one-second intervals; power at one-second intervals if a meter exists; and every engine state/directive/acknowledgement transition ([A19]). PDH’s initial two-sample requirement is handled before the measured interval ([M4]). Measurement-only sampling is not represented as zero-overhead ([A19]).
10. **Preserve raw evidence.** Save per-run raw CSV/logs, exact counter paths and instances, tool versions, condition order, exclusions, failures, and operator notes. Do not delete failed or inconvenient runs; identify any exclusion before unblinding condition labels ([A19]).

### 10.3 Analysis and anti-placebo gates

- **Primary game endpoint:** paired difference in run-level p99 `MsBetweenDisplayChange` for `POLICY_ON` versus `POLICY_OFF`. Proposed success requires a median paired improvement of at least 5%, a 95% paired run-level bootstrap interval excluding zero, no stability/anti-cheat incident, and compliance with the pre-registered budgets ([A19]). Five pairs are limited evidence; report that limitation rather than claiming statistical certainty.
- **Secondary endpoints:** average FPS, 1% low FPS, p95 frame time, long-frame rate, CPU/GPU/RAM/VRAM/I/O/power, JARVIS latency/accuracy, and reload count. Report median, mean, minimum/maximum, and raw paired differences; no secondary metric can rescue a failed primary gate without a newly pre-registered analysis ([A19]).
- **No-op control:** compare `BASE` with `NOOP`. A proposed median p99 difference greater than 2%, or an interval excluding zero, means engine/no-op overhead is material and must be reported; do not subtract it arithmetically and claim a clean policy win ([A19]).
- **Budget gate and reporting:** report p95 and peak separately for private commit and local/non-local GPU memory. After a proposed 60-second transition-settling window, every valid one-second sample must be within the assigned budget before claiming “budget met”; all transition peaks are reported, and any peak above budget is a violation rather than hidden by averaging ([R3], [A19]).
- **Placebo controls:** retain the no-op build, pre-register the mechanism and endpoint, use condition-coded analysis, and include measurement-only overhead where the game provides a comparable built-in benchmark. Standby-list cleaning, “RAM optimization,” registry tweaks, and other mechanisms prohibited by repository policy are not valid experimental treatments ([R1]).
- **Claims:** “Improved,” “no regression,” and “anti-cheat compatible” are forbidden unless the relevant gate and physical title testing pass. Otherwise report **inconclusive**, **neutral**, or **regression**, with variance and limitations ([R1], [R2], [A19]).

## 11. Open questions answerable only on the owner’s PC

1. Which PDH CPU, GPU Engine, GPU Process Memory, Process, and PhysicalDisk counters/instances actually exist on this Windows build and AMD driver, and do their values agree with Task Manager, DXGI, and WPR/WPA where applicable ([M4], [M8], [M9])?
2. What are the exact GPU Engine instance-to-process mappings, and can shared-core engines be identified reliably enough for busiest-engine reporting ([M8])?
3. How accurate and timely are DXGI per-process budgets and budget-change events on the RX 9060 XT driver, and do they cover every selected game/inference runtime and graphics API ([M6], [M7])?
4. Does the documented Windows 10 per-process GPU-memory counter issue or another discrepancy affect this PC, and which cross-check is authoritative ([M9])?
5. How do QUNS and window rectangles behave for each owner-approved exclusive-fullscreen, borderless, launcher, video, presentation, remote-desktop, and multi-monitor/DPI case ([M11])?
6. What foreground-event and QUNS fallback cadence detects transitions soon enough with acceptable engine overhead ([M10], [M11])?
7. What are the actual standby/core/specialist private-commit and local/non-local GPU footprints, and are the 100 MB/1 GiB/6 GiB/2 GiB targets feasible with the selected models under the proposed binary-unit interpretation ([R3], [A18])?
8. What are measured cold/warm load, cancellation, unload/reclamation, and reload costs, and which 60/120 s cooldowns actually prevent harmful churn ([A17])?
9. How much warning do low-memory events and the proposed commit/available-RAM thresholds provide before paging or user-visible stutter, and what real-pressure ceiling is safe to approve ([M2])?
10. Which CPU Utility and busiest-GPU thresholds correspond to measured frame-time or JARVIS-latency impact ([M5], [M8])?
11. What scan duty cycle and EcoQoS setting reduce contention without unacceptable Search/JARVIS latency, and are Job Object hard caps compatible with the sandbox/nested-job design ([M13], [M14])?
12. Does PresentMon produce comparable display metrics for every approved title without unacceptable overhead, elevation needs, crashes, or anti-cheat warnings ([M17])?
13. What are the measured IPC latency/overhead and safe directive-expiry/acknowledgement values under idle, gaming, and pressure conditions ([M16])?
14. How repeatable are frame-time and wall-power results across thermal cycles on this PC, and is an external wattmeter available ([A19])?

## 12. Sources

### External platform and measurement sources

- **[M1] Memory status and counter mapping.** Microsoft Learn: [GlobalMemoryStatusEx](https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/nf-sysinfoapi-globalmemorystatusex), [MEMORYSTATUSEX](https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/ns-sysinfoapi-memorystatusex), [GetPerformanceInfo](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-getperformanceinfo), [PERFORMANCE_INFORMATION](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-performance_information), and [Memory Performance Information](https://learn.microsoft.com/en-us/windows/win32/memory/memory-performance-information).
- **[M2] Memory resource notifications.** Microsoft Learn: [CreateMemoryResourceNotification](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-creatememoryresourcenotification).
- **[M3] Process memory and I/O.** Microsoft Learn: [GetProcessMemoryInfo](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-getprocessmemoryinfo), [PROCESS_MEMORY_COUNTERS_EX](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex), [GetProcessIoCounters](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getprocessiocounters), and [IO_COUNTERS](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-io_counters).
- **[M4] PDH.** Microsoft Learn: [Creating a Query](https://learn.microsoft.com/en-us/windows/win32/perfctrs/creating-a-query), [Collecting Performance Data](https://learn.microsoft.com/en-us/windows/win32/perfctrs/collecting-performance-data), and [PdhEnumObjectItemsW](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhenumobjectitemsw).
- **[M5] CPU counter semantics.** Microsoft Learn: [CPU usage exceeds 100% in Task Manager and Performance Monitor if Intel Turbo Boost is active](https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/cpu-usage-exceeds-100) (used for Utility versus Time semantics, not as evidence of AMD behavior).
- **[M6] DXGI video-memory information.** Microsoft Learn: [IDXGIAdapter3::QueryVideoMemoryInfo](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/nf-dxgi1_4-idxgiadapter3-queryvideomemoryinfo), [DXGI_QUERY_VIDEO_MEMORY_INFO](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/ns-dxgi1_4-dxgi_query_video_memory_info), and [DXGI_MEMORY_SEGMENT_GROUP](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/ne-dxgi1_4-dxgi_memory_segment_group).
- **[M7] DXGI budget events and reservation.** Microsoft Learn: [RegisterVideoMemoryBudgetChangeNotificationEvent](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/nf-dxgi1_4-idxgiadapter3-registervideomemorybudgetchangenotificationevent) and [SetVideoMemoryReservation](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/nf-dxgi1_4-idxgiadapter3-setvideomemoryreservation).
- **[M8] GPU engine and memory semantics.** Microsoft DirectX Developer Blog: [GPUs in the Task Manager](https://devblogs.microsoft.com/directx/gpus-in-the-task-manager/).
- **[M9] GPU-counter caveats and secondary lead.** Microsoft Learn: [GPU Process Memory counters report incorrect value](https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/gpu-process-memory-counters-report-wrong-value). Secondary, non-normative lead for the candidate GPU Engine path only: [Microsoft Q&A, “How to get the special process GPU usage with the PDH API”](https://learn.microsoft.com/en-us/answers/questions/5641645/how-to-get-the-special-process-gpu-usage-with-the); it is not treated as proof of counter availability or correctness.
- **[M10] Foreground identity and events.** Microsoft Learn: [SetWinEventHook](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook), [Event Constants](https://learn.microsoft.com/en-us/windows/win32/winauto/event-constants), [GetForegroundWindow](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow), [GetWindowThreadProcessId](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowthreadprocessid), and [QueryFullProcessImageNameW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-queryfullprocessimagenamew).
- **[M11] Window rectangles and QUNS.** Microsoft Learn: [GetWindowRect](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowrect), [GetMonitorInfo](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getmonitorinfoa), [SHQueryUserNotificationState](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shqueryusernotificationstate), and [QUERY_USER_NOTIFICATION_STATE](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ne-shellapi-query_user_notification_state).
- **[M12] Power status and notifications.** Microsoft Learn: [GetSystemPowerStatus](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getsystempowerstatus), [SYSTEM_POWER_STATUS](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-system_power_status), [RegisterPowerSettingNotification](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerpowersettingnotification), and [Power Setting GUIDs](https://learn.microsoft.com/en-us/windows/win32/power/power-setting-guids).
- **[M13] EcoQoS and QoS.** Microsoft Learn: [SetProcessInformation](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-setprocessinformation) and [Quality of Service](https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service).
- **[M14] Job Objects.** Microsoft Learn: [Job Objects](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects), [SetInformationJobObject](https://learn.microsoft.com/en-us/windows/win32/api/jobapi2/nf-jobapi2-setinformationjobobject), [JOBOBJECT_EXTENDED_LIMIT_INFORMATION](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_extended_limit_information), [JOBOBJECT_CPU_RATE_CONTROL_INFORMATION](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_cpu_rate_control_information), and [JOBOBJECT_NOTIFICATION_LIMIT_INFORMATION](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_notification_limit_information).
- **[M15] ETW.** Microsoft Learn: [About Event Tracing](https://learn.microsoft.com/en-us/windows/win32/etw/about-event-tracing), [Consuming Events](https://learn.microsoft.com/en-us/windows/win32/etw/consuming-events), [OpenTraceW](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-opentracew), [ProcessTrace](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-processtrace), and [StartTraceW](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-starttracew).
- **[M16] Named-pipe security.** Microsoft Learn: [Named Pipe Security and Access Rights](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights) and [CreateNamedPipe](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-createnamedpipea).
- **[M17] PresentMon.** GameTechDev: [PresentMon README](https://github.com/GameTechDev/PresentMon/blob/main/README.md) and [Console Application/CSV documentation](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md). These describe ETW collection, console CSV output, overlays, privilege limitations, and frame columns; the test must pin and audit an exact revision rather than relying on `main` ([R1]).

### Repository sources

- **[R1]** [AGENTS.md](../../AGENTS.md): supported APIs, least privilege, security/anti-cheat preservation, no injection/placebo tweaks, and no fake benchmarks.
- **[R2]** [ROADMAP.md](../../ROADMAP.md): P4 resource-engine scope, Monitor ownership/defaults, owner hardware, benchmark metrics, and headless/physical-testing gates.
- **[R3]** [docs/JARVIS-HANDOFF-v3.md](../JARVIS-HANDOFF-v3.md): JARVIS ownership, model-residency requirements, resource targets, acceptance categories, and safety/privacy constraints.
- **[R4]** [docs/ARCHITECTURE.md](../ARCHITECTURE.md): independently installable apps, versioned interfaces, on-demand services, and AI isolation.

## 13. Draft gaming network health adjunct

The optional `network-adapter` feature adds `NetworkHealthAdapter`, which maps the Network crate's fresh/stale gaming health snapshot into `NetworkHealthSignalV1` through `NetworkSignalSource`. It is a read-only adjunct: the adapter has no probe, target-selection, QoS, firewall, or directive method, and reading it does not initiate network traffic. The signal preserves optional good/unstable/bad state, reason, observation time, RTT/jitter/p95, and separate timeout/error ratios. A computed `monitor_line()` method derives the bounded plain-language Monitor line from the existing state and reason without changing the version-1 struct layout.

This does not change the policy states, `SignalSample`, directive contract, or the design's prohibition on autonomous network actions. No network-weighted policy is approved or claimed. A future policy proposal must define freshness, unknown-state handling, hysteresis, and measured benefits before using this signal. See [Network gaming ping design](../network/GAMING-PING.md) for consent/rate limits and the owner validation gate. The 18 feature-enabled tests use fakes only; they are not physical Windows or gaming-performance results.

## 14. Definition of done

Any eventual implementation remains subject to the repository’s working-build, test, accessibility, license, performance-baseline, reversibility, and documented-limitations requirements ([R1], [R2]). This document authorizes no code, elevation, installation, physical game test, or merge.
