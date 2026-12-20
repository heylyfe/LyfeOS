# Packages specification

- **Status:** Proposed P2 specification; implementation is not approved by this document.
- **Platform:** Windows 11, standalone app first.
- **V1 sources:** WinGet and Microsoft Store, with Store actions limited to capabilities exposed by the installed Windows components and the selected package.
- **Later sources:** Scoop after a separate audit and plan; WSL only as a later option.
- **Architecture direction:** Platform-neutral Rust core, a source-adapter trait, and Windows APIs behind platform adapters.

## 1. Purpose and decisions

Packages provides one accessible Windows 11 interface for discovering, inspecting, installing, removing, and updating applications. It makes package origin, publisher, version, dependencies, requested privileges, and source-reported system changes visible before execution. It does not hide package-manager limitations behind a uniform interface.

The following defaults resolve the initial scope:

| Decision | Default |
|---|---|
| V1 source scope | WinGet plus capability-limited Microsoft Store support. Scoop is post-v1; WSL is not committed. |
| Automation | User-initiated operations only in v1. No automatic updates, resident update service, or unattended mode. |
| Rollback | No automated rollback in v1 for any source. Uninstall, reinstall, and System Restore are not presented as package rollback. |
| Version pins | Packages-local exact-version update holds for WinGet. They do not control WinGet, Microsoft Store, or other updaters outside Packages. Store pinning is unsupported in v1. |
| Large-install threshold | Explicit additional consent at 500 MB or more downloaded, 1 GB or more estimated installed size, or an equivalent batch total. Unknown size is treated as large until refreshed. |
| Batch failure policy | Stop on the first failure by default and report completed, failed, skipped, and not-started items. |
| Upstream strategy | Use UniGetUI as a reference only and build the Packages application independently. Integrate with the installed WinGet client; do not fork either project. |

These are product defaults, not claims about capabilities that a source or installer does not provide.

## 2. Scope

### 2.1 V1 scope

- Discovery of installed applications and available packages from supported sources.
- Search with source filters, exact package identity, publisher, current version, available version, architecture, and scope where available.
- Package details and a pre-execution plan for install, uninstall, and update.
- Single-package install, uninstall, and update when the source adapter and package both support the operation.
- Batch update with per-package selection, dependency and consent review, pinned-package exclusion, cancellation between steps, and an itemized result.
- Direct and transitive dependency display when exposed by the source, including reverse dependencies where available.
- Packages-local version pins for WinGet packages, with visible scope and security-update warnings.
- Publisher, source, version, verification, dependency, and installation-change display before consent.
- Local operation history and recovery guidance that accurately states what was and was not changed.
- A Rust core tested on Linux with fake sources, plus Windows integration tests against real supported APIs.

### 2.2 Non-goals

- Silent or unattended installation, updating, uninstallation, dependency installation, script execution, or elevation.
- A universal rollback, snapshot, or transaction system.
- Windows Update, operating-system servicing, firmware, driver, Secure Boot, TPM, Defender, or anti-cheat management.
- Debloat, registry cleaning, kernel modification, injection, security-control bypasses, or disabling installer malware checks.
- Replacement of the Microsoft Store or Windows Settings when they own an operation.
- Automatic removal of dependencies, user data, or shared runtimes.
- Arbitrary WinGet configuration/DSC application, environment provisioning, dotfiles, SDK bundles, or developer workspace setup.
- Scoop execution in v1 and all WSL execution in v1.
- Telemetry or credential collection. Packages must never handle UAC credentials directly.

**Developer environment setup requires a separate later specification.** That specification must define resource-level consent, idempotence, configuration scope, failure recovery, and rollback limits. Packages v1 may install one explicitly selected package, but must not represent that as provisioning a developer environment.

## 3. Source support and capability limits

Capabilities are determined per source **and per package**. An adapter must report unsupported operations explicitly; the UI must disable or hand off those operations with an explanation rather than imitate success.

