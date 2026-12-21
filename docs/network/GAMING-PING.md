# Gaming ping monitor design

Status: **implemented in this draft PR; physical validation pending**. Thresholds and overhead figures are proposed engineering limits, not measured gaming-performance results. No physical Windows probe has been run. The implementation preserves the explicit-consent and read-only boundaries below.

## Goal and non-goals

Provide an on-demand gaming network health signal for a target the user selects: an IPv4 address, a hostname, one explicitly selected adapter's unambiguous IPv4 gateway, or an explicitly selected public DNS provider. Measure RTT, mean absolute RTT variation (jitter), and timeout/error outcomes over a bounded rolling window. Expose `good`, `unstable`, or `bad` only when fresh evidence is sufficient; otherwise expose no state (`None`) and a reason.

The monitor does not change network settings, routes, DNS, QoS, firewall rules, adapters, or game settings. It has no background thread, startup hook, telemetry upload, implicit target, or implicit history file. Constructing the monitor and reading health do not probe. Only an explicit host call to `GamingPingMonitor::poll` can probe, and only after the configured minimum interval has elapsed since the previous completed attempt. Persistence requires a separate explicit `--history-file` option after a poll; see [HISTORY.md](HISTORY.md).

ICMP echo is active measurement, not passive collection. A timeout is a **loss indicator**, not proof of packet loss; a firewall, target, VPN, or ICMP policy can produce the same result. Probe errors remain separate from timeouts and are never included in the timeout denominator. ICMP results do not establish game-server or game-traffic performance.

## Supported Windows API boundary

