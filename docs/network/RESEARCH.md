# Network product research

Research date: **2026-12-20**. This is desk research of official product and Microsoft documentation, not a hands-on comparison. No competitor was installed or run, no Windows API result is claimed, and versions below are the versions displayed by the cited pages on the research date.

## Upstream products, versions, and licences

| Product | Version observed | Licence observed | Official URLs |
|---|---|---|---|
| Windows Network Status / Get Help | Windows 10 and Windows 11 rolling OS components; no standalone version is listed | Proprietary Microsoft software; Microsoft states that software is licensed, not sold. No open-source licence is offered for these components. | [Network settings](https://support.microsoft.com/en-us/windows/experience/connectivity-networking/essential-network-settings-and-tasks-in-windows), [troubleshooters](https://support.microsoft.com/en-us/support/get-help/windows-troubleshooters), [Microsoft software licensing terms](https://learn.microsoft.com/en-us/legal/information-protection/software-license-terms) |
| NetBalancer | **12.6.1, build 4290**, updated 2025-09-30 | Proprietary commercial application. The unregistered edition is monitoring-only; registration unlocks priorities/rules. Programmatic-rule source snippets are a separate **MIT-licensed** exception, not a licence for the application. | [Download/version](https://netbalancer.com/download), [pricing/licence](https://netbalancer.com/pricing), [terms](https://netbalancer.com/termsofservices), [MIT rule-source notice](https://netbalancer.com/news/article/57-programmatic-rules) |
| GlassWire | **3.11.1183**, released 2026-11-09 | Proprietary GlassWire EULA. A free-forever basic tier and paid Premium subscriptions are offered; this is not an open-source licence. | [Home/version](https://www.glasswire.com/), [changelog](https://www.glasswire.com/changes/), [EULA](https://www.glasswire.com/license/), [pricing](https://www.glasswire.com/pricing/) |
| PingPlotter | **5.28.2**, released 2026-10-20 | Proprietary Pingman Tools EULA. The download describes a 14-day trial followed by limited free use; paid subscription and perpetual options are offered. | [Download/version](https://www.pingplotter.com/download), [Windows download](https://www.pingplotter.com/download/windows/), [EULA](https://www.pingplotter.com/support/license-agreement), [purchase options](https://www.pingplotter.com/products/purchase) |

No source code from these products is copied. Their interfaces, trade dress, logos, and proprietary collection drivers are not adoption candidates.

## Feature comparison

“Not found” means not established by the official pages reviewed; it is not proof that a feature is absent from every edition or platform.

| Product | Per-app usage | Latency and packet-loss graphs | Wi-Fi quality | Plain-language fixes |
|---|---|---|---|---|
| Windows Network Status | Settings exposes connection status and data limits. Microsoft separately documents per-application/attribution-bucket history through `GetAttributedNetworkUsageAsync`, but it requires the restricted `networkDataPlanProvisioning` capability. | No built-in RTT/loss timeline was established in the reviewed Support pages. | Wi-Fi icons and signal-strength troubleshooting are documented. Current-connection WLAN API reads are privacy/policy gated. | Get Help gives findings and suggested remedies. Some Microsoft support steps explicitly require Administrator and modify system state; those are not safe defaults for this core. |
| NetBalancer | Strongest match for per-process current rates and historical totals/charts. The unregistered edition retains monitoring features. | No RTT/packet-loss diagnostic graph was found. Its documented latency controls delay or drop packets; that is traffic control, not loss measurement. | No WLAN signal-quality metric was found in the reviewed feature/download pages. | Rules and priorities are controls, not evidence-linked repair advice. |
| GlassWire | Strong per-app/host graphs, traffic breakdowns, and network time machine. Free-tier history is limited to 24 hours on the reviewed pricing page. | A vendor forum answer says GlassWire does not monitor packet loss; no RTT/loss graph was found in official features. | It monitors devices joining Wi-Fi and per-app Wi-Fi usage, which is different from RSSI/signal quality. | Security alerts and blocking are prominent; evidence-linked Internet repair guidance was not found. |
| PingPlotter | No per-app byte accounting was found in the reviewed pages. | Strongest match: continuous latency, jitter, and packet-loss charts, including hop/path interpretation. | No direct WLAN RSSI/signal-quality metric was found; its guidance interprets wireless loss patterns instead. | Strong “interpret results” guidance ties next steps to where loss/latency begins. Final-hop persistence matters; an intermediate hop alone can be misleading. |

Sources for the feature claims: [NetBalancer features/download](https://netbalancer.com/download), [GlassWire features](https://www.glasswire.com/features/), [GlassWire packet-loss forum answer](https://forum.glasswire.com/t/monitoring-packet-loss-on-lan-or-wan/12762), [PingPlotter overview](https://www.pingplotter.com/), [interpreting results](https://www.pingplotter.com/fix-your-network/interpret-results/), and [latency versus loss](https://www.pingplotter.com/wisdom/article/latency-packet-loss/).

## What can be read safely without Administrator rights

The safety label concerns the API call, not installation, packaging, Store approval, driver behavior, or network policy. “No administrator requirement stated” is not a guarantee that every standard-user call succeeds. All Windows behavior remains untested here.

| Data or operation | Non-admin assessment | Required boundary |
|---|---|---|
| Adapter list/state, IP configuration, gateways, DNS servers, link speed | `GetAdaptersAddresses` states no Administrator requirement. This is the existing read-only default. | Retry a changing buffer, preserve partial failures, and do not turn collector failure into “no adapter.” [Microsoft API](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getadaptersaddresses) |
| Machine connectivity | `INetworkListManager::GetConnectivity` states no Administrator requirement. | NLM flags are evidence, not proof of application connectivity. [Microsoft API](https://learn.microsoft.com/en-us/windows/win32/api/netlistmgr/nf-netlistmgr-inetworklistmanager-getconnectivity) |
| DNS health | `DnsQuery_W` states no Administrator requirement, but it is an active network operation. | Opt in, use a bounded timeout/rate, and report a single query as limited evidence. [Microsoft API](https://learn.microsoft.com/en-us/windows/win32/api/windns/nf-windns-dnsquery_w) |
| Per-adapter counters | PDH states no general Administrator requirement, but its documentation notes limited-user access can yield `PDH_NO_DATA`. | Missing counters stay unknown, never zero. [Microsoft PDH collection](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhcollectquerydata) |
| Current TCP/UDP endpoints and owning PID | `GetExtendedTcpTable` and `GetExtendedUdpTable` state no Administrator requirement for the documented calls. They expose endpoints/PIDs, **not per-app byte history**. | Treat remote endpoints as sensitive, minimize retention, and do not relabel socket ownership as usage. [TCP](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedtcptable), [UDP](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedudptable) |
| Per-app/attribution-bucket byte history | `GetAttributedNetworkUsageAsync` exists, but its documented requirement is the **restricted `networkDataPlanProvisioning` capability**. Restricted capabilities have Store onboarding/review rules; behavior for this unpackaged Rust core is untested. | Defer the live collector. Do not claim it is a simple non-admin Win32 read or substitute owner-PID tables. [Method](https://learn.microsoft.com/en-us/uwp/api/windows.networking.connectivity.connectionprofile.getattributednetworkusageasync?view=winrt-26100), [capability rules](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/app-capability-declarations) |
| Aggregate per-profile usage | `GetNetworkUsageAsync` returns estimated, sparse, provider-delayed buckets rather than real-time counters. Packaging/provider behavior was not established by this research. | Treat empty as “no recorded data,” keep partial buckets provisional, and validate packaging before adoption. [Microsoft API](https://learn.microsoft.com/en-us/uwp/api/windows.networking.connectivity.connectionprofile.getnetworkusageasync?view=winrt-26100) |
| Wi-Fi current-connection quality | `WlanQueryInterface(wlan_intf_opcode_current_connection)` can expose 0–100 signal quality and RX/TX rates, but without precise-location consent it returns `ERROR_ACCESS_DENIED`; WLAN DACL/policy can also deny access. | Require explicit consent, handle denial as unknown, and do not retain SSID/BSSID by default. This is consent-gated, not universally non-admin-safe. [API](https://learn.microsoft.com/en-us/windows/win32/api/wlanapi/nf-wlanapi-wlanqueryinterface), [signal fields](https://learn.microsoft.com/en-us/windows/win32/api/wlanapi/ns-wlanapi-wlan_association_attributes), [location change](https://learn.microsoft.com/en-us/windows/win32/nativewifi/wi-fi-access-location-changes), [DACL permissions](https://learn.microsoft.com/en-us/windows/win32/nativewifi/native-wifi-api-permissions) |
| Active IPv4 echo probes | `IcmpSendEcho` states no Administrator requirement, but firewalls, targets, and policy can block or rate-limit replies. | The [gaming ping monitor](GAMING-PING.md) implements explicit opt-in, target-limited, rate-limited, and timeout-bounded polling. A timeout is not proof of packet loss. [Microsoft API](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpsendecho) |
| Extended per-TCP statistics | `SetPerTcpConnectionEStats` explicitly requires membership in Administrators and can require `requireAdministrator`; enabling collection is also a state change. | Exclude from the non-admin core. Do not combine it with owner-PID tables to imply safe per-app accounting. [Microsoft API](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getpertcpconnectionestats) |
| Reset/repair commands | Microsoft’s support page includes Administrator commands such as IP release/renew and DNS cache flush; NetBalancer/GlassWire also expose control operations. | Never run these implicitly. Advice must link to evidence and leave consenting, reversible action to the user. [Microsoft Wi-Fi guidance](https://support.microsoft.com/en-us/windows/experience/connectivity-networking/fix-wi-fi-connection-issues-in-windows) |

Competitor marketing pages do not establish that their drivers, services, firewall controls, or installation work without elevation. No such claim is made here.

## Ranked ideas

### 1. Implemented in this PR: latency/timeout timeline with cautious advice

Build a platform-neutral series from supplied probe outcomes. Render peak RTT and timeout/error markers as text, calculate reply count, timeout ratio, mean RTT, and nearest-rank p95, and produce plain-language next steps tied to those values.

Why first: it captures PingPlotter’s most useful lesson—show behavior over time rather than a single speed result—without copying its UI or claiming hop localization. Timeouts remain a **loss indicator**, while probe errors remain unknown and are excluded from the timeout denominator. No active probe, background monitor, or persistent history is added. The implementation uses a 5% timeout-ratio heuristic and a 150 ms nearest-rank p95 heuristic, always with evidence and caveats.

### 2. Implemented in this PR: closed-window per-app usage reconciliation

Accept an aligned, closed aggregate window plus attributed buckets. Validate the window and arithmetic, combine duplicate attribution IDs safely, rank apps, and preserve `aggregate - attributed` as a separate **unattributed** bucket. Advice must not blame listed apps for residual traffic.

Why second: Windows, NetBalancer, and GlassWire all demonstrate demand for per-app visibility, but a trustworthy implementation must preserve residual/system traffic and avoid double counting. The reconciler is fully testable with synthetic data. Its advice uses a 20% residual-share heuristic and, when residual is lower, a 50% dominant-app heuristic. The live `GetAttributedNetworkUsageAsync` collector remains deferred until its restricted-capability and packaging behavior is approved and tested on Windows.

### 3. Defer: consent-aware Wi-Fi quality interpretation

A future interpreter could combine supplied signal quality, RX/TX rates, RTT, and timeouts into advice such as “move closer to the access point” or “compare a wired connection.” It should not declare router/ISP fault from signal strength alone. The live WLAN backend waits for an explicit consent design and physical Windows tests; SSID/BSSID retention is not the default.

### 4. Defer: live per-process socket and byte accounting

Owner-PID tables can inspire a privacy-reviewed current-connection view, but they do not provide byte history. Extended TCP statistics require elevation, and attributed usage requires a restricted capability. Neither should be silently substituted for the other.

## Implementation status and privacy boundaries for the two selected ideas

Both selected ideas are implemented as platform-neutral models with deterministic tests and the `insights` synthetic example. The implementation review also capped text graphs at 256 columns and marked every mixed reply/timeout/error bucket explicitly. Local Linux tests, strict Clippy, all six fake inspector scenarios, and GNU/MSVC all-target compile checks pass; native Windows CI and physical Windows measurements are separate and are not claimed here.

- Platform-neutral Rust only; no new dependency, Windows API, active probe, or background service.
- Synthetic examples and deterministic tests run on Linux and are configured for native Windows CI; neither kind of execution is a physical Windows measurement.
- Caller-owned input with validated windows/timestamps, checked usage arithmetic, and text rendering capped at 256 columns; no database, telemetry, remote endpoints, SSIDs, BSSIDs, credentials, or persistent history.
- Checked arithmetic and explicit invalid-input errors; no clamping inconsistent usage into apparently valid totals.
- Advice is read-only and evidence-linked. It never runs repair commands, changes settings, or claims a universal threshold proves a cause.