| Source | Status | Discovery and search | Install | Uninstall | Update and batch update | Dependencies | Version pinning |
|---|---|---|---|---|---|---|---|
| WinGet | **V1** | Yes, using configured WinGet sources | Yes when the selected package and installer support it | Yes when WinGet and the installed package support it | Yes for supported packages; batch uses the same per-package checks | Show direct/transitive data when exposed; otherwise show “Not reported” | Packages-local update hold in v1; native WinGet pin mapping is later work |
| Microsoft Store | **V1, limited** | Yes through supported Store/WinGet interfaces | Yes only when the selected Store interface supports the exact package and user context | Use a supported Windows interface or hand off to Settings/Store; never claim unsupported removal | Use a supported interface or hand off to Microsoft Store; batch includes only executable items | Show Store/WinGet data when available; otherwise show “Not reported” | Not supported in v1; external Store updates are not blocked |
| Scoop | **Post-v1** | Planned | Planned after manifest, script, bucket, and licence audits | Planned with explicit persisted-data warnings | Planned, including batch rules | Planned using Scoop dependency data | Planned mapping to Scoop hold/unhold after capability tests |
| WSL | **Later option only** | Out of scope | Out of scope | Out of scope | Out of scope | Out of scope | Out of scope |

Additional rules:

1. WinGet is a prerequisite, not something Packages silently bootstraps. If it is missing or too old, Packages displays official installation guidance and refuses dependent operations.
2. Store search, details, or install support does not imply Store update, uninstall, pin, or rollback support. Each capability is checked independently.
3. Applications detected through inventory but not manageable by a source are labelled “Detected only.” Packages must not offer actions it cannot perform.
4. Source agreements and package agreements are shown to the user. Packages never pre-accepts them with silent flags.
5. Scoop requires a later spec update and upstream security/licence review before implementation. WSL requires a separate later option specifying distro selection, package-manager boundaries, and consent; v1 must not invoke `wsl.exe`.

## 4. User workflows

### 4.1 Discovery and search

- Refresh inventory on demand and after a completed operation. Show the last successful refresh and cache freshness; stale or partial results are labelled.
- Search across enabled sources or within one source. Resolve duplicate names by source and exact package ID, never by display name alone.
- Package identity includes source, package ID, version, architecture, and user/machine scope where applicable.
- Keep a bounded, clearable local cache. A cached result is not represented as current, and an empty result caused by a source failure is not represented as “no packages.”
- Do not run a persistent indexing or update service in v1.

### 4.2 Package details and trust display

The details page and consent dialog present the same core facts:

| Field | Required behaviour |
|---|---|
| Publisher | Distinguish package publisher, installer signer, Store publisher, and source-manifest maintainer. “Verified publisher” is shown only when the relevant platform signature or Store identity validates it. |
| Source | Name the actual source, such as the WinGet community repository, Microsoft Store, or a later Scoop bucket. Show source agreement status and whether the source is community, Microsoft, or third-party managed. |
| Version | Show current and target versions separately, plus architecture, scope, installer type, and release-notes link when available. “Latest” or unknown versions are labelled rather than invented. |
| Verification | Show installer hash and signature verification status where supported. Unknown, unsigned, mismatched, or unverified states remain visible; presence in a source is not a safety guarantee. |
| Dependencies | List direct and transitive dependencies, Windows features, and reverse dependencies when reported. Unknown dependency data means “Not reported,” not “None.” |
| Installation changes | Separate source-reported changes, observed changes, and unknown changes. Never convert missing metadata into a claim that nothing else will change. |
| Size and privilege | Show download size, estimated installed size, install scope, elevation request, and reboot request when known. Unknown values are explicit. |

V1 does not reduce trust to a single “safe” badge or score. A community source, a known publisher name, or a successful download does not by itself establish trust.

### 4.3 Install

1. Resolve the exact package, architecture, scope, version, installer, dependencies, and source agreements.
2. Present a reviewable plan containing publisher/source/version, verification state, dependencies, download and disk estimates, privilege and reboot requests, and known installation changes.
3. Obtain explicit consent for the plan. Any material change to package, version, installer, dependencies, scope, size, or privilege invalidates that consent and requires review again.
4. Check free space and filesystem location before download. Download and verify through the source’s supported mechanisms without bypassing hash, signature, SmartScreen, Defender, or malware checks.
5. Execute only the approved plan. Dependencies and installer scripts are part of the consent boundary, not silent side effects.
6. Re-scan installed state and report success, failure, partial completion, or unknown state. A process exit code alone is not proof of a successful installation.

