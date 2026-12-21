# Network diagnostics core design

## Scope

The P3 Network core provides point-in-time, read-only diagnostics for Windows 11. It reports adapter state and IP configuration, Network List Manager (NLM) connectivity, an active DNS health probe, and available per-adapter performance counters. It also produces a short list of findings; every finding retains the evidence that produced it.

This is a library with optional command-line inspectors, not a resident service or a desktop user interface. A caller decides when to take a sample. Rate counters remain unavailable during the first collection and until at least one second has elapsed since the previous successful collection, as required by PDH.

The crate also provides platform-neutral latency/timeout timeline and closed-window usage reconciliation models. These transform caller-supplied synthetic or collected data; they do not start probes, query Windows, or collect per-app usage themselves.

The optional [gaming ping monitor](GAMING-PING.md) is a separate explicit-consent consumer of the latency model. It supports user-selected IPv4/hostname/gateway/public-DNS targets, low-rate ICMP echo, a bounded rolling window, read-only Resource Engine/Automation signals, Monitor explanation lines, and explicitly opt-in local JSONL history with coverage-aware time summaries. Construction, health reads, and history queries never probe; only an explicit `GamingPingMonitor::poll` call can send a probe.

## Supported API boundary

| Diagnostic | Supported Windows API | Data used | Source |
|---|---|---|---|
| Adapter list, operational state, link speed | `GetAdaptersAddresses` with `AF_UNSPEC`, `GAA_FLAG_INCLUDE_ALL_INTERFACES`, and `GAA_FLAG_INCLUDE_GATEWAYS` | `IP_ADAPTER_ADDRESSES_LH`: adapter name, friendly name, description, type, `OperStatus`, MTU, transmit/receive link speed | [GetAdaptersAddresses](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getadaptersaddresses), [IP_ADAPTER_ADDRESSES_LH](https://learn.microsoft.com/en-us/windows/win32/api/iptypes/ns-iptypes-ip_adapter_addresses_lh) |
| IP configuration | The linked lists returned by `GetAdaptersAddresses` | `FirstUnicastAddress`, `FirstGatewayAddress`, and `FirstDnsServerAddress`; IPv4 and IPv6 socket addresses | [IP_ADAPTER_ADDRESSES_LH](https://learn.microsoft.com/en-us/windows/win32/api/iptypes/ns-iptypes-ip_adapter_addresses_lh), [SOCKET_ADDRESS](https://learn.microsoft.com/en-us/windows/win32/api/ws2def/ns-ws2def-socket_address) |
| Machine connection status | `INetworkListManager::GetConnectivity` | `NLM_CONNECTIVITY` flags for IPv4/IPv6 subnet, routed/local network, Internet, and no-traffic states | [GetConnectivity](https://learn.microsoft.com/en-us/windows/win32/api/netlistmgr/nf-netlistmgr-inetworklistmanager-getconnectivity), [NLM_CONNECTIVITY](https://learn.microsoft.com/en-us/windows/win32/api/netlistmgr/ne-netlistmgr-nlm_connectivity) |
| DNS health | `DnsQuery_W` for an A record, followed by `DnsRecordListFree` | Success or a DNS status code for a caller-configured name; the default is the IANA-reserved `example.com`. Cache and hosts-file bypass flags prevent a cached or local answer from being presented as server health. | [DnsQuery_W](https://learn.microsoft.com/en-us/windows/win32/api/windns/nf-windns-dnsquery_w) |
| Per-adapter performance | PDH `PdhOpenQuery`, `PdhMakeCounterPathW`, `PdhAddEnglishCounterW`, `PdhCollectQueryData`, `PdhGetFormattedCounterValue`, `PdhRemoveCounter`, and `PdhCloseQuery` | `Network Interface` instances for `Bytes Received/sec`, `Bytes Sent/sec`, and `Output Queue Length`; unavailable counters remain explicitly unavailable | [Performance Counters](https://learn.microsoft.com/en-us/windows/win32/perfctrs/performance-counters-portal), [PdhAddEnglishCounterW](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhaddenglishcounterw), [PdhCollectQueryData](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhcollectquerydata), [PdhGetFormattedCounterValue](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhgetformattedcountervalue), [counter status codes](https://learn.microsoft.com/en-us/windows/win32/perfctrs/checking-pdh-interface-return-values), [collecting performance data](https://learn.microsoft.com/en-us/windows/win32/perfctrs/collecting-performance-data) |
| COM lifetime and error reporting | `CoInitializeEx`, `CoCreateInstance`, `CoUninitialize`, and Windows `HRESULT`/system status codes | Apartment-lifetime management and operational error context | [COM initialization](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-coinitializeex), [CoCreateInstance](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-cocreateinstance) |

No registry edits, Netsh commands, WMI method calls, driver changes, firewall changes, adapter resets, DNS changes, route changes, QoS changes, or undocumented NCSI interfaces are used. The inspector's DNS query and the gaming monitor's explicitly polled ICMP echo/chosen-hostname resolution are the only active network operations; all other collection is passive. The gaming monitor has no implicit target or background scheduler. The crate has no Linux production backend; Linux uses fakes and synthetic examples only.

Direct Rust dependencies are `serde`/`serde_json` for versioned JSONL history, `tempfile` for same-directory atomic compaction, and the target-specific `windows` crate for live diagnostics. Exact versions, licenses, upstream links, transitive dependencies, and redistribution limits are recorded in [the crate SBOM](../../apps/network/SBOM.md) and `apps/network/Cargo.lock`.

## Interface and data model

`NetworkDiagnostics` has one object-safe method:

```rust
fn sample(&mut self) -> Result<Snapshot, DiagnosticError>;
```

`WindowsDiagnostics` implements the trait with the APIs above. `FakeDiagnostics` implements it with caller-supplied snapshots or errors so all summary and sequencing tests run on Linux. The mutable receiver allows PDH rate counters to retain their previous collection and allows fakes to return ordered samples. Calls are synchronous and can block; interactive callers must isolate them from UI threads and provide any cancellation at a higher layer.

A `Snapshot` contains:

- `adapters`: stable adapter ID, names, kind, operational state, MTU, link speeds, unicast addresses, gateways, DNS servers, and optional performance values.
- `connectivity`: the raw NLM flags plus typed accessors; raw flags remain available as evidence.
- `dns`: the probe name and `Success`, `Failed { status }`, or `NotConfigured` outcome. The backend probes only when at least one up adapter reports a DNS server; otherwise it returns `NotConfigured`. A failed query is diagnostic data, not a collector failure.
- `issues`: non-fatal collection failures, including the operation, status code, and adapter ID when relevant.

Failure of `GetAdaptersAddresses`, COM/NLM initialization, or the NLM connectivity call returns `DiagnosticError` because a partial snapshot could misleadingly suggest that no adapter or network exists. PDH counter failures are recorded in `issues` and do not erase adapter, connectivity, or DNS evidence. Missing counters are never rendered as zero.

PDH instance names are constructed from the adapter friendly name with `PdhMakeCounterPathW`. A counter that Windows cannot resolve is reported as unavailable; the implementation must not substitute aggregate counters or guess a different adapter's instance. Both `PDH_CSTATUS_VALID_DATA` and `PDH_CSTATUS_NEW_DATA` are accepted as valid values. Rate values are withheld until at least one second has elapsed between successful collections. Adapter/counter associations and counter behavior still require validation on physical Windows 11 hardware.

## Platform-neutral insight models

`LatencySeries` accepts nondecreasing caller-supplied elapsed timestamps and `Reply`, `Timeout`, or `Error` outcomes. It reports reply/timeout/error counts, mean RTT, nearest-rank p95 RTT, mean absolute successive-reply jitter, and a timeout ratio whose denominator is replies plus timeouts; errors remain visible but are excluded from that ratio. The text renderer shows peak RTT per time bucket and separate timeout/error/mixed markers, with at most 256 columns. A timeout ratio of at least 5% produces cautious possible-loss/blocked-probe advice, while p95 RTT of at least 150 ms produces high-latency advice. These are heuristic thresholds, not proof of loss, Wi-Fi quality, or a faulty router/ISP. `LatencySeries` itself starts no active probe or history store; the separate gaming monitor supplies samples only after explicit polling.

`reconcile_closed_window` accepts a `UsageWindow` containing aggregate and attributed totals. It rejects zero granularity, invalid/open/misaligned windows, empty or conflicting attribution IDs, arithmetic overflow, and attributed bytes exceeding aggregate bytes. Duplicate IDs are combined with checked arithmetic; applications are ranked by total bytes and then ID for deterministic output. The residual `aggregate - attributed` remains a separate `Unattributed` bucket and is never assigned to an app. Rendering shows at most five apps plus the residual and caps bars at 256 columns. Residual share of at least 20% produces an unattributed-usage message; otherwise a top app at 50% or more produces dominant-app advice. No live attributed-usage collector is included.

The `insights` example uses fixed synthetic inputs on every OS. Its output demonstrates calculations and advice only; it is not a Windows measurement.

### Opt-in gaming history and Monitor text

`HealthHistoryFile` is opened only when the caller supplies an absolute local path. It stores versioned JSONL entries with separate wall-clock timestamps; monotonic snapshot time is not persisted. Retention is capped at seven days, 302,400 entries, or 128 MiB of logical data, with bounded amortized compaction and corrupt-line reporting. Recording happens only after an explicit completed poll. Opening/querying a missing file does not create it, and no history API calls `poll`. A failed append reloads from disk before returning the error so a retry cannot build on unsaved in-memory entries.

`HealthHistoryFile::summarize` uses a five-minute same-target window and reports the worst nearby verdict plus unknown/coverage counts and nearest-sample distance. It returns `unknown` when evidence is absent or only baseline/stale snapshots exist. `GamingHealthSnapshot::explanation()` supplies Monitor's short good/unstable/bad/unknown line independently of the detailed reason. Neither feature changes the two-second minimum probe interval, adds a scheduler, or claims continuous coverage. Full format/privacy/rollback details are in [GAMING-PING.md](GAMING-PING.md).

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
- No implicit history, background monitor, traffic content inspection, implicit/background gaming probe, or live per-process/attributed-usage collector. Explicit user-targeted gaming ICMP polling and opt-in local JSONL history are governed by [GAMING-PING.md](GAMING-PING.md).
- No Linux implementation disguised as the Windows backend; Linux executes deterministic fake-backed tests and explicitly synthetic inspector scenarios only.

## Known limitations

- IPv6 scope IDs are not retained in `IpAddr`, so link-local output is incomplete until a scoped-address model is added.
- PDH friendly-name instance mapping, localized counter behavior, and values above counter scaling thresholds require physical Windows comparison; cross-compilation does not validate them.
- Captive-portal suspicion is deliberately non-confirming and can be a false positive on a working network.
- Live adapter parsing, COM/NLM calls, DNS FFI, PDH timing, and native MSVC linking require native Windows execution; the owner checklist separates these from synthetic tests.
- Gaming probes currently support IPv4 only. Hostname resolution, gateway selection, ICMP firewall/target behavior, reply parsing, actual load, and health thresholds require physical Windows validation; see [GAMING-PING.md](GAMING-PING.md).
- History uses wall-clock time and explicit samples, so clock corrections, process interruption, and gaps between polls reduce coverage. A time summary is not continuous proof. Atomic replacement, file ACLs, and live recording require owner validation on Windows.

## Validation

1. Run `cargo test --locked --manifest-path apps/network/Cargo.toml` on Linux. The 44 platform-neutral tests cover the fake trait, all finding rules, contradictory captive-portal evidence, down adapters, injected collection issues, evidence formatting, ordered samples, latency statistics/jitter/graphs/advice, usage reconciliation, gaming target/config validation, explicit rate/payload limits, rolling retention, timeout/error separation, health states and Monitor explanations, stale data, read-only sources, and opt-in history retention/queries/compaction/privacy. Run all six `inspect --fake` scenarios, `insights`, all three `gaming-ping --fake` scenarios, and an explicit fake-history record/query smoke test.
2. Run `cargo clippy --locked --manifest-path apps/network/Cargo.toml --all-targets -- -D warnings` and `cargo fmt --manifest-path apps/network/Cargo.toml -- --check`.
3. Cross-check both `x86_64-pc-windows-gnu` and `x86_64-pc-windows-msvc` with `cargo check --locked --all-targets` and Clippy. These checks do not link or run native Windows binaries.
4. The pinned `.github/workflows/network.yml` workflow runs Linux tests and native Windows/MSVC tests, including constructor/link coverage, non-network invalid-input/parser tests, and synthetic `insights`/`gaming-ping` examples. It deliberately does not run live mode, send ICMP/DNS traffic, or supply live probe/usage data. Feature-enabled Resource Engine and Automation workflows test their read-only adapters with fakes.
5. Before release, follow [the owner test checklist](OWNER-TEST.md) on physical Windows 11 hardware: IPv4/IPv6, Ethernet/Wi-Fi, VPN and disconnected adapters, localized counter names, first and second PDH samples, DNS failure, captive portals, and collector errors. Record actual results separately; do not claim physical validation from cross-compilation or CI constructor tests.

## Rollout and rollback

The change adds an isolated library, opt-in inspector/examples, documentation, and CI configuration. Consumers opt in by calling `sample`, `poll`, or supplying a history path; there is no installed service, startup hook, or system setting to roll back. Removing the crate removes the functionality but does not delete an owner-created history file; retention or explicit owner deletion handles that local file separately.
