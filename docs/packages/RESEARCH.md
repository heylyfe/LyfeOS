# Packages performance and reliability research

Research checked **2026-12-20**. Upstream pins are WinGet `3cd30920bb9b603bf350f92ec8578a9be9d68543`, UniGetUI `b4120db84e9db763b2306b2afcc7f7ab5f26c2db`, and Scoop `fdd8f6a77e42e9650a53b0a6f033b92f263e6dc5`.

All performance figures below are **engineering targets or hypotheses, not measured results**. The owner’s Windows PC must establish the baseline and decide whether the targets are met.

## 1. Decision

Keep the existing WinGet CLI adapter for this slice. Add a bounded in-memory cache, stale-only incremental refresh, labelled stale-offline fallback, and timeouts/cancellation for **read-only** CLI operations. Do not switch to COM or PowerShell, add a resident refresh service, or integrate Scoop before measuring on Windows.

Selected defaults:

- Five-minute freshness lifetime and at most 64 entries per search/show cache, with least-recently-used eviction; one installed-list snapshot.
- Exact query and package-ID cache keys. Fresh hits avoid a process; stale entries are refreshed only when requested.
- A 30-second timeout for each WinGet list/search/show process and a 60-second cooperative budget for a stale-refresh batch.
- Cancellation that kills and waits for a read-only child process. Refresh cancellation is also checked between package keys.
- No timeout or process kill applied to install/uninstall in this slice. A killed installer can leave partial state and child installers behind.
- Cache invalidation after every returned install/uninstall report, including failure or unknown state, because partial changes are possible. Errors returned before execution do not invalidate the cache.
- Stale fallback only for source I/O, command, timeout, or availability failures. Cancellation, parse errors, invalid input, consent errors, and authoritative “not found” results are not hidden by stale data.
- Cached details marked stale must not be used for a new consent prompt. Refresh `show` and issue a new prompt first.

This is the lowest-risk option because it preserves the existing consent boundary and Linux-testable trait while removing repeated process startup and making slow-source behaviour explicit.

## 2. WinGet COM and PowerShell APIs versus CLI parsing

| Surface | Structured output and stability | Speed and reliability trade-offs | Decision |
|---|---|---|---|
| WinGet CLI | The reviewed list/search/show references document human-readable tables and fields, not a versioned JSON contract for these commands. Column layout, localization, and client version can change parsing behaviour.[^5][^6] | One process per query adds startup cost. Text parsing is testable with recorded fixtures and works behind the current cross-platform trait, but ambiguous output must fail closed. | **Keep for now.** Add fixture coverage, exact identity checks, timeouts, and caching before considering a replacement. |
| `Microsoft.Management.Deployment` COM/WinRT | The API specification defines catalog, match, install-result, and progress types plus synchronous and asynchronous calls. Objects are created through an out-of-process COM server.[^1] Install progress deliberately has no overall percentage because installer progress cannot be estimated reliably.[^2] | Avoids text parsing and may reduce round trips, but adds Windows-only activation, apartment/threading, contract-version, registration, and error-mapping work. UniGetUI has packaged/lower-trust activation fallbacks and catalog tasks, demonstrating both structured access and integration complexity.[^10] | **Benchmark later on the owner PC.** Do not make it a prerequisite for the cache work. Isolate any future COM adapter behind the same trait. |
| `Microsoft.WinGet.Client` PowerShell | `Find-WinGetPackage` returns `PSFoundCatalogPackage` objects and `Get-WinGetPackage` returns `PSInstalledCatalogPackage` objects rather than requiring table parsing.[^3][^4] | Typed objects are attractive, but a new PowerShell/runspace process may cost more than the CLI saved. Module availability, execution policy, serialization, version mismatch, and error behaviour add deployment variables. | **Benchmark later.** Prefer in-process or persistent-runspace measurements over assuming one cmdlet per package is faster. |

The WinGet repository itself contains CLI, PowerShell, and COM surfaces, so the choice is an integration trade-off rather than a capability difference alone.[^25] UniGetUI’s CLI helper also serializes invocations because concurrent list/upgrade/search calls can produce partial or empty results; its lock has a 120-second safety timeout.[^9] Packages should likewise allow only one refresh worker per source until the owner PC shows that parallel calls are safe.

## 3. Caching and background refresh of the package index

Microsoft’s cache-aside guidance recommends loading on demand, matching expiration to access patterns, bounding/evicting entries, and invalidating after writes; it also warns that cached data can be stale and that local caches in different processes can diverge.[^7] Those rules apply directly to package inventory:

- Cache repeated list/search/show reads, not installers, consent decisions, credentials, or operation approval.
- Use short freshness lifetimes for installed state and update availability. A five-minute starting point matches UniGetUI’s installed-Appx snapshot lifetime.[^13]
- Label fresh, refreshed, and stale-fallback results. Never present stale data as current.
- Invalidate after operations because external processes can also change packages; a local cache cannot guarantee read-after-write consistency.
- Start in memory. A persistent cross-process cache needs a versioned schema, source/client identity, corruption recovery, size limits, and a consistency policy before it is added.

UniGetUI provides useful implementation evidence. Its Store catalog uses bounded expiring caches, shares concurrent fetches for one key, caps downloads at four, retains previous data after transient failures, and does not remember caller cancellation.[^12] Its icon cache validates cached content by hash, version, or size before reuse.[^16] Packages should copy the **bounded, validated, single-flight principles**, not the much larger cache or direct Store endpoint dependency.

For background refresh, use one low-priority worker, refresh only stale keys, coalesce duplicate requests, and stop when the app is idle or closing. UniGetUI coalesces IPC snapshot refreshes rather than starting unbounded parallel work.[^15] Its Windows efficiency-mode work reduces the power cost of an idle background process.[^14] Packages can do better for this repository’s goals by having **no resident process when idle**, rather than keeping a tray process alive and merely lowering its priority.

Expected gain: repeated fresh reads avoid process creation, and stale-only refresh avoids re-reading fresh keys. Expected risk: stale versions, memory growth, refresh storms, and hidden offline failures. These are measured with hit rate, processes spawned, refreshed-key count, memory, and stale-label tests in sections 10 and 11.

## 4. Batching update checks

Use one inventory/update listing before considering per-package calls. Microsoft documents `winget list --upgrade-available` for listing available updates,[^5] and the PowerShell `Get-WinGetPackage` example filters `IsUpdateAvailable`.[^4] A 50-package check should therefore start with one inventory request, not 50 `show` or upgrade processes.

Batching has limits:

- The inventory command can still refresh slow sources internally; batching removes process overhead, not network latency.
- Partial source failure must produce an incomplete-result warning, not an empty or fully current update list.
- Batch **checks** do not imply batch execution. Update installation still needs per-package plans, exact versions, dependency review, pin handling, and explicit consent.
- Compare the returned IDs and versions with a smaller per-package sample to detect missing or misparsed rows.

Expected gain: up to 50 read processes become one for a 50-package check, with the largest wall-time improvement when process startup dominates. Measure rather than assuming a 50× speedup.

## 5. What UniGetUI does for speed, and what Packages should do better

| Observed upstream approach | Evidence | Packages response |
|---|---|---|
| NativeAOT release builds are described as improving startup and reducing attack surface. This is an upstream claim, not an independent benchmark.[^17] | UniGetUI README | Measure cold start, binary size, memory, and attack surface for the Rust build. Do not claim Rust or NativeAOT is faster without same-machine results. |
| Native WinGet COM activation has packaged and lower-trust fallbacks; catalog searches can spawn tasks.[^10] | `NativeWinGetHelper.cs` | Reuse the structured-adapter idea, but defer COM until activation, threading, fallback, and parallel-call behaviour are measured. Start with one worker. |
| CLI calls are serialized, and version listing has a 30-second timeout that kills the process tree.[^9][^11] | `WinGet.cs`, `WinGetCliHelper.cs` | Adopt serialized reads and structured timeout errors. Drain stdout/stderr concurrently, kill and wait on read timeout/cancellation, and test that no child remains. |
| Store catalog caches are bounded and expiring, transient failures retain previous data, cancellation is not cached, and concurrent downloads are capped.[^12] | `MicrosoftStoreCatalog.cs` | Use smaller bounded caches, stale labels, one refresh worker, and no negative caching of cancellation or parse failures. |
| Installed Appx snapshots expire after five minutes; Store identity correlation must handle display names, family names, and version hints.[^13] | `InstalledAppxIndex.cs` | Use five minutes as an initial hypothesis and exact source/package identity wherever possible. Do not treat display name as identity. |
| IPC snapshot refreshes are coalesced.[^15] | `IpcSnapshotRefresher.cs` | Refresh only stale keys through one owner of the cache; fresh keys are not fetched again. |
| Idle background work can use Windows efficiency mode.[^14] | `BackgroundEfficiencyMode.cs` | Prefer no resident process when idle. If background refresh is later approved, suspend it when hidden and measure battery/CPU rather than adding animation or tray work. |
| Custom indeterminate progress rendering exists.[^18] | `IndeterminateProgressBars.cs` | Use native accessible progress only while work is active, with reduced-motion static text. Do not add continuous decorative rendering. |
| Scoop’s timeout helper can return an empty string after a timeout or read error.[^19] | `ScoopProcess.cs` | Return a structured `Timeout`/I/O error. Never convert a failed or cancelled read into empty inventory or apparent success. |