### 4.4 Uninstall

- Require a new explicit plan and consent for the exact installed package and scope.
- Show the source-reported uninstaller, known removal targets, reboot request, persisted/user-data behaviour, and unknown effects before execution.
- Do not remove dependencies, shared runtimes, caches, or user data unless separately selected and explicitly approved.
- Hand off to Settings, Microsoft Store, or vendor instructions when the source cannot perform the removal.
- Re-scan afterwards. “Uninstaller exited” and “package and all data removed” are different results; only claim the former unless the latter is verified.

### 4.5 Update and batch update

- Show current version, target version, publisher/source, verification, dependencies, size, privilege, installation changes, release notes, and reboot request before updating.
- Never enable automatic updates in v1. Pins and unsupported packages are skipped and reported, not silently dropped.
- Batch update starts with a preview containing every selected item, all dependencies, individual and total sizes, privileged items, pinned exclusions, and estimated disk requirements.
- Apply the large-install consent threshold to both individual items and batch totals. Privileged items are individually identifiable in the consent view.
- Stop on the first failure by default. Cancellation is best-effort between steps; Packages must not claim it can cancel or undo an installer already running.
- Produce an itemized final report: succeeded, failed, skipped, cancelled, not started, and unknown. Do not roll back earlier successful items implicitly.

### 4.6 Dependency view

- Provide an accessible list as well as any optional graph; the graph is not the only way to inspect relationships.
- Distinguish package dependencies, Windows features, runtime requirements, and installer-reported prerequisites.
- Show direct and transitive dependencies, installation order where known, and reverse dependencies where available.
- Mark missing or stale dependency data. Do not infer that a package has no dependencies because an adapter failed to query them.
- Dependency installation requires inclusion in the approved plan. Dependency removal is never an automatic consequence of uninstalling a parent.

### 4.7 Version pinning

- A v1 pin records the source, exact package ID, installed version, creation reason, and **Packages-only** scope.
- Packages skips that version in single and batch update views and displays “Pinned in Packages” beside the package.
- A pin does not block WinGet run elsewhere, Microsoft Store servicing, vendor updaters, or Windows Update. The UI must state this wherever pinning is controlled.
- Show a warning that pins can retain vulnerable versions. Applying an update to a pinned package requires an explicit unpin or one-time override.
- Store packages cannot be pinned in v1. Native WinGet pins and Scoop holds may be mapped in later phases only after their blocking behaviour is tested; they must not be conflated with Packages-local holds.

## 5. Installation-change visibility

Before execution, Packages lists all applicable changes reported by the source, including:

- Dependencies and Windows features to be installed or changed.
- User- or machine-wide scope and requested elevation.
- Installation locations, shortcuts, PATH or environment changes, and file associations when reported.
- Services, scheduled/background tasks, firewall changes, shell extensions, and system-setting changes when reported.
- Files or directories extracted from archives and any persisted data identified by the source.
- Reboot requests and side-by-side versus replace-previous version behaviour.

The plan labels each item **Source-reported**, **Observed**, or **Unknown**. Installer metadata is often incomplete, so the consent text must state that the installer may make additional changes. Post-operation history records observed results without claiming to be a complete filesystem or registry diff.

## 6. Safety and consent rules

