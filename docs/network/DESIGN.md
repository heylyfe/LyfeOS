# Network diagnostics core design

## Scope

The P3 Network core provides point-in-time, read-only diagnostics for Windows 11. It reports adapter state and IP configuration, Network List Manager (NLM) connectivity, an active DNS health probe, and available per-adapter performance counters. It also produces a short list of findings; every finding retains the evidence that produced it.

The `network` window adds a one-click **Why is it slow?** check with one plain answer and a copyable evidence panel. It is not a resident service. Opening the window takes no sample and sends nothing; only the button calls the diagnostic backend. Rate counters remain unavailable during the first collection and until at least one second has elapsed since the previous successful collection, as required by PDH.

The crate also provides platform-neutral latency/timeout timeline and closed-window usage reconciliation models. These transform caller-supplied synthetic or collected data; they do not start probes, query Windows, or collect per-app usage themselves.

The optional [gaming ping monitor](GAMING-PING.md) is a separate explicit-consent consumer of the latency model. It supports user-selected IPv4/hostname/gateway/public-DNS targets, low-rate ICMP echo, a bounded rolling window, and read-only Resource Engine/Automation signals. Construction and health reads never probe; only an explicit `GamingPingMonitor::poll` call can send a probe. [Opt-in health history](HISTORY.md) is a separate bounded file store: it records nothing unless the caller supplies a path after an explicit poll, and its read-only query answers whether the latest nearby snapshot was good, unstable, bad, or unknown.

## Supported API boundary

