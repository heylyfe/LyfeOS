# Packages performance deep dive

Research checked **2026-12-20**. This document is a source review and a measurement plan, not a Windows benchmark result. No owner-PC timings, real package operations, or UniGetUI runs were performed for this change. The accompanying `apps/packages-bench` crate contains synthetic fixtures only; its tests verify parsing and arithmetic, not product speed.

## 1. Decision and evidence boundaries

**Default decision:** retain the WinGet CLI as the production baseline for this slice. Measure COM, PowerShell, REST, and direct-index reads behind the same operation/result contract before changing an adapter. Keep installation and uninstallation behind the existing explicit-consent boundary regardless of which read path wins.

The following labels are used deliberately:

- **Known** means a primary source or pinned upstream implementation says it. It does not mean the behavior was reproduced on the owner PC.
- **Assumed** means a plausible engineering hypothesis that still needs a measurement or a version-specific check.
- **Measured here** means only a Linux fixture/test result. It is not a WinGet performance measurement.
- **Owner measurement required** means the number or behavior must come from the runbook on the owner’s Windows PC.

`Microsoft.WinGet.Client` is the PowerShell module; `Microsoft.Management.Deployment` is the COM/WinRT namespace. They are related integration surfaces, not two interchangeable names for the same API.[^1][^2][^3]

## 2. Operations and what the benchmark actually times

| Operation | Common read-only probe | Important boundary |
|---|---|---|
| List installed | `winget list --source winget --disable-interactivity`; COM local installed catalog; `Get-WinGetPackage` | Installed inventory includes ARP/MSIX and source-correlation behavior, not just the remote catalog. |
| Search | `winget search --query … --count 20`; COM `FindPackages`; `Find-WinGetPackage`; REST `manifestSearch`; read-only SQLite `SELECT` | The same query, source, limit, and normalized identity fields are required for a fair comparison. |
| Show | `winget show --id … --exact`; COM `DefaultInstallVersion`/`PackageVersionInfo`; exact PowerShell `Find-WinGetPackage`; REST `packageManifests/{id}`; SQLite detail query | PowerShell has no separate `Show-WinGetPackage` cmdlet in the reviewed module. Its probe is reduced metadata and is not full CLI `show` parity.[^4][^5] |
| Check updates | `winget list --upgrade-available`; COM composite catalog plus `CatalogPackage.IsUpdateAvailable`; `Get-WinGetPackage | Where-Object IsUpdateAvailable` | A remote catalog alone cannot determine installed state, pins, eligibility, or WinGet’s correlation rules.[^2][^6] |
| Install start-up | `winget install --help`; COM `CreateInstallOptions`; PowerShell `Get-Command Install-WinGetPackage` | **No install method or cmdlet is invoked.** This measures host/command/options start-up only, not download, elevation, installer execution, or completion. |
| Uninstall start-up | `winget uninstall --help`; COM `CreateUninstallOptions`; PowerShell `Get-Command Uninstall-WinGetPackage` | **No uninstall method or cmdlet is invoked.** It does not measure uninstaller execution or rollback. |

The benchmark’s `cold` label means the first measured process for each operation/approach in one invocation. `warm` means later processes with operating-system and source caches warm. It is **not** a reboot measurement and **not** a persistent COM apartment or PowerShell runspace measurement. The report repeats this definition in JSON and in the table.

UniGetUI is a reference implementation, not a sixth timed approach. It has no stable headless read-only interface used by this crate; timing its GUI would measure unrelated rendering and IPC work. Its COM and CLI paths are compared through the primary implementation evidence below.

## 3. Upstream audit

