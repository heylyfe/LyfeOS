# Monitor · Argus fork candidate

Evaluation for the P1 Monitor workstream on 2026-12-19. This is a prototype assessment, not product integration; the P1 gate and [issue 3](https://github.com/heylyfe/LyfeOS/issues/3) scope still apply. See [TRAY_INTEGRATION.md](TRAY_INTEGRATION.md) for the native tray inventory and [ARGUS_AUDIT.md](ARGUS_AUDIT.md) for licensing and launcher details.

## Direction

The owner corrected the earlier assumption: **one tray indicator**, whose hover or right-click shows a compact panel with temperatures plus CPU/GPU/RAM readings, while Argus keeps its exact graphs and layout. A fork is only for what native settings cannot do, and any fork must stay AGPL-compliant.

## Fork

- Upstream: [Ray-lea/Argus](https://github.com/Ray-lea/Argus) v0.9.1 at [`6344fdefdf31cf0af6459530de81d8d256bf0b7c`](https://github.com/Ray-lea/Argus/tree/6344fdefdf31cf0af6459530de81d8d256bf0b7c), AGPL-3.0-or-later.
- Local candidate: `D:\LyfeOS\private\Argus-fork`, branch `lyfeos/monitor-fork`, commits `3a8c9c5`, `a469cd8`, `f14b5d7` and `cdf4dad` (shallow clone). It is outside the LyfeOS repository and is not distributed.
- [MODIFICATIONS.md](D:/LyfeOS/private/Argus-fork/MODIFICATIONS.md) records the changes and date. `LICENSE`, third-party notices and upstream files are preserved. No Argus code was imported into LyfeOS.

## Implemented in the fork

1. **Exact sampling intervals** (compiled and unit-tested). Foreground, minimized and tray sampling offer exactly 1, 2, 3 or 5 seconds, defaulting to 2. `FOREGROUND_INTERVALS` and `DEFAULT_FOREGROUND_INTERVAL` join the background constants in `crates/argus-app/src/settings.rs`; `set_interval` validates against them; the Settings selector, onboarding and compact bar use the shared constants; legacy 0.5, 10 and 30-second values normalize to 2 seconds. Affected tests were updated, including the upstream test that used to reject 3000 ms.
2. **Tray panel sensors** (compiled and tray-tested). The single tray indicator's hover card and quick panel now show CPU temperature, the busiest GPU's temperature and its dedicated/shared GPU memory. They come from the existing snapshot (`cpu_temperature`, `GpuStats::temperature`, `dedicated_used`, `shared_used`) with no extra sensor or GPU polling. Panel height guess adjusted.
3. **Compact telemetry tool** (compiled and tested). `get_telemetry` returns a small read-only projection of the latest sample for local consumers such as the future JARVIS: CPU and memory usage, per-GPU usage, temperature and dedicated/shared memory, sample time and age. It keeps no history, lists no devices and triggers no sampling.

Not implemented: gaming/idle profiles (designed below).

## Validation

- `cargo +1.100.0 check -p argus --bin argus`: pass after 6m07s; the actual GPUI UI compiles with the tray changes.
- `cargo +1.100.0 test -p argus --lib`: 613 passed, 0 failed (18 ignored), including all 55 tray tests (tray icon, identity, anchor, runner and taskbar).
- `cargo +1.100.0 test -p argus-app --lib`: 189 passed, 1 failed only in `tasks::command_line`, because the exFAT target cannot create a hard link; the same test passes on NTFS (1 passed when run from C:). `automation` includes the tool schema, default-answer and telemetry refusal tests.
- Rust 1.100.0 was installed additively with a minimal profile (597 MB; the default toolchain is unchanged) because Rust 1.99.1 cannot compile vendored GPUI (`trim_prefix_suffix` is unstable there).
- The fork was not run as a tray application: the installed Argus is running, holds single-instance and must not be stopped. No rendering, DPI, screen-reader or fork overhead measurement was made.
- The installed Argus was not modified or stopped; no elevation or OS changes.

## Disk and build status (updated 2026-12-19)

- Allowances for this run: 15 GB incremental on D:, 5 GB on C:. Measured: the fork including `.git` and the SBOM is about 67 MB and the cargo target is 5882 MB, about 5.95 GB on D:. On C: the cargo registry grew by 445 MB and the Rust 1.100.0 toolchain takes 597 MB, about 1.04 GB. Both are within their caps.
- **The Cargo registry cannot move to D:.** D: is exFAT, and unpacking a crate there fails with `failed to set mtime ... The parameter is incorrect. (os error 87)`. Only C: is NTFS, so the registry stays on C: under the owner's allowance. This is an observed build constraint of this machine, not a documented limit of Cargo.
- A `cargo metadata` run earlier downloaded 875 MB into the C: registry; that batch was deleted and the Cargo home restored to its pre-run size. Historical download volumes are not independently verifiable from the remaining files.

## Measured overhead

None for the fork, since it was not run. The installed Argus baseline in [TRAY_INTEGRATION.md](TRAY_INTEGRATION.md) (0.44% of one core and 37.4 MB working set for the UI) is the reference for a later fork benchmark.

## AGPL and dependencies

- On distribution: keep the licence, copyright and warranty notices; mark modifications and dates; provide Corresponding Source with binaries and build scripts; offer source to remote users when §13 applies; publish an SBOM. The fork stays AGPL-3.0-or-later and the launcher stays a separate program.
- Licence inventory of all 909 locked packages: every component has a nonempty licence field (some use legacy slash-separated syntax). Three are MPL-2.0 (`cbindgen`, `dwrote`, `option-ext`, file-level copyleft with notice obligations), one is dual `Apache-2.0 OR GPL-2.0-only` (`self_cell`), two are `MIT OR Apache-2.0 OR LGPL-2.1-or-later` (`r-efi`) and eight workspace packages are AGPL-3.0-or-later. The rest are permissive (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, CC0, 0BSD, Unlicense, NCSA, BSL-1.0, MIT-0, Apache-2.0 WITH LLVM-exception or combinations). Vendored GPUI declares Apache-2.0. The CycloneDX SBOM is committed in the fork as `sbom.cdx.json`; each chosen licence still needs a review before distribution.

## Telemetry API

Implemented as `get_telemetry`, a new MCP tool: `Query::Telemetry` in `automation/protocol.rs`, a projection in `automation/answers.rs` (`now`, `sampledAt`, `sampleAgeSeconds`, CPU usage and package °C, memory used/total/percent, and per-GPU name, usage, °C, dedicated used/total and shared used), and its schema in `automation/tools.rs`. It reads the latest sample only and triggers no sampling; the existing opt-in same-user MCP pipe is the local authentication boundary. A separate authenticated JSON pipe (session token in a user-ACL file, rate limits, frame bounds) remains a design for a future independent consumer.

## GPU memory

`GpuStats` already carries `dedicated_used` and `shared_used` from resident segment statistics; the tray sensors display them from the same sample.

## Gaming and idle profiles (design only)

Manual presets, not automatic detection: each preset stores the three intervals and applies them through the existing sampler controls, defaults to today's values, and restores the previous values when disabled. No process-policy changes.

## Gaps

- No runtime tray verification or screenshot: the installed Argus holds single-instance and must not be stopped.
- The fork is not benchmarked; overhead is unmeasured.
- Gaming/idle profiles are a design, not implemented.
- The SBOM is generated but a per-licence distribution review is still needed.
- Upstream maintenance and rebasing are an ongoing cost; the native tray already covers most needs.

## Swarm

Orchestrator: SubQ Savant, `variant: max`. Workers: 4 × Codex / `gpt-6.3-astra` / `reasoningEffort: low`, all executed as `gpt-6.3-astra`: build feasibility, AGPL and telemetry design, tray implementation map, and a fork-diff review whose findings (legacy interval normalization, sampler default, modification notice, telemetry tests) were fixed.
