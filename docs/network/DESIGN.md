# Network diagnostics core design

## Scope

The P3 Network core provides point-in-time, read-only diagnostics for Windows 11. It reports adapter state and IP configuration, Network List Manager (NLM) connectivity, an active DNS health probe, and available per-adapter performance counters. It also produces a short list of findings; every finding retains the evidence that produced it.

This is a library, not a resident service or a user interface. A caller decides when to take a sample. Rate counters can be unavailable in the first sample because Windows Performance Data Helper (PDH) needs two collections.

## Supported API boundary

| Diagnostic | Supported Windows API | Data used | Source |
|---|---|---|---|
| Adapter list, operational state, link speed | `GetAdaptersAddresses` with `AF_UNSPEC`, `GAA_FLAG_INCLUDE_ALL_INTERFACES`, and `GAA_FLAG_INCLUDE_GATEWAYS` | `IP_ADAPTER_ADDRESSES_LH`: adapter name, friendly name, description, type, `OperStatus`, MTU, transmit/receive link speed | [GetAdaptersAddresses](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getadaptersaddresses), [IP_ADAPTER_ADDRESSES_LH](https://learn.microsoft.com/en-us/windows/win32/api/iptypes/ns-iptypes-ip_adapter_addresses_lh) |
| IP configuration | The linked lists returned by `GetAdaptersAddresses` | `FirstUnicastAddress`, `FirstGatewayAddress`, and `FirstDnsServerAddress`; IPv4 and IPv6 socket addresses | [IP_ADAPTER_ADDRESSES_LH](https://learn.microsoft.com/en-us/windows/win32/api/iptypes/ns-iptypes-ip_adapter_addresses_lh), [SOCKET_ADDRESS](https://learn.microsoft.com/en-us/windows/win32/api/ws2def/ns-ws2def-socket_address) |
| Machine connection status | `INetworkListManager::GetConnectivity` | `NLM_CONNECTIVITY` flags for IPv4/IPv6 subnet, routed/local network, Internet, and no-traffic states | [GetConnectivity](https://learn.microsoft.com/en-us/windows/win32/api/netlistmgr/nf-netlistmgr-inetworklistmanager-getconnectivity), [NLM_CONNECTIVITY](https://learn.microsoft.com/en-us/windows/win32/api/netlistmgr/ne-netlistmgr-nlm_connectivity) |
| DNS health | `DnsQuery_W` for an A record, followed by `DnsRecordListFree` | Success or a DNS status code for a caller-configured name; the default is the IANA-reserved `example.com`. Cache and hosts-file bypass flags prevent a cached or local answer from being presented as server health. | [DnsQuery_W](https://learn.microsoft.com/en-us/windows/win32/api/windns/nf-windns-dnsquery_w) |
| Per-adapter performance | PDH `PdhOpenQuery`, `PdhMakeCounterPathW`, `PdhAddEnglishCounterW`, `PdhCollectQueryData`, `PdhGetFormattedCounterValue`, `PdhRemoveCounter`, and `PdhCloseQuery` | `Network Interface` instances for `Bytes Received/sec`, `Bytes Sent/sec`, and `Output Queue Length`; unavailable counters remain explicitly unavailable | [Performance Counters](https://learn.microsoft.com/en-us/windows/win32/perfctrs/performance-counters-portal), [PdhAddEnglishCounterW](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhaddenglishcounterw), [PdhCollectQueryData](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhcollectquerydata), [PdhGetFormattedCounterValue](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhgetformattedcountervalue) |
| COM lifetime and error reporting | `CoInitializeEx`, `CoCreateInstance`, `CoUninitialize`, and Windows `HRESULT`/system status codes | Apartment-lifetime management and operational error context | [COM initialization](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-coinitializeex), [CoCreateInstance](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-cocreateinstance) |

No registry edits, Netsh commands, WMI method calls, driver changes, firewall changes, adapter resets, DNS changes, route changes, or undocumented NCSI interfaces are used. The DNS query is the only active network operation; all other collection is passive. The crate has no Linux production backend.

The only direct Rust dependency is the target-specific `windows` crate. Exact versions, licenses, upstream links, transitive dependencies, and redistribution limits are recorded in [the crate SBOM](../../apps/network/SBOM.md) and `apps/network/Cargo.lock`.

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

PDH instance names are constructed from the adapter friendly name with `PdhMakeCounterPathW`. A counter that Windows cannot resolve is reported as unavailable; the implementation must not substitute aggregate counters or guess a different adapter's instance. Adapter/counter associations and counter behavior still require validation on physical Windows 11 hardware.

## Findings and evidence

`summarize(&Snapshot)` returns structured findings. Each variant stores its evidence rather than only a human-readable string. Presentation text is derived from the variant.

| Finding | Required evidence and rule | Required qualification |
|---|---|---|
| `NoAdapter` | `GetAdaptersAddresses` returned an empty adapter list. | Says no adapter was reported in this sample, not that hardware is absent. |
| `NoGateway` | At least one adapter is up, and no up adapter reports a gateway. Evidence lists the up adapters and confirms a gateway count of zero. | Does not claim that a down or disconnected adapter has a missing gateway. |
| `DnsNotConfigured` | No up adapter reports a DNS server and the probe was not run. Evidence lists the up adapters. | Distinguishes missing configuration from a failed DNS query. |
| `DnsFailing` | The active query returned a non-success DNS status. Evidence includes the query name and raw status. | A single failed name/query does not prove every DNS name or server is broken. |
| `CaptivePortalSuspected` | NLM reports local/subnet connectivity but no IPv4 or IPv6 Internet flag; at least one up adapter has a gateway; and the uncached DNS probe succeeded. Evidence includes raw NLM flags, gateway addresses, and the successful query. | This is only a heuristic. Upstream, routing, firewall, or NLM detection failures can produce the same evidence; the result must not be presented as confirmation. |

If none of these rules match, the summary says only that no targeted fault was detected in this sample. It does not claim that Internet access is healthy. Non-fatal `issues` mark the summary incomplete and remain visible to callers.

## Non-goals

- No connect, disconnect, enable, disable, repair, reset, rename, or configuration operation.
- No captive-portal login, credential collection, browser automation, or arbitrary HTTP probing.
- No claim that NLM Internet flags or one DNS query prove end-to-end application connectivity.
- No historical database, background monitor, traffic content inspection, or per-process attribution.
- No Linux implementation disguised as the Windows backend; Linux executes deterministic fake-backed tests only.

## Validation

1. Run `cargo test --manifest-path apps/network/Cargo.toml` on Linux. Tests cover the fake trait, all finding rules, contradictory captive-portal evidence, down adapters, partial counter failures, and ordered samples.
2. Run `cargo clippy --manifest-path apps/network/Cargo.toml --all-targets -- -D warnings` and `cargo fmt --manifest-path apps/network/Cargo.toml -- --check`.
3. Install the Rust `x86_64-pc-windows-gnu` standard library if needed, then run `cargo clippy --manifest-path apps/network/Cargo.toml --target x86_64-pc-windows-gnu --all-targets -- -D warnings` and `cargo check --manifest-path apps/network/Cargo.toml --target x86_64-pc-windows-gnu`. These compile-check the Windows-only module and its tests; they are not a substitute for running on Windows.
4. Before release, validate on physical Windows 11 hardware: IPv4/IPv6, Ethernet/Wi-Fi, VPN and disconnected adapters, localized counter names, first and second PDH samples, DNS failure, captive portals, and collector errors. Record actual results separately; do not claim physical validation from cross-compilation.

## Rollout and rollback

The initial change adds an isolated library and design document only. Consumers opt in by calling `sample`; there is no installed service, startup hook, or system setting to roll back. Removing the crate and its dependency from a future consumer removes the functionality.