| Diagnostic | Supported Windows API | Data used | Source |
|---|---|---|---|
| Adapter list, operational state, link speed | `GetAdaptersAddresses` with `AF_UNSPEC`, `GAA_FLAG_INCLUDE_ALL_INTERFACES`, and `GAA_FLAG_INCLUDE_GATEWAYS` | `IP_ADAPTER_ADDRESSES_LH`: adapter name, friendly name, description, type, `OperStatus`, MTU, transmit/receive link speed | [GetAdaptersAddresses](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getadaptersaddresses), [IP_ADAPTER_ADDRESSES_LH](https://learn.microsoft.com/en-us/windows/win32/api/iptypes/ns-iptypes-ip_adapter_addresses_lh) |
| IP configuration | The linked lists returned by `GetAdaptersAddresses` | `FirstUnicastAddress`, `FirstGatewayAddress`, and `FirstDnsServerAddress`; IPv4 and IPv6 socket addresses | [IP_ADAPTER_ADDRESSES_LH](https://learn.microsoft.com/en-us/windows/win32/api/iptypes/ns-iptypes-ip_adapter_addresses_lh), [SOCKET_ADDRESS](https://learn.microsoft.com/en-us/windows/win32/api/ws2def/ns-ws2def-socket_address) |
| Machine connection status | `INetworkListManager::GetConnectivity` | `NLM_CONNECTIVITY` flags for IPv4/IPv6 subnet, routed/local network, Internet, and no-traffic states | [GetConnectivity](https://learn.microsoft.com/en-us/windows/win32/api/netlistmgr/nf-netlistmgr-inetworklistmanager-getconnectivity), [NLM_CONNECTIVITY](https://learn.microsoft.com/en-us/windows/win32/api/netlistmgr/ne-netlistmgr-nlm_connectivity) |
| DNS health | `DnsQuery_W` for an A record, followed by `DnsRecordListFree` | Success or a DNS status code for a caller-configured name; the default is the IANA-reserved `example.com`. Cache and hosts-file bypass flags prevent a cached or local answer from being presented as server health. | [DnsQuery_W](https://learn.microsoft.com/en-us/windows/win32/api/windns/nf-windns-dnsquery_w) |
| Explicit slow-check echo probes | `IcmpCreateFile`, `IcmpSendEcho`, and `IcmpCloseHandle`; hostname targets also use `GetAddrInfoW` | At most three 32-byte IPv4 echo requests after one button click: the selected router, Cloudflare public DNS `1.1.1.1`, and the entered website. Each ICMP wait is capped at 750 ms; local evidence can stop the sequence earlier. | [IcmpSendEcho](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpsendecho) |
| Per-adapter performance | PDH `PdhOpenQuery`, `PdhMakeCounterPathW`, `PdhAddEnglishCounterW`, `PdhCollectQueryData`, `PdhGetFormattedCounterValue`, `PdhRemoveCounter`, and `PdhCloseQuery` | `Network Interface` instances for `Bytes Received/sec`, `Bytes Sent/sec`, and `Output Queue Length`; unavailable counters remain explicitly unavailable | [Performance Counters](https://learn.microsoft.com/en-us/windows/win32/perfctrs/performance-counters-portal), [PdhAddEnglishCounterW](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhaddenglishcounterw), [PdhCollectQueryData](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhcollectquerydata), [PdhGetFormattedCounterValue](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhgetformattedcountervalue), [counter status codes](https://learn.microsoft.com/en-us/windows/win32/perfctrs/checking-pdh-interface-return-values), [collecting performance data](https://learn.microsoft.com/en-us/windows/win32/perfctrs/collecting-performance-data) |
| COM lifetime and error reporting | `CoInitializeEx`, `CoCreateInstance`, `CoUninitialize`, and Windows `HRESULT`/system status codes | Apartment-lifetime management and operational error context | [COM initialization](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-coinitializeex), [CoCreateInstance](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-cocreateinstance) |

No registry edits, Netsh commands, WMI method calls, driver changes, firewall changes, adapter resets, DNS changes, route changes, QoS changes, or undocumented NCSI interfaces are used. The inspector's DNS query, the gaming monitor's explicitly polled ICMP echo/chosen-hostname resolution, and the Network window's disclosed button-triggered DNS/ICMP checks are the only active network operations; all other collection is passive. The gaming monitor has no implicit target or background scheduler, and the Network window has no target activity before its button is pressed. The crate has no Linux production backend; Linux uses fakes and synthetic examples only.

Direct Rust dependencies are the target-specific `windows` crate for diagnostics, `windows-sys` for the thin Win32 shell, and the first-party `design-tokens` crate for the shared UI. Exact versions, licenses, upstream links, transitive dependencies, first-party license-metadata limitations, and redistribution limits are recorded in [the crate SBOM](../../apps/network/SBOM.md) and `apps/network/Cargo.lock`.

## Interface and data model

`NetworkDiagnostics` has one object-safe method:

```rust
fn sample(&mut self) -> Result<Snapshot, DiagnosticError>;
```

`WindowsDiagnostics` implements the trait with the APIs above. `FakeDiagnostics` implements it with caller-supplied snapshots or errors so all summary and sequencing tests run on Linux. The mutable receiver allows PDH rate counters to retain their previous collection and allows fakes to return ordered samples. Calls are synchronous and can block. The Network window deliberately keeps its explicit button check on the UI thread rather than creating a worker or background operation, so the window can pause while DNS/ICMP calls finish; each ICMP wait is bounded at 750 ms, while DNS uses the Windows-managed query timeout. There is no cancellation or background scheduler in this version.

A `Snapshot` contains:

- `adapters`: stable adapter ID, names, kind, operational state, MTU, link speeds, unicast addresses, gateways, DNS servers, and optional performance values.
- `connectivity`: the raw NLM flags plus typed accessors; raw flags remain available as evidence.
- `dns`: the probe name and `Success`, `Failed { status }`, or `NotConfigured` outcome. The backend probes only when at least one up adapter reports a DNS server; otherwise it returns `NotConfigured`. A failed query is diagnostic data, not a collector failure.
- `issues`: non-fatal collection failures, including the operation, status code, and adapter ID when relevant.

Failure of `GetAdaptersAddresses`, COM/NLM initialization, or the NLM connectivity call returns `DiagnosticError` because a partial snapshot could misleadingly suggest that no adapter or network exists. PDH counter failures are recorded in `issues` and do not erase adapter, connectivity, or DNS evidence. Missing counters are never rendered as zero.

PDH instance names are constructed from the adapter friendly name with `PdhMakeCounterPathW`. A counter that Windows cannot resolve is reported as unavailable; the implementation must not substitute aggregate counters or guess a different adapter's instance. Both `PDH_CSTATUS_VALID_DATA` and `PDH_CSTATUS_NEW_DATA` are accepted as valid values. Rate values are withheld until at least one second has elapsed between successful collections. Adapter/counter associations and counter behavior still require validation on physical Windows 11 hardware.

## One-click slow-check window

`run_slow_check` is platform-neutral decision code over `NetworkDiagnostics` and `PingProbe`; the Win32 shell supplies the live backends only after a valid button click, and tests supply `FakeDiagnostics`/`FakePingProbe`. Website input is trimmed and restricted to nonempty DNS labels of at most 63 ASCII letters, digits, or hyphens, with no leading/trailing hyphen or empty label. URLs, whitespace, underscores, and invalid input are rejected before sampling or probing.

The check prefers an up adapter with an IPv4 gateway (Ethernet, then wireless, then other kinds, because Windows normally prefers the cable), falls back to an up adapter, and shows adapter/state, link speed, DNS outcome, the NLM Internet flag, and each completed RTT/timeout/error. Its heuristic answers are deliberately qualified:

| Evidence | Answer |
|---|---|
| Selected wireless adapter is down or has no IP address | Likely my Wi-Fi; no ICMP probe is sent. |
| Up adapter has no IP address (wired), no gateway, or wired gateway RTT is at least 50 ms | Likely my router; missing local configuration stops before external probes. |
| Wireless gateway RTT is at least 50 ms | Likely my Wi-Fi; router load can produce the same evidence, and external probes stop. |
| Gateway probe times out or errors | Inconclusive; Wi-Fi, router, firewall, and ICMP blocking remain possible, and external probes stop. |
| Gateway is healthy; provider-path and website replies are both at least 150 ms | Likely my provider (internet path). |
| Gateway/provider path are healthy; website RTT is at least 150 ms, or at least 50 ms and three times the provider-path RTT | Likely that website. |
| Provider path is slow and the website times out, or both external probes time out while NLM reports no Internet flag | Likely my provider (internet path). |
| Healthy, mixed, contradictory, or probe-error evidence | Inconclusive; the app does not force one of the four causes. |

"Provider path" means the route beyond the local router. Cloudflare public DNS is only a disclosed probe target, not an identification of the user's ISP. A website timeout with a healthy provider-path reply is marked likely website, but ICMP blocking can still produce that evidence. Every non-inconclusive answer retains its heuristic caveat; no verdict changes settings or claims proof.

One click takes one `WindowsDiagnostics` sample, including one uncached DNS A query for the entered hostname, then sends up to three 32-byte ICMP echo requests with 750 ms timeouts: the selected IPv4 router, `1.1.1.1`, and the resolved website IPv4 address. It sends no HTTP request or page content, saves no history, and uploads no results. Probe packets and name-resolution traffic necessarily expose the PC's network source to those disclosed destinations. The window starts no thread, timer, service, or background monitor and requests no administrator token. Its evidence edit control is read-only but selectable/copyable.

## Platform-neutral insight models

`LatencySeries` accepts nondecreasing caller-supplied elapsed timestamps and `Reply`, `Timeout`, or `Error` outcomes. It reports reply/timeout/error counts, mean RTT, nearest-rank p95 RTT, mean absolute successive-reply jitter, and a timeout ratio whose denominator is replies plus timeouts; errors remain visible but are excluded from that ratio. The text renderer shows peak RTT per time bucket and separate timeout/error/mixed markers, with at most 256 columns. A timeout ratio of at least 5% produces cautious possible-loss/blocked-probe advice, while p95 RTT of at least 150 ms produces high-latency advice. These are heuristic thresholds, not proof of loss, Wi-Fi quality, or a faulty router/ISP. `LatencySeries` itself starts no active probe or history store; the separate gaming monitor supplies samples only after explicit polling.

`reconcile_closed_window` accepts a `UsageWindow` containing aggregate and attributed totals. It rejects zero granularity, invalid/open/misaligned windows, empty or conflicting attribution IDs, arithmetic overflow, and attributed bytes exceeding aggregate bytes. Duplicate IDs are combined with checked arithmetic; applications are ranked by total bytes and then ID for deterministic output. The residual `aggregate - attributed` remains a separate `Unattributed` bucket and is never assigned to an app. Rendering shows at most five apps plus the residual and caps bars at 256 columns. Residual share of at least 20% produces an unattributed-usage message; otherwise a top app at 50% or more produces dominant-app advice. No live attributed-usage collector is included.

The `insights` example uses fixed synthetic inputs on every OS. Its output demonstrates calculations and advice only; it is not a Windows measurement.

## Findings and evidence

`summarize(&Snapshot)` returns structured findings. Each variant stores its evidence rather than only a human-readable string. `Finding::evidence_summary` formats that evidence, and `Summary::evidence_report` combines it with the finding message. `Summary::issue_count` reports non-fatal collection issues without claiming that all optional data is complete. The `inspect` example prints these reports for live Windows samples or explicitly synthetic `--fake` scenarios on any OS.

| Finding | Required evidence and rule | Required qualification |
|---|---|---|
| `NoAdapter` | `GetAdaptersAddresses` returned an empty adapter list. | Says no adapter was reported in this sample, not that hardware is absent. |
| `NoGateway` | At least one adapter is up, and no up adapter reports a gateway. Evidence lists the up adapters and confirms a gateway count of zero. | Does not claim that a down or disconnected adapter has a missing gateway. |
| `DnsNotConfigured` | No up adapter reports a DNS server and the probe was not run. Evidence lists the up adapters. | Distinguishes missing configuration from a failed DNS query. |
| `DnsFailing` | The active query returned a non-success DNS status. Evidence includes the query name and raw status. | A single failed name/query does not prove every DNS name or server is broken. |
| `CaptivePortalSuspected` | NLM reports local/subnet connectivity but no IPv4 or IPv6 Internet flag; at least one up adapter has a gateway; and the uncached DNS probe succeeded. Evidence includes raw NLM flags, gateway addresses, and the successful query. | This is only a heuristic. Upstream, routing, firewall, or NLM detection failures can produce the same evidence; the result must not be presented as confirmation. |

If none of these rules match, the summary says only that no targeted fault was detected in this sample. It does not claim that Internet access is healthy. Non-fatal `issues` increment `issue_count` and remain visible to callers; expected first-sample or short-interval rate unavailability is not counted as an error.

## Non-goals

- No connect, disconnect, enable, disable, repair, reset, rename, or configuration operation.
- No captive-portal login, credential collection, browser automation, or arbitrary HTTP probing.
- No claim that NLM Internet flags or one DNS query prove end-to-end application connectivity.
- No background monitor, traffic content inspection, implicit/background gaming probe, implicit history file, unbounded historical database, live per-process/attributed-usage collector, cloud backend, telemetry, or diagnostic-result upload. Explicit user-targeted gaming ICMP polling is governed by [GAMING-PING.md](GAMING-PING.md); separately opted-in, bounded snapshots and read-only historical queries are governed by [HISTORY.md](HISTORY.md). The Network window's explicit active probes are bounded by the section above.
- No Linux implementation disguised as the Windows backend; Linux executes deterministic fake-backed tests and explicitly synthetic inspector scenarios only.

## Known limitations

- IPv6 scope IDs are not retained in `IpAddr`, so link-local output is incomplete until a scoped-address model is added.
- PDH friendly-name instance mapping, localized counter behavior, and values above counter scaling thresholds require physical Windows comparison; cross-compilation does not validate them.
- Captive-portal suspicion is deliberately non-confirming and can be a false positive on a working network.
- Live adapter parsing, COM/NLM calls, DNS FFI, PDH timing, ICMP behavior, native MSVC linking, window rendering, keyboard/screen-reader access, DPI/contrast, and physical network verdicts require native Windows execution; the owner checklist separates these from synthetic tests. Cross-compilation is not a Windows runtime result.
- The slow check uses one DNS sample and at most one echo per target. Its 50/150 ms and relative-RTT thresholds are heuristics, not measurements of actual owner hardware; ICMP blocking, rate limits, VPNs, captive portals, IPv6-only networks, and multiple active adapters can mislead it. Inconclusive is intentional when evidence does not localize a cause.
- Gaming probes currently support IPv4 only. Hostname resolution, gateway selection, ICMP firewall/target behavior, reply parsing, actual load, and health thresholds require physical Windows validation; see [GAMING-PING.md](GAMING-PING.md).
- History replacement uses `MoveFileExW` on Windows and `rename` elsewhere. Native Windows replacement behavior, ACL inheritance, antivirus interaction, and live-file output require owner validation; cross-compilation is not a runtime result. History can contain hostnames, IP addresses, and OS error text and must be redacted before sharing.

## Validation

1. Run `cargo test --locked --manifest-path apps/network/Cargo.toml` on Linux. The 69 passing tests comprise 19 library unit tests (16 slow-check and three cost), one window-command routing test, 11 diagnostics, 11 gaming, 12 history, two history-CLI, and 13 insight tests. They cover the fake trait, all four qualified slow-check verdicts plus inconclusive evidence, exact probe targets/bounds and early stops, button click-versus-focus routing, invalid-hostname/collection failures, all finding rules, contradictory captive-portal evidence, down adapters, injected collection issues, evidence formatting, ordered samples, latency statistics/jitter/graphs/advice, usage reconciliation, gaming target/config validation, explicit rate/payload limits, rolling retention, timeout/error separation, health states, stale data, read-only sources, Monitor lines, strict UTC conversion, opt-in history round trips, query boundaries, time/byte retention, corrupt/oversized files, canonical number/duration fidelity, temporary-file collision safety, failed-write poisoning, and real history-CLI behavior. Run all six `inspect --fake` scenarios, `insights`, all three `gaming-ping --fake` scenarios, and synthetic `network-history` demo/query commands as smoke tests.
2. Run `cargo clippy --locked --manifest-path apps/network/Cargo.toml --all-targets -- -D warnings` and `cargo fmt --manifest-path apps/network/Cargo.toml -- --check`.
3. Cross-check both `x86_64-pc-windows-gnu` and `x86_64-pc-windows-msvc` with `cargo check --locked --all-targets` and Clippy. These checks do not link or run native Windows binaries and do not validate `MoveFileExW` replacement at runtime.
4. The pinned `.github/workflows/network.yml` workflow runs Linux tests and native Windows/MSVC tests, including constructor/link coverage, non-network invalid-input/parser tests, and synthetic `insights`/`gaming-ping`/`network-history` commands. It deliberately does not run live mode, send ICMP/DNS traffic, or supply live probe/usage data. Feature-enabled Resource Engine and Automation workflows test their read-only adapters with fakes.
5. Before release, follow [the owner test checklist](OWNER-TEST.md) on physical Windows 11 hardware: IPv4/IPv6, Ethernet/Wi-Fi, VPN and disconnected adapters, localized counter names, first and second PDH samples, DNS failure, captive portals, collector errors, Monitor lines, and optional history record/query/replacement. Record actual results separately; do not claim physical validation from cross-compilation or CI constructor tests.

## Rollout and rollback

The core change adds an isolated library, opt-in inspector examples, documentation, and CI configuration. The Network window adds `network.exe`, `apps/network/setup-component.json`, and one `scripts/build-pack.ps1` registration row so Setup can install it as a normal per-user app. Consumers opt in by calling `sample`, running an example, or pressing the window button; there is no installed service, startup hook, or system setting to roll back. Removing the crate, window registration, and dependencies from consumers removes the functionality.