| Operation | Supported API | Boundary and source |
|---|---|---|
| Open/close an IPv4 ICMP handle | `IcmpCreateFile`, `IcmpCloseHandle` | Handle is scoped to one explicit probe and closed by RAII. Microsoft lists no Administrator requirement; policy and firewall behavior still require owner testing. [IcmpCreateFile](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpcreatefile), [IcmpCloseHandle](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpclosehandle) |
| Send one IPv4 echo request | `IcmpSendEcho` | Synchronous, one chosen destination, caller-bounded timeout, no IP options. The aligned reply buffer is sized to at least either architecture's reply layout plus 32 payload bytes and the documented extra eight bytes. [IcmpSendEcho](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpsendecho) |
| Read RTT and status | `ICMP_ECHO_REPLY32` on 64-bit Windows; `ICMP_ECHO_REPLY` on 32-bit Windows | The shared 12-byte address/status/RTT header is read with checked offsets rather than a pointer-sized Rust struct cast. `IP_SUCCESS` becomes a reply, `IP_REQ_TIMED_OUT`/`ERROR_TIMEOUT` becomes a timeout, and other statuses become errors. Reply address must match the selected destination. [ICMP_ECHO_REPLY](https://learn.microsoft.com/en-us/windows/win32/api/ipexport/ns-ipexport-icmp_echo_reply), [ICMP_ECHO_REPLY32](https://learn.microsoft.com/en-us/windows/win32/api/ipexport/ns-ipexport-icmp_echo_reply32) |
| Resolve a user-chosen hostname | `WSAStartup`, `GetAddrInfoW` with `AF_INET`, `FreeAddrInfoW`, `WSACleanup` | Resolution occurs only during an explicit poll for that hostname. The first returned IPv4 address is used and reported as `resolved_target`; there is no secondary-host fallback. [GetAddrInfoW](https://learn.microsoft.com/en-us/windows/win32/api/ws2tcpip/nf-ws2tcpip-getaddrinfow), [FreeAddrInfoW](https://learn.microsoft.com/en-us/windows/win32/api/ws2tcpip/nf-ws2tcpip-freeaddrinfow), [WSAStartup](https://learn.microsoft.com/en-us/windows/win32/api/winsock/nf-winsock-wsastartup) |
| Resolve a chosen adapter gateway | Existing `GetAdaptersAddresses` collector | The user supplies the adapter ID. Exactly one distinct IPv4 gateway on that up adapter is required; zero or multiple choices are errors. The caller can instead supply an explicit IPv4 address. [GetAdaptersAddresses](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getadaptersaddresses) |

IPv6 is rejected in this version rather than silently resolving or probing a different address family. A future IPv6 backend must use the documented `Icmp6CreateFile`/`Icmp6SendEcho2` family and separate owner tests. No administrator-only API, network-control API, packet-content inspection, or third-party probe service is used.

## Consent, rate, and privacy limits

- `ProbeTarget` is required at construction. `PublicDnsProvider` merely names Cloudflare (`1.1.1.1`), Google (`8.8.8.8`), or Quad9 (`9.9.9.9`); it does not select itself. There is no implicit public target.
- The example's live mode requires both `--live` and exactly one explicit target option. Fake mode performs no OS networking. Tests use only fakes and documentation-reserved addresses; CI never runs live mode.
- Default interval: **2 seconds after the previous completed attempt**. Valid intervals are 2–60 seconds. Default timeout: **1 second**, always no greater than the interval and capped at 5 seconds.
- Payload: **32 zero bytes**, fixed by the implementation. No timestamp, user identifier, game data, or unique cookie is placed in the packet. At the default rate this is at most 0.5 requests/second; “no noticeable load” is a design goal, not a measured claim.
- Default in-memory retention: **150 samples or 5 minutes**, whichever removes data first. Capacity is bounded to 10–1,000 samples. Samples are not persisted unless the caller separately opts into the bounded history file described in [HISTORY.md](HISTORY.md).
- Snapshot output contains the monotonic `observed_at` timestamp, user-selected target, latest resolved IPv4 address, and a display-ready `monitor_line`. `observed_at` is not wall-clock time. History uses a separate caller-supplied Unix timestamp only after an explicit poll. Consumers must apply their own retention/redaction policy before logging or sharing either output.
- Name resolution and ICMP can block in OS code. The core is synchronous and has no cancellation claim; interactive hosts must isolate calls and apply their own cancellation boundary.

## Rolling model and measurements

`RollingLatencyWindow` stores the existing `ProbeSample`/`ProbeOutcome` values in monotonic order and produces the existing `LatencySeries`. It enforces capacity and age bounds, rejects regressing timestamps, and keeps timeout and error outcomes distinct.

`LatencyStats` retains reply count, timeout count, error count, timeout ratio, mean RTT, and nearest-rank p95 RTT, and adds jitter. Jitter is the mean of `abs(current RTT - previous RTT)` between successive successful replies in arrival order; timeouts and errors do not contribute a RTT delta. Timeout ratio is `timeouts / (replies + timeouts)`. Error ratio is reported separately as `errors / all samples`.

## Health state and reasons

A verdict requires fresh data and at least **10 measured samples** (`replies + timeouts`). Good also requires at least two replies so jitter exists. Missing, stale, or insufficient data returns `state: None`; it is never coerced to good or bad. Data becomes stale after **10 seconds** by default, with valid stale intervals bounded to at least two probe intervals and no more than the retention window.

| State | Proposed threshold (any matching condition) | Reason content |
|---|---|---|
| `bad` | timeout ratio ≥ 5%; p95 RTT ≥ 150 ms; jitter ≥ 50 ms | Lists each matching measurement and says timeouts can indicate loss or blocked ICMP without proving a cause. |
| `unstable` | timeout ratio ≥ 1%; p95 RTT ≥ 80 ms; jitter ≥ 20 ms; error ratio ≥ 5% | Lists each warning and explicitly says errors are not counted as loss. |
| `good` | no bad/unstable condition, sufficient fresh samples, and jitter available | Reports p95, jitter, and timeout ratio while noting that ICMP may not match game traffic. |

Bad conditions take priority over unstable conditions. These values align the existing 5%/150 ms latency advice with the new bad state; they are not universal gaming SLOs.

Every snapshot also has a bounded, single-line `monitor_line()` for a Monitor display: a static `Good:`, `Unstable:`, `Bad:`, or `Unknown:` explanation followed by the evidence-based reason. Control characters and repeated whitespace are collapsed and the result is capped at 320 Unicode characters. Unknown is explicit; it is never presented as good. This is a display-ready contract, not a claim that a Monitor UI exists in this branch. [HISTORY.md](HISTORY.md) specifies the exact lines, persistence, and historical query behavior.

## Resource Engine adapter

The optional `resource-engine/network-adapter` feature maps `GamingHealthSnapshot` into a versioned `NetworkHealthSignalV1` through the object-safe `NetworkSignalSource` trait. `NetworkHealthAdapter` accepts `Arc<dyn GamingHealthSource>` and only calls `read_gaming_health`; it has no poll, target-selection, or control method. `GamingHealthSource` is also implemented for `Mutex<GamingPingMonitor>`, allowing a host to share explicit polling with read-only consumers.

The signal carries contract version, sequence, monotonic observation time, selected target, optional state, freshness, plain-language reason, sample/outcome counts, RTT/jitter/p95, and separate timeout/error ratios. Its computed `monitor_line()` method derives the same bounded Monitor explanation from the existing state/reason without changing the version-1 struct layout. This PR does **not** add network state to Resource Engine policy directives or claim autonomous contention management; a separate policy change must define how this optional signal is weighted.

## Automation trigger

The optional `automation-core/network-trigger` feature evaluates read-only health snapshots and emits a `NetworkTriggerEvent` containing the existing `UserTrigger`, state, and reason. Supported transitions are `entered-unstable`, `entered-bad`, and `recovered-good`, with source `network.gaming`.

The first valid snapshot establishes a baseline and emits nothing. Unknown/stale snapshots emit nothing and reset the baseline. Only a later transition into the configured state emits an event. The event can populate `Trigger::user_defined`; it is data, not a subscription or approval. Automation must still perform its existing dry run, explicit consent, exact-permission checks, audit, and stop handling. This feature adds no action, network permission, listener, or autonomous execution.

## Validation and owner gate

- Linux tests use `FakePingProbe` and `FakeClock` for target validation, rate limiting, payload/timeout limits, rolling retention, jitter, timeout/error separation, every health state, stale/insufficient data, adapter mapping, and trigger transitions. History tests cover opt-in/create-new behavior, canonical round trips, strict UTC/leap dates, query boundaries, time/byte retention, corrupt/oversized input, nonmonotonic rejection, and real CLI demo/query/error paths. Monitor lines are tested for every state, sanitization, and length.
- Windows GNU/MSVC checks compile the live backend and history replacement wrapper. Native Windows CI runs only fake scenarios, synthetic history files, and non-network invalid-input tests; it does not send ICMP or DNS traffic. Neither compilation nor CI is a physical-PC result.
- The owner runbook adds explicit live IPv4, hostname, gateway, and public-DNS cases, optional history recording/query, rate/destination verification, timeout/error interpretation, Monitor lines, and Resource Engine/Automation fake integration checks. Live results must be recorded from the owner's PC and are not inferred from compilation or GitHub runners.