1. **No silent arbitrary installers.** Searching, refreshing, selecting a package, or opening a details page must not execute an installer, uninstaller, dependency, script, or configuration. Every execution requires a reviewed plan and explicit consent.
2. **No hidden dependencies or scripts.** Dependencies, nested installers, archive extraction, manifest scripts, and uninstall scripts are shown as execution steps when present. Unknown script content is not described as safe.
3. **Explicit privileged consent.** Machine-wide installation, elevation, global scope, services, shell extensions, firewall or system-setting changes require specific consent. Windows UAC owns elevation; Packages never captures or stores credentials and never silently elevates.
4. **Explicit large-install consent.** Downloads of at least 500 MB, estimated installations of at least 1 GB, equivalent batch totals, and unknown sizes require an additional explicit acknowledgement. Free-space checks precede execution.
5. **Exact identity and arguments.** Use exact source/package identity and structured argument passing. Do not use ambiguous names, shell-concatenated commands, force flags, malware-scan bypasses, or automatic agreement acceptance.
6. **Verification failures block execution.** Hash mismatch, signature failure, untrusted source changes, or an unverified required installer stops the operation unless a supported source workflow provides a separately reviewed resolution. Packages must not teach users to bypass security warnings.
7. **Reboot requires separate consent.** Save-work warnings and reboot requests are shown before execution. Packages never reboots silently and never uses a reboot flag as part of a batch default.
8. **Least privilege and compatibility.** Run as the standard user by default. Preserve Defender, Windows Update, Secure Boot, TPM, Store, drivers, Xbox/Game Pass, and anti-cheat compatibility. Out-of-scope system components are not managed.
9. **Local, minimal history.** Record package identity, source, target version, consent time, result, and relevant exit/reboot status. Do not record tokens, credentials, or sensitive command-line values. Provide a clear-history control.
10. **Honest cancellation and failure.** Cancellation and failure messages distinguish not started, partially completed, completed with unknown state, and verified completed. None is labelled “rolled back” without a real rollback capability.

## 7. Rollback and recovery limits

**V1 has no automated rollback button or promise for any source.** Uninstalling a new version is not rollback, side-by-side installation is not rollback, and reinstalling an older installer is not a transaction.

| Source | Rollback limit and permitted recovery wording |
|---|---|
| WinGet | WinGet does not provide a generic package rollback transaction. An older version may be reinstalled manually only if its manifest and installer remain available, the installer supports downgrade, and application-data compatibility is acceptable. Side-by-side behaviour and `uninstallPrevious` are package-dependent. |
| Microsoft Store | Packages promises no Store rollback. Store/MSIX servicing owns available operations; use Microsoft Store, Windows Settings, or vendor recovery guidance. App data is not assumed to be versioned or restorable. |
| Scoop | No universal rollback is promised. Cached installers or bucket history may permit a manual older installation, but cleanup, manifest removal, shim changes, custom scripts, and data migrations can prevent it. Persisted data requires separate caution. |
| WSL | Not assessed and not offered. A later specification must identify the distro and package manager and must not treat snapshots or package reinstall as universal rollback. |

Recovery guidance in v1 is limited to operation history, verified current state, vendor/source instructions, and explicitly user-initiated reinstall or uninstall. Packages must not invoke System Restore or claim that it preserves application data.

A future source adapter may expose a genuine rollback capability only with a distinct capability flag, source-specific documentation, and acceptance tests proving restoration of both package version and relevant data. Until then, rollback UI remains absent.

## 8. Architecture

### 8.1 Layers

1. **Packages UI:** Native Windows 11 presentation following the shared design and accessibility guidance. It renders plans, trust facts, capabilities, progress, and results; it contains no source-specific execution logic.
2. **Application service:** Coordinates UI requests, consent tokens, operation lifetime, cancellation, local history, and refresh. It runs on demand rather than as a persistent background service.
3. **Rust core:** Owns the package identity model, search normalization, capability negotiation, plan construction, dependency graph, pin policy, batch orchestration, result classification, and cache rules. It has no direct Windows API dependency.
4. **Source adapters:** Implement the conceptual `SourceAdapter` trait for WinGet now, Microsoft Store within its reported limits, and Scoop only later. The trait covers search, details, inventory, dependency queries, plan creation, execution, cancellation, and capability reporting. Unsupported operations return an explicit capability result rather than a simulated success.
5. **Platform adapters:** Keep process invocation, filesystem and free-space checks, signature/hash verification, Store/MSIX APIs, WinGet interfaces, UAC handoff, reboot detection, and inventory APIs outside the core. Scoop and WSL platform work is likewise outside v1.

The UI and core communicate through versioned data contracts. Package identity and capability data are versioned so an older UI cannot accidentally execute a newer, broader plan.

### 8.2 Execution isolation

- Use a short-lived operation runner so a failed installer or adapter does not require a resident service.
- Pass structured arguments and exact identities across the UI/core/adapter boundary. Consent references the reviewed plan, not merely a package name.
- Run privileged children only through supported Windows elevation after explicit consent. The standard-user UI remains separate from elevated execution.
- Suspend hidden rendering and leave no background process after the app and operation runner exit.