| Project | Exact source and licence | Use in this change |
|---|---|---|
| WinGet / Windows Package Manager | [microsoft/winget-cli](https://github.com/microsoft/winget-cli), reviewed specification pin `3cd30920bb9b603bf350f92ec8578a9be9d68543`; [MIT licence at that pin](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/LICENSE) | Primary API/CLI/schema reference. No WinGet source code is copied or redistributed. |
| UniGetUI | [Devolutions/UniGetUI](https://github.com/Devolutions/UniGetUI), implementation pin `b4120db84e9db763b2306b2afcc7f7ab5f26c2db`; [MIT licence at that pin](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/LICENSE) | Reference for hybrid COM/CLI behavior, locking, caching, and failure handling. No UniGetUI code is copied or redistributed. |
| WinGet REST reference | [microsoft/winget-cli-restsource](https://github.com/microsoft/winget-cli-restsource), versioned OpenAPI documents including `WinGet-1.4.0.yaml`; [MIT licence](https://github.com/microsoft/winget-cli-restsource/blob/main/LICENSE) | Protocol reference only. The benchmark does not deploy a REST source or copy its server code. |
| COM interop package | [Microsoft.WindowsPackageManager.ComInterop on NuGet](https://www.nuget.org/packages/Microsoft.WindowsPackageManager.ComInterop), MIT, package version `1.29.380` reviewed | Documents the additional projection/activation deployment cost. It is not bundled into the Rust crate. An owner may supply an external COM JSON probe. |

The default community source is a **pre-indexed package source**, not a general REST source. Current WinGet source code names `https://cdn.winget.microsoft.com/cache` and the older `winget.azureedge.net/cache` URL appears in issue reports; the source type and actual configured argument must be recorded rather than inferred from the hostname.[^7][^8] A pre-indexed `source.msix` is a signed container with a SQLite index; reading it directly is a different trust, freshness, and schema problem from calling a `Microsoft.Rest` endpoint.[^8][^9]

## 4. Cross-cutting comparison

| Approach | Cold start versus warm | Parallelism and staleness | Process/output cost and principal failure modes |
|---|---|---|---|
| **WinGet CLI parsing** | **Known:** each invocation is a new process and must initialize WinGet. **Assumed:** later processes benefit from OS/file/source caches, but still pay process creation. | WinGet owns source refresh and installed-package correlation. UniGetUI serializes some CLI calls because concurrent calls produced partial/empty results; that is evidence for caution, not a universal WinGet limit.[^10][^11] | One spawn per operation plus human-table/show parsing. Localization, column layout, client version, warnings, partial output, source agreements, offline sources, and ambiguous rows can break parsing. |
| **COM / `Microsoft.Management.Deployment`** | **Known:** the specification requires COM activation through an out-of-process server rather than ordinary WinRT construction.[^1] **Assumed:** reusing a manager/catalog can amortize activation; the harness does not measure that persistent case. | Catalog connection and apartment/threading behavior are version/context-sensitive. UniGetUI starts catalog tasks, but also has activation fallbacks; parallel speedup is not assumed.[^12] | No human-table parser, but activation, contract-version, registration, user/elevation context, catalog connection, and object-enumeration errors replace parsing errors. Structured objects still need identity/version normalization. |
| **PowerShell module** | **Known:** cmdlets return typed objects such as `PSFoundCatalogPackage` and `PSInstalledCatalogPackage`.[^4][^6] **Assumed:** a persistent runspace could amortize host/module startup; the default probe starts a new host each time. | Module version, execution policy, runspace affinity, source agreements, and WinGet server behavior affect safety and concurrency. | PowerShell host and module import are included in the reported end-to-end time. Serialization/CLIXML, missing module, policy, non-interactive agreement behavior, and reduced `show` metadata are failure/comparability risks. |
| **REST source read directly** | **Known:** the reference API has JSON manifest/search/information endpoints and continuation tokens.[^13] **Assumed:** DNS/TLS and network latency dominate cold reads; connection reuse may help warm reads only if the client reuses connections. | Server schema/version, authentication, throttling, pagination, and changing data during a multi-page read matter. A REST catalog has no local installed inventory. | `curl.exe` process startup is included in this harness. HTTP errors, TLS, JSON schema changes, unsupported match fields, continuation, timeouts, and partial pages are explicit failures. Credentialed URLs are rejected. |
| **SQLite index read directly** | **Known:** WinGet’s pre-indexed implementation stores normalized values in SQLite tables such as `manifest`, `ids`, `names`, and `versions`.[^9][^14] **Assumed:** warm page cache and an open read connection can make local queries cheaper than a CLI process. | A file is a snapshot, not a freshness guarantee. Source update time, MSIX/signature validation, delta/baseline pairing, WAL/SHM state, and installed-state databases must be considered separately. | `sqlite3.exe` process startup is included; an in-process Rust SQLite reader would be a different measurement. Schema migration, missing joins/columns, corrupt files, untrusted paths, and incomplete manifest details are failure modes. |
| **UniGetUI reference** | NativeAOT/startup claims are upstream claims, not independent measurements.[^15] | The reviewed native helper uses COM activation fallbacks and catalog tasks; the CLI helper has invocation locking and timeouts.[^10][^11][^12] | It demonstrates that a hybrid implementation needs fallback and correlation logic. Its `AcceptSourceAgreements = true` and empty-query behavior must not be copied blindly.[^12][^16] |

### Process spawn and parsing cost are separate measurements

The crate records `elapsed_ms` around the child process and `parse_ms` around normalization. CLI includes WinGet process startup and text parsing; COM/PowerShell include a new PowerShell host in the default probe; REST includes `curl.exe`; index includes `sqlite3.exe`. Therefore these are **end-to-end probe measurements**, not pure in-process API benchmarks. A future in-process COM or SQLite adapter must be measured separately before claiming the same numbers.

## 5. Operation-by-operation findings

### 5.1 List installed

| Approach | Comparison |
|---|---|
| CLI | **Known:** `winget list` displays applications installed through WinGet and by other means, and can show available updates.[^17] One process performs inventory/correlation and emits a table. **Owner measurement required:** cold/warm inventory time and parse failures on the owner’s actual ARP/MSIX mixture. |
| COM | **Known:** the API exposes local catalogs and `CatalogPackage.InstalledVersion`; the specification and upstream issues show that installed/source correlation can differ from CLI behavior.[^1][^18] **Assumed:** a reused local catalog may be warmer than a new CLI process. Activation and identity parity are gates. |
| PowerShell | **Known:** `Get-WinGetPackage` lists installed packages and documents that `MSIX`/`ARP` identifiers may not correlate to a WinGet source.[^6] **Assumed:** typed objects reduce parsing defects but not host startup or correlation work. |
| REST | **Not capable alone.** A remote manifest service cannot authoritatively enumerate this PC’s installed applications. The benchmark records `unsupported`, not zero packages. |
| Index direct | **Not capable alone.** The community index describes available manifests; installed tracking/ARP/MSIX state is separate. Reading only `index.db` must not be presented as `winget list`. |
| UniGetUI | The reviewed native helper has installed-entry correlation and fallback behavior, including display name/publisher/version checks.[^12] **Packages should do better:** preserve exact source identity and report incomplete correlation instead of silently dropping rows. |

### 5.2 Search

| Approach | Comparison |
|---|---|
| CLI | **Known:** search supports query/id/name/moniker/tag/command/source filters and documents case-insensitive substring matching and exact matching.[^19] **Cost:** process startup plus table parsing; layout/localization changes are parser risks. |
| COM | **Known:** `FindPackagesOptions`, `PackageMatchFilter`, catalog `FindPackages`, and `FindPackagesResult.Matches` provide structured search results.[^1][^2] **Assumed:** fewer parsing defects may matter more than raw latency; activation and catalog connection can dominate cold runs. |
| PowerShell | **Known:** `Find-WinGetPackage` returns `PSFoundCatalogPackage` objects and supports exact ID matching.[^4] **Cost:** host/module startup and object serialization are included; no table parser is needed. |
| REST | **Known:** `POST /manifestSearch` is the reference search operation; it is a read-only search despite using POST, with request/response schemas and continuation support.[^13] **Assumed:** network and server query cost dominate. The default pre-indexed community URL is not a valid REST base URL. |
| Index direct | **Known:** the reviewed schema normalizes IDs/names/versions into separate tables and uses joins for search.[^14] **Assumed:** a warm local query may avoid process/network cost. **Risk:** the schema is an implementation detail, and a file can be stale or incompatible. |
| UniGetUI | The native helper searches catalogs with tasks and has a CLI fallback for some queries.[^12] Upstream PR #5641 documents an empty-query COM/REST mismatch and the need for an explicit catalog-default selector.[^16] **Packages should do better:** test empty and exact queries, limit result sets, and never turn an empty/failed response into a successful inventory. |

### 5.3 Show / package details

| Approach | Comparison |
|---|---|
| CLI | **Known:** `show` displays source and associated metadata, and installer information is selected using the current device and arguments.[^20] **Cost:** a second process after search plus text parsing; ambiguous or localized output must fail closed. |
| COM | **Known:** `DefaultInstallVersion`, `GetPackageVersionInfo`, `PackageVersionInfo.Publisher`, and applicable-installer APIs expose structured details; contract versions add capabilities over time.[^2] **Assumed:** this can remove screen scraping, but object/contract differences can change the result. |
| PowerShell | **Known:** the reviewed module exposes `Find-WinGetPackage` and `GetPackageVersionInfo`, not a separate full `show` cmdlet.[^4][^5] The benchmark labels its result `find-metadata; reduced show detail`; it is ineligible for full-show parity. |
| REST | **Known:** `GET /packageManifests/{PackageIdentifier}` returns a package manifest, with version/channel/market parameters in the OpenAPI document.[^13] **Assumed:** JSON reduces parsing cost but transfers more data and leaves installer selection/locale/version choice to the client. |
| Index direct | **Known:** the index stores normalized manifest references and path data, not every installer payload.[^9][^14] **Assumed:** a detail query may be fast, but full `show` can require a second manifest download and device-specific installer evaluation. The default SQL template is explicitly schema-dependent. |
| UniGetUI | Upstream has separate details providers and native/CLI paths; this is evidence of integration complexity, not proof that one path is faster.[^12] **Packages should do better:** compare package ID, version, source, publisher, dependencies, and installer identity before calling results equivalent. |

### 5.4 Check updates

| Approach | Comparison |
|---|---|
| CLI | **Known:** `winget list --upgrade-available` is the documented batch update listing.[^17] **Expected gain to test:** one inventory request instead of one process per package; source refresh and correlation still remain. |
| COM | **Known:** `CatalogPackage.IsUpdateAvailable` exists, and composite catalogs can search remote catalogs while checking local catalogs.[^2] **Assumed:** one composite query can avoid per-package activation/process overhead. Pins, unknown versions, and source priority still require result review. |
| PowerShell | **Known:** the `Get-WinGetPackage` documentation demonstrates `Where-Object IsUpdateAvailable`.[^6] **Cost:** typed filtering is straightforward, but host/module and source-connection costs remain. |
| REST | **Not capable alone.** It lacks the local installed version and WinGet’s correlation/pin/eligibility state. Combining it with a local inventory is a new algorithm and must be benchmarked separately. |
| Index direct | **Not capable alone.** Available versions in a snapshot do not prove an upgrade is applicable or allowed. A local installed database plus WinGet-compatible comparison would be required. |
| UniGetUI | Upstream maintains installed/update listings and native correlation logic.[^12] **Packages should do better:** expose partial-source failures and pin/unknown status rather than presenting an empty update list as “all current.” |

### 5.5 Install start-up

| Approach | Comparison |
|---|---|
| CLI | The benchmark runs `install --help`, so it measures command/host start-up only. **Known:** real install behavior can differ with administrator privileges and source/package agreements.[^21] No installer is downloaded or run. |
| COM | The benchmark calls only `CreateInstallOptions`. **Known:** the COM specification defines asynchronous install/progress/result types and deliberately does not promise an overall installer percentage.[^1] No `InstallPackage` call is made. |
| PowerShell | The benchmark runs only `Get-Command Install-WinGetPackage`. It measures module/host/cmdlet discovery, not installation. No `Install-WinGetPackage` invocation occurs. |
| REST / index | **Not applicable.** Fetching a manifest or reading an index does not start a local installer. The benchmark records `unsupported` rather than substituting an unrelated timing. |
| UniGetUI | Upstream has install pipelines and UI/progress handling, but running a real installer for a performance comparison would violate this slice’s read-only boundary. No UniGetUI installer is run. |

### 5.6 Uninstall start-up

| Approach | Comparison |
|---|---|
| CLI | The benchmark runs `uninstall --help` only. Real uninstall can invoke arbitrary uninstaller logic and can leave partial state; no rollback is promised. |
| COM | The benchmark calls only `CreateUninstallOptions`. The specification has separate uninstall progress/result states, including post-uninstall cleanup.[^1] No uninstall method is called. |
| PowerShell | The benchmark runs only `Get-Command Uninstall-WinGetPackage`; the cmdlet is not invoked. |
| REST / index | **Not applicable.** A remote catalog/index cannot start or roll back a local uninstaller. |
| UniGetUI | Upstream uninstall behavior is not exercised. Packages must retain per-package consent and must not infer rollback support from a fast start-up probe. |

## 6. Parallelism, freshness, and failure modes

### Parallelism

- **Known:** UniGetUI’s reviewed CLI path serializes invocations and its native path creates catalog tasks; these are different policies for different surfaces.[^10][^12]
- **Assumed:** parallel COM calls may contend on the out-of-process server, source locks, or apartment rules; parallel PowerShell hosts may multiply memory and source refreshes; parallel REST calls may hit server throttling; parallel SQLite readers may be safe for some files but not for every delta/WAL/configuration.
- **Default:** the crate runs sequentially and alternates approach order between repetitions. This removes parallel speedup from the comparison and reduces cache-order bias. Any later parallel mode needs a separate lock/contention benchmark.

### Index and result staleness

- CLI/COM/PowerShell inherit WinGet’s configured source refresh and local tracking behavior; a successful read is not proof that every source was current.
- REST data can change between pages; continuation tokens and server schema/version must be part of the result identity.
- A direct SQLite file has no automatic freshness policy. File mtime alone is insufficient: record the configured source argument, source update metadata, MSIX/signature provenance, index schema version, and delta/baseline identity where applicable.[^7][^8][^9]
- Direct index reads must be labelled with their snapshot age. They must not authorize a new install from stale details without refreshed consent data.

### Failure handling

| Failure | Required behavior |
|---|---|
| CLI layout/localization/parse ambiguity | Fail the sample; never guess columns or turn partial output into an empty successful result. |
| COM activation/contract/catalog error | Record a failed sample with the host-assisted limitation; do not silently fall back and call the result COM. |
| PowerShell module/policy/serialization error | Record the host/module failure; do not install a module or change execution policy during benchmarking. |
| Source agreement prompt | Stop structured source reads. The benchmark never passes an acceptance flag; COM sets `AcceptSourceAgreements = false`. PowerShell’s non-interactive agreement behavior is version-dependent and therefore requires the owner attestation described in the runbook.[^4][^6] |
| REST HTTP/TLS/schema/pagination error | Record failure; reject credentialed URLs and do not follow redirects in the probe. |
| SQLite schema/corruption/lock error | Record failure; use `-readonly`, reject writes/multiple statements/comments/extension loading, and require owner schema review. |
| Timeout or output limit | Kill/wait for the direct read-only child where possible and mark the sample failed. The standard library does not provide a Windows job-object tree kill; lingering grandchildren are an owner-PC check, not a hidden success. |
| Installer/uninstaller failure | Out of scope for this read-only benchmark. Never cancel a real installer to obtain a timing. |

## 7. Benchmark design and decision rule

### What is emitted

`apps/packages-bench` runs the operation matrix sequentially, alternating approach order on odd repetitions. It writes:

- every sample’s approach, operation, run, phase, status, elapsed/parse time, exit code, byte/row counts, normalized result hash, proxy/detail label, and sanitized error;
- cold/warm/all counts and min/median/p95/mean/max statistics; latency statistics use successful samples only, while failures/unsupported/skipped counts remain visible;
- a normalized FNV-1a result hash over sorted package ID/current version/available version/source fields, used as a conservative core parity check, not a cryptographic proof; name, publisher, and update flags are not part of that automatic hash, detail labels are reported, and metadata equivalence must be reviewed separately rather than inferred from the JSON;
- a human table and pretty JSON. Raw stdout/stderr and normalized package rows are not written to the report.

The default is seven runs, a 120-second per-probe safety timeout, and an 8 MiB capture limit **per stdout/stderr stream**. These are safety/default choices, not performance targets. The owner can reduce the approach list for a shorter run.

### Exact default decision rule

The implementation is in `apps/packages-bench/src/decision.rs`; the thresholds are defaults open to review, not measured optima.

1. **Baseline gate:** CLI must have a successful cold run, at least five successful warm runs, no unsupported/skipped runs, a failure rate no greater than 5%, and a warm p95. If CLI fails this gate, select no alternative.
2. **Candidate gate:** COM, PowerShell, and index must pass the same reliability gate. For non-startup operations, the core normalized result hash must match CLI; name/publisher/detail differences still require owner review. PowerShell’s reduced `show` result is explicitly ineligible for full-show parity.
3. **Gain gate:** candidate warm p95 must be at least **20% lower** than CLI **and** at least **50 ms lower** in absolute terms. This avoids replacing a working adapter for noise-level differences.
4. **Cold gate:** candidate and CLI cold runs must have succeeded, and candidate cold p95 must be no more than **1.25×** CLI cold p95. A warm-only win with a large first-run regression is rejected.
5. **Index gate:** index-direct is never selected from timings alone. `--approve-index-direct` is required after the owner reviews schema compatibility, snapshot freshness, source trust/signature provenance, and fallback behavior. It is only a candidate for search/show; list-installed, updates, and installer start-up remain unsupported.
6. **Selection:** choose the eligible candidate with the lowest warm p95 **per operation**. Otherwise retain CLI. REST is reported but is not an automatic candidate because the default source is pre-indexed and REST lacks local inventory/update semantics. Install/uninstall execution and consent never switch based on these read timings.

**Hypothetical example only:** if CLI warm p95 is 1,000 ms and COM is 700 ms with matching results, five or more warm successes, acceptable failures, and no cold regression, COM passes the numeric gate (300 ms/30%). If COM is 950 ms, it fails both the 20% and 50 ms gates. These numbers are invented to explain the rule and are not measurements.

## 8. What is known, assumed, and still needed

| Topic | Known from sources | Assumed / owner measurement required |
|---|---|---|
| CLI parsing | Commands and output fields are documented; UniGetUI has locking/timeout workarounds. | Actual owner cold/warm latency, localization/layout stability, and parse-error rate. |
| COM | Out-of-process activation, catalog/search/update types, and versioned contracts exist. | Whether activation or query time dominates on this PC; persistent-manager gains; elevation/package-context behavior. |
| PowerShell | Typed cmdlet outputs and update filtering exist. | Module availability/version, host versus runspace cost, agreement behavior, and reduced-detail parity. |
| REST | Reference endpoints and schemas exist; default community source is pre-indexed. | Owner-approved REST endpoint latency, schema compatibility, pagination, authentication, and throttling. |
| Index direct | SQLite normalized tables and MSIX packaging exist in the implementation. | Actual schema version, query correctness, page-cache benefit, freshness, signature/delta handling, and maintenance cost. |
| UniGetUI | Hybrid COM/CLI, tasks, locks, caches, and fallback code exist at the reviewed pin. | Which techniques help Packages without copying its agreement, identity, or resident-process behavior. |

The next action is the owner runbook in [`BENCHMARK-RUNBOOK.md`](BENCHMARK-RUNBOOK.md). Until those results are pasted back, the supported conclusion is **retain CLI and collect evidence**, not “COM is faster” or “direct SQLite is safe.”

## References

[^1]: [WinGet COM API specification: activation, catalog search, install/uninstall progress and result contracts](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/specs/%23888%20-%20Com%20Api.md).
[^2]: [`Microsoft.Management.Deployment.PackageManager.idl`: catalog/package/version types, `IsUpdateAvailable`, composite search behavior, and match filters](https://github.com/microsoft/winget-cli/blob/master/src/Microsoft.Management.Deployment/PackageManager.idl).
[^3]: [`ManagementDeploymentFactory.cs`: COM CLSIDs, activation, and factory methods used by the PowerShell engine](https://github.com/microsoft/winget-cli/blob/master/src/PowerShell/Microsoft.WinGet.Client.Engine/Helpers/ManagementDeploymentFactory.cs).
[^4]: [`Find-WinGetPackage` help: typed output, exact matching, and source-agreement behavior](https://github.com/microsoft/winget-cli/blob/master/src/PowerShell/Help/Microsoft.WinGet.Client/Find-WinGetPackage.md).
[^5]: [`PSCatalogPackage.cs` and `PSPackageVersionInfo.cs`: available versions and detail wrappers](https://github.com/microsoft/winget-cli/blob/master/src/PowerShell/Microsoft.WinGet.Client.Engine/PSObjects/PSCatalogPackage.cs) and [version-info wrapper](https://github.com/microsoft/winget-cli/blob/master/src/PowerShell/Microsoft.WinGet.Client.Engine/PSObjects/PSPackageVersionInfo.cs).
[^6]: [`Get-WinGetPackage` help: installed output, MSIX/ARP limits, update filtering, and agreements](https://github.com/microsoft/winget-cli/blob/master/src/PowerShell/Help/Microsoft.WinGet.Client/Get-WinGetPackage.md).
[^7]: [WinGet `source` command: source types, arguments, update time, and agreements](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/source.md) and [current `SourceList.cpp` default source/pre-indexed implementation](https://github.com/microsoft/winget-cli/blob/master/src/AppInstallerRepositoryCore/SourceList.cpp).
[^8]: [WinGet discussion #5396: pre-indexed MSIX containing the SQLite source database](https://github.com/microsoft/winget-cli/discussions/5396) and [issue #5338: old Azure Edge versus current CDN source argument](https://github.com/microsoft/winget-cli/issues/5338). These are implementation/issue evidence, not a stability guarantee.
[^9]: [`SQLiteIndex.h` and `ISQLiteIndex.h`: read disposition, schema versions, search, metadata, and delta/baseline APIs](https://github.com/microsoft/winget-cli/blob/master/src/AppInstallerRepositoryCore/Microsoft/SQLiteIndex.h) and [schema interface](https://github.com/microsoft/winget-cli/blob/master/src/AppInstallerRepositoryCore/Microsoft/Schema/ISQLiteIndex.h).
[^10]: [UniGetUI `WinGet.cs`: CLI invocation locking and related behavior at the reviewed pin](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.WinGet/WinGet.cs#L125-L167).
[^11]: [UniGetUI `WinGetCliHelper.cs`: version-list timeout and process cleanup at the reviewed pin](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.WinGet/ClientHelpers/WinGetCliHelper.cs#L546-L606).
[^12]: [UniGetUI `NativeWinGetHelper.cs`: activation fallbacks, catalog tasks, source-agreement setting, and installed-entry correlation](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.WinGet/ClientHelpers/NativeWinGetHelper.cs#L93-L190) and [search tasks](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.WinGet/ClientHelpers/NativeWinGetHelper.cs#L295-L407).
[^13]: [WinGet REST reference OpenAPI `WinGet-1.4.0.yaml`: `packageManifests`, `manifestSearch`, `information`, schemas, and continuation](https://github.com/microsoft/winget-cli-restsource/blob/main/documentation/WinGet-1.4.0.yaml) and [reference repository README](https://github.com/microsoft/winget-cli-restsource/blob/main/README.md).
[^14]: [WinGet schema `ManifestTable.cpp`](https://github.com/microsoft/winget-cli/blob/master/src/AppInstallerRepositoryCore/Microsoft/Schema/1_0/ManifestTable.cpp), [`IdTable.h`](https://github.com/microsoft/winget-cli/blob/master/src/AppInstallerRepositoryCore/Microsoft/Schema/1_0/IdTable.h), [`NameTable.h`](https://github.com/microsoft/winget-cli/blob/master/src/AppInstallerRepositoryCore/Microsoft/Schema/1_0/NameTable.h), and [`VersionTable.h`](https://github.com/microsoft/winget-cli/blob/master/src/AppInstallerRepositoryCore/Microsoft/Schema/1_0/VersionTable.h).
[^15]: [UniGetUI README/build documentation at the reviewed pin](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/README.md). NativeAOT statements are upstream claims, not independent benchmarks.
[^16]: [UniGetUI PR #5641: empty-query COM/REST selector mismatch and fallback behavior](https://github.com/Devolutions/UniGetUI/pull/5641).
[^17]: [WinGet `list` command and `--upgrade-available`](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/list.md).
[^18]: [WinGet issue #4320: COM installed-package correlation differences](https://github.com/microsoft/winget-cli/issues/4320). This is a failure report, not a claim that every version fails.
[^19]: [WinGet `search` command: filters and matching behavior](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/search.md).
[^20]: [WinGet `show` command: metadata and device-specific installer information](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/show.md).
[^21]: [WinGet `install` command: agreements, elevation/context, and installer behavior](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/install.md).
