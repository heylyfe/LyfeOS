# Monitor · Argus integration audit

P0 research for [issue 3](https://github.com/heylyfe/LyfeOS/issues/3), Monitor scope only. Reviewed on 2026-12-19. The launcher is an evaluation prototype for the P1 Monitor workstream in [ROADMAP.md](../../ROADMAP.md), not product integration; the P1 gate still applies.

**Keep Argus separate and unchanged.** The optional [PowerShell launcher](../../tools/monitor/Start-Monitor.ps1) checks a local executable and can open its existing UI on demand. It ships no Argus code, assets or binaries. It adds no service, polling, shell hooks, automatic discovery or startup entry.

## Using the launcher

Use a trusted folder on a fixed local drive and a non-elevated 64-bit PowerShell session on Windows. From the repository root, substitute the path to your existing [portable executable][install]. The first command only verifies the file. The second explicitly opens it.

```powershell
.\tools\monitor\Start-Monitor.ps1 -Path 'D:\Tools\Argus_0.9.1_x64.exe'
.\tools\monitor\Start-Monitor.ps1 -Path 'D:\Tools\Argus_0.9.1_x64.exe' -Launch
```

The x64 and ARM64 portable filenames and `Argus.exe` are accepted only when their bytes match a pinned [release checksum][sums]; an architecture-specific filename must match its own build, and the ARM64 build is refused on x64 Windows. An installed copy must also match. Setup files, unknown builds, UNC paths, mapped network drives, symbolic links and junctions are rejected. Upstream reports [no production Authenticode signature][signing] for this release. The pins check file integrity against the publisher's release metadata. They do not authenticate a publisher independently or protect an untrusted directory. Keep the executable in a trusted, access-controlled folder: the launcher cannot close the gap between the check and Windows resolving the path at launch, and Argus loads runtime files from its own directory. Review each new release before updating the pins.

To stop, choose **Exit Argus** from its tray menu. To retire this integration, stop invoking the script. It saves no preferences. Argus owns its settings, history and logs, shared across both editions.

## License and distribution

[Ray-lea/Argus](https://github.com/Ray-lea/Argus) · [v0.9.1][release] · [`6344fdefdf31cf0af6459530de81d8d256bf0b7c`][source]. The [manifest][manifest] and [English README][readme] specify **AGPL-3.0-or-later**. The [license file][license] supplies the version 3 terms. Copyright 2026 Argus contributors.

- This independent launcher starts a user-supplied program with no arguments, linking, embedding or data exchange. Running an unmodified copy is permitted under [AGPL §2][agpl]. Keep the programs independent and review any tighter coupling under §5.
- Before distributing even an unchanged executable, preserve the license, copyright, warranty and [third-party notices][notices]. Meet §§4–6, including providing matching Corresponding Source and build scripts through an allowed mechanism. For downloads under §6(d), offer equivalent source access at no extra charge alongside the binary. Generate and retain a release-specific SBOM and check component terms.
- For a distributed derivative, document changes and dates, retain required notices and license the covered work under the AGPL. Under §13 a modified network-interactive version must prominently offer remote users its Corresponding Source at no charge. Bundling, forking and linking require a new review.

## Windows behavior and limits

- **Launch.** [Normal startup][host] uses the app's own single-instance behavior. A saved [administrator grant][admin] can relaunch Argus elevated. Starting is refused from an elevated host; verification alone still works. Launch is conservatively declined if either current or legacy [privileged directory][layout] exists, even if unused, and the folders are checked again after confirmation. It leaves all settings alone. Keep administrator startup, the privileged service, PawnIO, Task Manager replacement and sign-in startup disabled for this use. The full UI includes process controls.
- **Other interfaces.** Upstream documents [read-only MCP][mcp] through `argus.exe --mcp` over stdio to a running instance with AI access enabled. It can expose process paths, titles and history. Leave it off. The launcher uses no private flags, pipes, registry entries or settings files.
- **Background behavior.** [History][data] defaults to 30 days and a 2 GB limit. Sampling defaults to 1 second in the foreground and 5 seconds when minimized. [Closing to tray][tray] normally keeps sampling, history and rules active. Upstream [reports][privacy] local data storage, no usage telemetry or automatic crash reports, and default online update checks even for portable copies. Requests may reach mirrors and proxies.
- **Accuracy.** [Process disk counters][metrics] exclude cached reads and can count writes before physical flush. [Per-process network rates][network] depend on ETW permissions and available sessions. Some readings can be unavailable without [privileged collection][permissions]. Treat missing data as unknown.

## Dependency review and validation

The native Windows 10 22H2+ x64/ARM64 build requires DirectX 11. [Rust dependencies][deps] include GPUI Kit 0.12.0, vendored GPUI 0.3.15 (Apache-2.0), windows-rs 0.101.0 and reqwest 0.13.5 (MIT or Apache-2.0), Tokio 1.54.1 and minisign-verify 0.3.2 (MIT). The [lockfile][lock] has 909 package entries across targets. Generated notices enumerate 458 Rust components. Upstream [tracks unmaintained dependencies][security], including instant and paste. Recheck target-specific advisories before any packaging. The launcher itself uses only PowerShell and .NET.

The stable release was published on 2026-12-17. [Upstream main](https://github.com/Ray-lea/Argus/compare/v0.9.1...79a9a987dcbcb07d15c9890ab961524fd6d1cc34) was already 19 commits ahead at review time. Keep the release pin independent of that moving branch. GitHub listed no published [repository advisories](https://github.com/Ray-lea/Argus/security/advisories) at review time.

`git ls-remote` resolved the annotated release tag. Both portable pins matched the GitHub release metadata and checksum file. No upstream executable was downloaded or run. Run the offline tests from the repository root.

```powershell
powershell.exe -NoProfile -NonInteractive -File .\tools\monitor\Test-Monitor.ps1
pwsh.exe -NoProfile -NonInteractive -File .\tools\monitor\Test-Monitor.ps1
```

Both passed on Windows PowerShell 5.1 and PowerShell 7.7.1. They cover path rejection, setup rejection, real hash mismatch, simulated matching hashes, architecture pairing, junction and non-fixed-drive rejection where the environment supports them, exact privileged-folder probes, elevated-host handling when already elevated, dry runs and exclusive file access after verification. No independent binary reproducibility, dependency scan or performance baseline was established. Before wider use, test real startup, repeated activation, keyboard and screen reader navigation, tray exit, disk and network readings under known workloads, cold/warm latency and idle, minimized and gaming CPU/GPU/RAM impact on target hardware.

[release]: https://github.com/Ray-lea/Argus/releases/tag/v0.9.1
[source]: https://github.com/Ray-lea/Argus/tree/6344fdefdf31cf0af6459530de81d8d256bf0b7c
[manifest]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/Cargo.toml#L6-L15
[license]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/LICENSE
[readme]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/readme/README.en.md#L238-L240
[agpl]: https://opensource.org/license/agpl-3.0
[notices]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/THIRD-PARTY-NOTICES.txt
[install]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/start/install.md
[permissions]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/settings/permissions.md
[mcp]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/settings/ai-access.md
[host]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/src-gpui/src/lib.rs#L196-L232
[admin]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/src-gpui/src/admin.rs#L12-L44
[layout]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/crates/argus-service/src/layout.rs#L1-L10
[privacy]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/PRIVACY.md#english
[tray]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/resident-mode.md
[data]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/settings/data.md
[metrics]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/guide/metrics.md
[network]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/architecture/core/process.md#L286-L310
[deps]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/src-gpui/Cargo.toml
[lock]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/Cargo.lock
[security]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/docs-en/development/security.md
[signing]: https://github.com/Ray-lea/Argus/blob/6344fdefdf31cf0af6459530de81d8d256bf0b7c/readme/README.en.md#code-signing-policy
[sums]: https://github.com/Ray-lea/Argus/releases/download/v0.9.1/SHA256SUMS.txt