### 8.3 Linux testing with fake sources

- Fake source adapters implement the same trait and capability contract as real adapters, with deterministic package catalogs, dependency graphs, sizes, privileges, failures, and installation states.
- A fake platform records requested actions and simulates hash failures, source outages, cancellation, partial completion, reboot requests, and missing capabilities.
- Linux tests cover planning, consent invalidation, exact identity, dependency traversal, pins, batch stopping, result classification, cache staleness, and the rule that unsupported operations never execute.
- Linux tests do **not** prove WinGet, Store, MSIX, UAC, signer, installer, or reboot behaviour. Those require Windows integration tests in a disposable VM or on an explicitly approved test system.

### 8.4 Accessibility and performance budgets

The UI must support complete keyboard operation, visible focus, screen-reader names and states, readable typography, contrast, reduced motion, and 100–300% DPI without clipped consent information. It uses solid surfaces and avoids continuous animation or rendering.

These are **proposed acceptance budgets, not measured results**:

- Cold launch to interactive in at most 2 seconds and warm launch in at most 1 second on the roadmap reference Windows machine.
- Local filtering and ranking of 10,000 cached package records in at most 250 ms, excluding network/source response time.
- At most 200 MB working set while idle with no operation running.
- No resident process or hidden rendering after exit; report CPU, memory, and variance rather than claiming unmeasured efficiency.

## 9. Upstream audit and reuse decisions

Metadata and licence texts were checked on **2026-12-20**. The recorded commits are audit pins for this decision, not a promise to track upstream automatically. This specification imports no code.