## 6. Slow or offline sources

Use layered behaviour rather than indefinite retries:

1. Keep the UI responsive and show “Contacting source” with an indeterminate state and elapsed time.
2. Apply a per-read timeout and an overall refresh budget. Kill and wait only for read-only child processes.
3. On timeout or availability failure, return labelled stale data if present; otherwise show a actionable offline error and Retry button.
4. Do not retry cancellation, parse errors, consent denial, or non-idempotent install/uninstall operations. Microsoft’s retry guidance specifically warns about aggressive retries and non-idempotent operations.[^8]
5. After repeated failures, back off per source with a bounded exponential delay and jitter, then allow one half-open probe. The circuit-breaker guidance recommends temporary blocking after repeated failures and limited recovery probes.[^26]
6. Record source, operation, deadline, cache status, and failure category without credentials or sensitive command lines.

Expected gain: faster failure recognition and continued read access to recent data, not a faster network. Risks include stale update information, retry load, and orphan processes. Measure time-to-error, time-to-cancel, retry count, stale-label correctness, and process cleanup.

## 7. Microsoft Store limits

The `msstore` source is a Microsoft Store catalog with its own source agreements,[^20] and Store package IDs differ from normal dotted WinGet IDs.[^21] Search, show, or install support must not be treated as proof of update, uninstall, pin, or rollback support. `Get-WinGetPackage` also documents `MSIX` and `ARP` identifiers that cannot be correlated to a WinGet source.[^4]

UniGetUI’s Store implementation shows the extra work involved: direct catalog endpoints, market/locale handling, bounded lookup caches, Appx identity correlation, and a comment describing process-wide COM security interaction.[^12][^13] Packages should avoid taking a new dependency on undocumented direct Store endpoints in this slice.

Default behaviour:

- Use supported WinGet/Store interfaces and report capabilities per package and user context.
- Hand off to Microsoft Store or Windows Settings when Packages cannot perform an operation.
- Do not promise Store pinning, batch servicing, or rollback.
- Test signed-in and signed-out states, per-user packages, market/locale, offline catalog access, and identity correlation on the owner PC.

Expected gain: fewer false operations and clearer recovery, not higher raw throughput. Measure successful handoffs and unsupported-capability detection.

## 8. Scoop integration cost

Scoop is a separate PowerShell-based ecosystem with buckets, JSON manifests, shims, automatic dependency installation, optional global installs, persisted state, and installer or script-based packages.[^22] Its command surface includes `depends`, `hold`/`unhold`, `cleanup`, `update`, and `uninstall`, each requiring distinct semantics and tests.[^23]

A correct adapter therefore needs more than process spawning:

- PowerShell/runspace startup and version detection.
- Bucket identity, manifest provenance, script review, and explicit consent for arbitrary install/uninstall scripts.
- User versus global scope and elevation handling.
- Dependency order, persisted-data warnings, shim/PATH changes, hold behaviour, and cleanup interaction.
- Structured output parsing, slow-bucket timeouts, offline behaviour, and no universal rollback claim.

UniGetUI’s Scoop helper already demonstrates why stdout/stderr must be drained concurrently, but its empty-string timeout fallback is a behaviour Packages should not copy.[^19] **Defer Scoop** until a separate audited plan justifies this cost. Measure PowerShell startup, bucket refresh, manifest/script coverage, and failure recovery before estimation.

## 9. Update-check progress without blocking the UI

Microsoft’s Windows guidance says long work should run off the UI thread and UI updates should be posted back with `DispatcherQueue.TryEnqueue`.[^24] The WinGet COM specification likewise demonstrates background calls followed by a return to the UI thread, and notes that overall installer percentage is not knowable.[^1][^2]

Use this model:

- UI thread: input, rendering, consent, and small state transitions only.
- One worker per source: list/search/show and stale refresh; no concurrent installer execution.
- Messages: `Started`, `SourceDelayed`, `ItemCompleted { completed, total }`, `StaleFallback`, `Cancelled`, and `Finished`.
- Show determinate progress only for a known batch of package keys. Use indeterminate progress for source contact and installer execution.
- Throttle visual updates to about 100 ms and coalesce stale results by generation so an older refresh cannot overwrite a newer one.
- Cancellation must be visible immediately; the final state must distinguish cancelled, partial, failed, stale, and completed.
- Use reduced-motion static text and polite, infrequent screen-reader announcements rather than announcing every package.

Expected gain: input remains usable during slow checks. Target input latency below 100 ms and read-cancellation acknowledgement below 500 ms on the owner PC; these are targets, not claims.

## 10. Expected gains, risks, and measurement matrix

| Change | Expected gain to validate | Main risks | Owner-PC measurement |
|---|---|---|---|
| Fresh in-memory cache | p95 fresh hit below 50 ms and zero WinGet processes on a hit | Stale identity/version, excess memory, false offline success | Hit/miss ratio, p50/p95 latency, process count, working set, stale labels |
| Stale-only incremental refresh | Fewer reads when only a small subset is due; no fixed percentage assumed | Refresh storms, older result overwriting newer data | Due/refreshed/skipped counts, generations, CPU, worker count |
| One batch update listing | Up to 50 read processes become one for 50 packages | Source refresh still slow; incomplete rows mistaken for no updates | Wall time, process count, ID/version completeness, partial-source warnings |
| Read timeout and cancellation | Cancellation acknowledged below 500 ms; UI input below 100 ms | Orphan children, partial output, misleading empty results | Slow-source time-to-error/cancel, output classification, remaining processes |
| COM or PowerShell later | Less parsing code and fewer layout defects; speed unknown | Activation/runspace cost, version and threading issues | Same-query cold/warm median and p95, memory, error rates |
| Store capability handoff | Fewer invalid operations | Account/context and identity differences | Supported-operation matrix and handoff success |
| Scoop later | Broader coverage | Scripts, elevation, buckets, persisted data, rollback limits | Startup/refresh cost, audited manifest coverage, recovery tests |

## 11. Owner Windows PC protocol

1. **Record the environment.** With the owner’s approval, record Windows build, hardware, WinGet version, PowerShell/module versions, source agreements, account/context, network state, and the fixed package set. The roadmap reference machine is Ryzen 5 9600X with 16 GB DDR5; do not substitute sandbox results.
2. **Establish baselines.** For identical list/search/show queries, run cold and warm trials at least 10 times each for CLI and any COM/PowerShell candidate. Report median, p95, min/max, variance, CPU, working set, and process count. Keep the first cold run separate.
3. **Measure cache behaviour.** Repeat identical queries, then vary query/ID, expire entries, fill beyond 64 entries, and simulate an unavailable test source. Verify hit rate, eviction, memory, freshness labels, and that stale details cannot silently authorize installation.
4. **Measure batching.** Compare per-package checks with one `winget list --upgrade-available` over a fixed 50-package set. Compare IDs/versions and test one failing source to confirm partial results are labelled.
5. **Test slow and offline behaviour.** Use an owner-approved slow/test source or controlled network condition; do not disrupt the owner’s normal network. Measure timeout, cancellation, retry/backoff, UI input latency, and remaining WinGet processes. Never cancel a real installer for this benchmark.
6. **Validate Store and real operations.** Check Store sign-in state, user context, identity correlation, supported operations, and handoffs. Run real install/uninstall only on explicitly approved disposable packages with new consent prompts.
7. **Validate progress and accessibility.** During a slow refresh, measure input latency and try keyboard, Narrator/NVDA, contrast, DPI, and reduced motion. Confirm there is no continuous rendering or resident process after exit.
8. **Tune from evidence.** Adjust the five-minute TTL, 30-second read timeout, 60-second refresh budget, and cache bounds from p95 results. Require separate owner approval before persistent caching, automatic background refresh, COM adoption, or Scoop integration.

## 12. Implementation boundary for the next change

The selected implementation adds `CachedSource` behind `SourceAdapter`, exact-key bounded entries, fresh/refreshed/stale status, stale-only refresh reports, and invalidation after operation reports. `CallControl` adds read deadlines and a cancellation token; the system runner drains output concurrently and kills/waits read children on deadline or cancellation. WinGet list/search/show use the control; install/uninstall remain uncontrolled by this timeout layer.

Linux tests use `FakeSource` for hit/miss/stale/offline/refresh/invalidation behaviour and a controlled child process for real timeout/cancellation mechanics. `x86_64-pc-windows-msvc` is compile-checked only. Real WinGet timing, COM/PowerShell comparison, Store behaviour, installer safety, and UI responsiveness remain owner-PC work.

