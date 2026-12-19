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

Not implemented: conservative automatic profile detection (manual Gaming/Idle profiles are now implemented in `argus-app` with reversible persistence and unit tests).

## Validation

- `cargo +1.100.0 check -p argus --bin argus`: pass after 6m07s; the actual GPUI UI compiles with the tray changes.
- `cargo +1.100.0 test -p argus --lib`: 613 passed, 0 failed (18 ignored), including all 55 tray tests (tray icon, identity, anchor, runner and taskbar).
- `cargo +1.100.0 test -p argus-app --lib`: 189 passed, 1 failed only in `tasks::command_line`, because the exFAT target cannot create a hard link; the same test passes on NTFS (1 passed when run from C:). `automation` includes the tool schema, default-answer and telemetry refusal tests.
- The runnable fork executable was built and exercised in an isolated, non-elevated session; see Measured overhead.
- Rust 1.100.0 was installed additively with a minimal profile (597 MB; the default toolchain is unchanged) because Rust 1.99.1 cannot compile vendored GPUI (`trim_prefix_suffix` is unstable there).
- The fork was not run as a tray application: the installed Argus is running, holds single-instance and must not be stopped. No rendering, DPI, screen-reader or fork overhead measurement was made.
- The installed Argus was not modified or stopped; no elevation or OS changes.

## Disk and build status (updated 2026-12-19)

- Allowances for this run: 15 GB incremental on D:, 5 GB on C:. Measured: the fork source is about 67 MB, the cargo target is 6.53 GB and the package is 26.4 MB, about 6.6 GB on D:. On C: the cargo home grew by about 777 MB and the Rust 1.100.0 toolchain takes 597 MB, about 1.37 GB. Both are within their caps.
- **The Cargo registry cannot move to D:.** D: is exFAT, and unpacking a crate there fails with `failed to set mtime ... The parameter is incorrect. (os error 87)`. Only C: is NTFS, so the registry stays on C: under the owner's allowance. This is an observed build constraint of this machine, not a documented limit of Cargo.
- A `cargo metadata` run earlier downloaded 875 MB into the C: registry; that batch was deleted and the Cargo home restored to its pre-run size. Historical download volumes are not independently verifiable from the remaining files.

## Measured overhead (debug build, isolated candidate)

Built with `cargo +1.100.0 build -p argus --bin argus` (debug, `debug=0`, no incremental). Executable: `D:\LyfeOS\private\argus-target\debug\argus.exe`, 84,953,600 bytes, SHA256 `33C8EA3A7BC6450B378EA2E29269A183C8E0FCB16673F0AC834C1EA4A8C29FD9`. Package: `D:\LyfeOS\private\Argus-fork-package\argus-lyfeos-debug.zip`, 26.4 MB, SHA256 `FFC7C34F8B3E3EFE78867A52C9218AC961A66A6FC90852D3121A539F49693A3D`.

It ran hidden and non-elevated (token checked) with `--identifier dev.argus.taskmanager.lyfeos.test --hidden --stop-after 75`, seeded with each interval. Ten seconds of warm-up, then 60 one-second samples:

| Interval | CPU s | % of one core | WS avg | WS max |
|---|---|---|---|---|
| 1 s | 1.02 | 1.69% | 135.1 MB | 136.1 MB |
| 2 s | 0.53 | 0.89% | 106.2 MB | 107.8 MB |
| 3 s | 0.52 | 0.86% | 105.5 MB | 107.6 MB |
| 5 s | 0.20 | 0.34% | 107.0 MB | 107.8 MB |

These are debug-build numbers on an uncontrolled idle desktop, not release figures; they show sampling cost falling as the interval grows. The 1 s working set includes start-up cache. Seeded `interval`, `minimizedInterval` and `trayInterval` of 1000/2000/3000/5000 were retained in the isolated `settings.json` after each run (3000 is no longer normalized), and history and logs were written only under the isolated identifier, proving config isolation from the installed Argus.

The **release build** (`cargo +1.100.0 build -p argus --bin argus --release` after the `argus-service` helper binaries) is 60,093,440 bytes, SHA256 `2BFFAB271A93223C7C541C7E6A11877DB3C0D2927B730BACC759C0342EE9E87A`. Package `D:\LyfeOS\private\Argus-fork-package\argus-lyfeos-release.zip`, 21.9 MB, SHA256 `B0F1B798C4C157AE4ED68287FAAA909481B6943FB64027F4D1C2747B1C9A2E2C`. The same hidden isolated runs gave:

| Interval | CPU s | % of one core | WS avg | WS max |
|---|---|---|---|---|
| 1 s | 1.14 | 1.90% | 137.5 MB | 142.8 MB |
| 2 s | 0.52 | 0.86% | 93.7 MB | 98.4 MB |
| 3 s | 0.47 | 0.78% | 94.4 MB | 98.8 MB |
| 5 s | 0.38 | 0.62% | 94.6 MB | 99.7 MB |

The matched-interval comparison against the installed original is **blocked**: it would need changes to the installed Argus settings and stopping its privileged UI, which requires explicit owner permission. No tray hover or VRAM rendering was visually verified: there is no noninterfering tray-flyout harness here, so it is deferred under the headless-work policy. DPI, accessibility and gaming/idle profiles remain unverified or unimplemented.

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

- No visual tray verification, screenshot, DPI or accessibility check: the tray flyout has no automation harness here.
- Only a debug build was benchmarked; release overhead is unmeasured.
- Manual Gaming/Idle profiles are implemented (`argus-app`, commit `44c373d`) with reversible persistence; conservative automatic detection and UI wiring are deferred.
- The SBOM is generated but a per-licence distribution review is still needed.
- Upstream maintenance and rebasing are an ongoing cost; the native tray already covers most needs.

## Swarm

Orchestrator: SubQ Savant, `variant: max`. Workers: 4 × Codex / `gpt-6.3-astra` / `reasoningEffort: low`, all executed as `gpt-6.3-astra`: build feasibility, AGPL and telemetry design, tray implementation map, and a fork-diff review whose findings (legacy interval normalization, sampler default, modification notice, telemetry tests) were fixed.