| Project | Exact upstream and audited commit | Licence | Integrate, fork, or build independently |
|---|---|---|---|
| UniGetUI | [Devolutions/UniGetUI](https://github.com/Devolutions/UniGetUI), [commit `b4120db84e9db763b2306b2afcc7f7ab5f26c2db`](https://github.com/Devolutions/UniGetUI/commit/b4120db84e9db763b2306b2afcc7f7ab5f26c2db). The former `marticl/UniGetUI` address was not used because it returned 404 during this audit. | [MIT](https://github.com/Devolutions/UniGetUI/blob/b4120db84e9db763b2306b2afcc7f7ab5f26c2db/LICENSE), copyright Martí Climent. | **Build independently; reference only, no fork or code integration in v1.** Use it to compare discovery, installed/update views, and batch workflows. The desired Rust core, explicit capability model, and consent boundary justify an independent implementation rather than importing its application stack. Any later copied code requires a fresh audit, copyright/licence notices, dependency review, and SBOM. |
| WinGet | [microsoft/winget-cli](https://github.com/microsoft/winget-cli), [commit `3cd30920bb9b603bf350f92ec8578a9be9d68543`](https://github.com/microsoft/winget-cli/commit/3cd30920bb9b603bf350f92ec8578a9be9d68543). | [MIT](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/LICENSE), copyright Microsoft Corporation. | **Integrate as an external prerequisite; do not fork.** Build the WinGet source adapter and UI independently, invoke supported interfaces of the installed client, and negotiate capabilities by client/package version. Do not redistribute WinGet binaries in v1. Any future source or binary redistribution requires MIT notices, third-party notices, dependency/security review, and SBOM. |

Scoop is only a prospective external source dependency. Its repository and command behaviour are references for the later plan, not approval to import or execute it. Before Scoop implementation, record its exact commit, interpret its dual licence terms with the project’s licence file, audit buckets/manifests and scripts, and document redistribution obligations.

## 10. Phased plan and acceptance tests

Implementation remains subject to the roadmap’s P0/P1 gates and owner approval. Real package operations use a disposable Windows 11 VM or explicitly approved test packages; no test agent may install software on the owner’s desktop without permission.

### Phase 0 — Core contract and fake sources

Deliver the package/capability model, Rust core boundaries, consent-plan model, fake platform, and fake WinGet/Store adapters.

- **AT-01:** The core test suite runs on Linux without Windows APIs or real installers and covers identity, planning, dependencies, pins, cache freshness, and result classification.
- **AT-02:** Every unsupported fake-adapter operation is denied before execution and shown with a reason; no fallback adapter executes it.
- **AT-03:** Changing version, installer, dependency, scope, size, or privilege after consent invalidates the plan and blocks execution until renewed consent.

### Phase 1 — WinGet single-package workflows

Deliver WinGet discovery/search, details, install, uninstall, update, and dependency view.

- **AT-04:** Duplicate display names resolve by exact source and package ID; ambiguous results never execute.
- **AT-05:** Details and consent views show publisher, source, current/target version, verification, dependencies, size, privilege, and known/unknown installation changes.
- **AT-06:** Hash/signature failures block execution; large, unknown-size, and privileged fake and real test plans require the specified additional consent.
- **AT-07:** Uninstall leaves dependencies and user data untouched unless separately approved, and post-scan results distinguish removed, partially removed, and unknown states.
- **AT-08:** Update tests cover replace-previous, side-by-side, unavailable target, and unknown installed version. None displays or claims rollback.

### Phase 2 — Microsoft Store limits and version pins

Deliver supported Store workflows, explicit external handoffs, and Packages-local WinGet pins.

- **AT-09:** Store tests prove each supported install/uninstall/update path independently. Unsupported actions hand off to Settings/Store and never report false success.
- **AT-10:** A WinGet pin excludes the exact version from Packages single and batch updates; a one-time override requires consent, and external WinGet/Store/vendor updates are not claimed to be blocked.
- **AT-11:** Store pinning and rollback controls are absent. Source outages and stale caches are labelled and never shown as empty inventory or successful operations.

### Phase 3 — Batch update and V1 hardening

Deliver batch update, operation history, recovery wording, accessibility, and performance validation.

- **AT-12:** A mixed batch shows individual and total size/privilege, skips pinned and unsupported items, stops on the first failure by default, and accurately reports succeeded, failed, skipped, cancelled, not-started, and unknown items.
- **AT-13:** Cancellation between steps starts no further installer; cancellation during an installer and reboot requests are described honestly and never labelled rollback.
- **AT-14:** Keyboard-only, NVDA, and Narrator checks complete every workflow; focus, names/states, contrast, reduced motion, and 100–300% DPI pass without hiding consent details.
- **AT-15:** Cold/warm launch, 10,000-record local search, idle memory, and exit behaviour are measured on the reference Windows machine with variance reported against the budgets in section 8.4.
- **AT-16:** History contains no credentials or tokens, recovery text matches actual source limits, hidden rendering suspends, and no process remains after exit.

**V1 exit:** AT-01 through AT-16 pass, Windows integration evidence is attached, upstream notices/SBOM are complete for anything distributed, and all limitations remain visible in the UI.

### Phase 4 — Post-v1 Scoop evaluation

Deliver Scoop only after an approved spec update and upstream audit.

- **AT-17:** Bucket/source and manifest-maintainer identity, installer scripts, dependencies, persisted data, and global/privileged scope are visible before consent; arbitrary scripts never run silently.
- **AT-18:** Scoop hold/unhold behaviour, update exclusion, uninstall boundaries, cleanup interaction, and failure recovery pass real Windows tests, with no universal rollback claim.

### Phase 5 — Later options

WSL support and developer environment setup are not delivery commitments of this specification. Each requires its own approved spec, threat model, capability matrix, consent model, recovery limits, and acceptance tests before implementation.

## 11. References

- [WinGet overview](https://learn.microsoft.com/en-us/windows/package-manager/winget/)
- [WinGet install command](https://learn.microsoft.com/en-us/windows/package-manager/winget/install)
- [WinGet upgrade command](https://learn.microsoft.com/en-us/windows/package-manager/winget/upgrade)
- [WinGet uninstall command](https://learn.microsoft.com/en-us/windows/package-manager/winget/uninstall)
- [WinGet source command and Microsoft Store source](https://learn.microsoft.com/en-us/windows/package-manager/winget/source)
- [Scoop repository](https://github.com/ScoopInstaller/Scoop)
- [Scoop command reference](https://github.com/ScoopInstaller/Scoop/wiki/Commands)
- Repository guidance: [AGENTS.md](../../AGENTS.md), [ROADMAP.md](../../ROADMAP.md), [architecture](../ARCHITECTURE.md), [design](../DESIGN.md), and [third-party audit](../THIRD_PARTY.md).