## References

[^1]: [WinGet COM API specification, object creation and catalog search](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/specs/%23888%20-%20Com%20Api.md#L24-L117).
[^2]: [WinGet COM API contract and install-progress limitations](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/specs/%23888%20-%20Com%20Api.md#L318-L420).
[^3]: [`Find-WinGetPackage` typed output](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/src/PowerShell/Help/Microsoft.WinGet.Client/Find-WinGetPackage.md#L262-L265).
[^4]: [`Get-WinGetPackage` installed-package limits and update filtering](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/src/PowerShell/Help/Microsoft.WinGet.Client/Get-WinGetPackage.md#L23-L62).
[^5]: [WinGet `list` command and `--upgrade-available`](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/list.md).
[^6]: [WinGet `search`](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/search.md) and [`show`](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/show.md) command references.
[^7]: [Microsoft Azure Architecture Center: Cache-Aside pattern](https://learn.microsoft.com/en-us/azure/architecture/patterns/cache-aside).
[^8]: [Microsoft Azure Architecture Center: Retry pattern](https://learn.microsoft.com/en-us/azure/architecture/patterns/retry).
[^9]: [UniGetUI WinGet CLI invocation lock and timeout](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.WinGet/WinGet.cs#L125-L167).
[^10]: [UniGetUI native WinGet activation fallbacks](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.WinGet/ClientHelpers/NativeWinGetHelper.cs#L93-L190) and [catalog tasks](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.WinGet/ClientHelpers/NativeWinGetHelper.cs#L299-L407).
[^11]: [UniGetUI WinGet version-list timeout and process-tree cleanup](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.WinGet/ClientHelpers/WinGetCliHelper.cs#L546-L606).
[^12]: [UniGetUI Store catalog cache and concurrency policy](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.MicrosoftStore/Internal/MicrosoftStoreCatalog.cs#L29-L87) and [bounded single-flight cache](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.MicrosoftStore/Internal/MicrosoftStoreCatalog.cs#L539-L619).
[^13]: [UniGetUI installed Appx identity correlation and five-minute snapshot](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.MicrosoftStore/Internal/InstalledAppxIndex.cs#L33-L77) and [snapshot expiration](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.MicrosoftStore/Internal/InstalledAppxIndex.cs#L143-L155).
[^14]: [UniGetUI background efficiency mode](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.Avalonia/Infrastructure/BackgroundEfficiencyMode.cs#L13-L24).
[^15]: [UniGetUI IPC snapshot refresh coalescing](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.Interface.IpcApi/IpcSnapshotRefresher.cs#L13-L61).
[^16]: [UniGetUI validated icon cache](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.Core.IconStore/IconCacheEngine.cs#L95-L189).
[^17]: [UniGetUI NativeAOT build documentation](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/README.md#L97-L105).
[^18]: [UniGetUI indeterminate progress rendering](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.Avalonia/Infrastructure/IndeterminateProgressBars.cs#L11-L95).
[^19]: [UniGetUI Scoop process reads and timeout fallback](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/src/UniGetUI.PackageEngine.Managers.Scoop/Helpers/ScoopProcess.cs#L39-L55).
[^20]: [WinGet source command, `msstore`, and source agreements](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/source.md).
[^21]: [WinGet install command, exact IDs, agreements, and `msstore` identifiers](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/install.md).
[^22]: [Scoop README: scripts, dependencies, installation, and package types](https://github.com/ScoopInstaller/Scoop/blob/fdd8f6a77e42e9650a53b0a6f033b92f263e6dc5/README.md#L32-L65) and [portable/installer/script packages](https://github.com/ScoopInstaller/Scoop/blob/fdd8f6a77e42e9650a53b0a6f033b92f263e6dc5/README.md#L99-L103).
[^23]: [Scoop command reference](https://github.com/ScoopInstaller/Scoop/wiki/Commands).
[^24]: [Microsoft Windows apps: Keep the UI thread responsive](https://learn.microsoft.com/en-us/windows/apps/develop/performance/keep-ui-thread-responsive).
[^25]: [WinGet repository: CLI, PowerShell, and COM surfaces](https://github.com/microsoft/winget-cli/tree/3cd30920bb9b603bf350f92ec8578a9be9d68543).
[^26]: [Microsoft Azure Architecture Center: Circuit Breaker pattern](https://learn.microsoft.com/en-us/azure/architecture/patterns/circuit-breaker).
