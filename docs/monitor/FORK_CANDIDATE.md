# Monitor · Argus fork candidate

Evaluation for the P1 Monitor workstream on 2026-12-19. This is a prototype assessment, not product integration; the P1 gate and [issue 3](https://github.com/heylyfe/LyfeOS/issues/3) scope still apply. See [TRAY_INTEGRATION.md](TRAY_INTEGRATION.md) for the native tray inventory and [ARGUS_AUDIT.md](ARGUS_AUDIT.md) for licensing and launcher details.

## Direction

The owner corrected the earlier assumption: **one tray indicator**, whose hover or right-click shows a compact panel with temperatures plus CPU/GPU/RAM readings, while Argus keeps its exact graphs and layout. A fork is only for what native settings cannot do, and any fork must stay AGPL-compliant.

## Fork

- Upstream: [Ray-lea/Argus](https://github.com/Ray-lea/Argus) v0.9.1 at [`6344fdefdf31cf0af6459530de81d8d256bf0b7c`](https://github.com/Ray-lea/Argus/tree/6344fdefdf31cf0af6459530de81d8d256bf0b7c), AGPL-3.0-or-later.
- Local candidate: `D:\LyfeOS\private\Argus-fork`, branch `lyfeos/monitor-fork`, commits `3a8c9c5`, `a469cd8`, `f14b5d7`, `cdf4dad`, `44c373d`, `2151c6d`, `9b9e6b9` and `1187f34` (shallow clone). It is outside the LyfeOS repository and is not distributed.
- [MODIFICATIONS.md](D:/LyfeOS/private/Argus-fork/MODIFICATIONS.md) records the changes and date. `LICENSE`, third-party notices and upstream files are preserved. No Argus code was imported into LyfeOS.

## Implemented in the fork

1. **Exact sampling intervals** (compiled and unit-tested). Foreground, minimized and tray sampling offer exactly 1, 2, 3 or 5 seconds, defaulting to 2. `FOREGROUND_INTERVALS` and `DEFAULT_FOREGROUND_INTERVAL` join the background constants in `crates/argus-app/src/settings.rs`; `set_interval` validates against them; the Settings selector, onboarding and compact bar use the shared constants; legacy 0.5, 10 and 30-second values normalize to 2 seconds. Affected tests were updated, including the upstream test that used to reject 3000 ms.
2. **Tray panel sensors** (compiled and tray-tested). The single tray indicator's hover card and quick panel now show CPU temperature, the busiest GPU's temperature and its dedicated/shared GPU memory. They come from the existing snapshot (`cpu_temperature`, `GpuStats::temperature`, `dedicated_used`, `shared_used`) with no extra sensor or GPU polling. Panel height guess adjusted.
3. **Compact telemetry tool** (compiled and tested). `get_telemetry` returns a small read-only projection of the latest sample for local consumers such as the future JARVIS: CPU and memory usage, per-GPU usage, temperature and dedicated/shared memory, sample time and age. It keeps no history, lists no devices and triggers no sampling.
4. **Manual Gaming/Idle profiles** (`44c373d`, compiled and unit-tested). Reversible presets in `argus-app`: Gaming 5000 ms, Idle 2000 ms across foreground/minimized/tray, persisted through the existing settings store; disabling restores the original foreground interval and background preferences. No second poller: presets reuse the existing sampler controls.
5. **Opt-in automatic gaming detection** (`2151c6d`, compiled and unit-tested). Disabled by default (`autoGaming` setting). A pure-logic detector (`crates/argus-app/src/gaming.rs`) watches the existing samples only - no new polling or timers - and enters gaming cadence after 3 consecutive samples at or above 60% 3D GPU engine utilization, exiting after 6 consecutive samples below. Manual interval changes always suspend detection; clearing a manual profile re-arms it when enabled.
6. **Settings UI wiring** (`1187f34`, compiled). The Data settings page gains a Sampler profile selector (Off/Gaming/Idle) and an Automatic gaming detection toggle, routed through the existing settings queue (`FrontendAction` → `AppCommand` → `argus_app::commands`), with locale keys synchronized across all 14 locales (non-English catalogs use English fallback text). Startup applies the effective profile intervals and arms detection last, so initialization cannot suspend it; clearing a profile restores the saved foreground preference.
7. **Telemetry freshness/security and tray fallback tests** (`9b9e6b9`). New tests cover rounding boundaries, future and week-old timestamps, the exact JSON projection with and without GPUs, read-only schema with rejection of extra arguments, and tray sensor fallbacks (absent GPUs, unavailable temperatures, zero memory, busiest-GPU selection). Sensor formatting was extracted into a pure `tray_sensors` function for headless testing; no behavior change.

Not implemented: nothing from the agreed scope remains unimplemented. Physical-desktop verification (tray flyout rendering, DPI, screen reader) stays deferred under the headless-work policy, and automatic detection has no end-to-end run under real 3D load (unit-tested only; generating GPU load would interfere with the owner's desktop).

## Validation

- `cargo +1.100.0 check -p argus --bin argus`: pass; the actual GPUI UI compiles with all fork changes.
- `cargo +1.100.0 test -p argus --lib`: **615 passed, 0 failed** (18 ignored), including the tray tests and the new tray sensor fallback tests.
- `cargo +1.100.0 test -p argus-app --lib`: **199 passed, 1 failed** only in `tasks::command_line`, because the exFAT target cannot create a hard link; the same test passes on NTFS. Includes the detector hysteresis, settings persistence, manual-override suspension and telemetry privacy tests.
- Fresh optimized release built with `cargo +1.100.0 build --release -p argus --bin argus` after the `argus-service` helper binaries (9m23s): 60,213,248 bytes, SHA256 `716494E79D0E9E5B541925E2A90FED538C95E658F9823C06009AF8AF0D7D62EA`.
- Runtime smoke (hidden, non-elevated, isolated identifiers, self-terminating): all four interval configurations exited 0 with seeded intervals retained in the isolated `settings.json`; a run with `autoGaming: true` armed detection at startup cleanly, and a run with `autoGaming: true` plus an active Gaming override exercised the manual-wins path cleanly. Zero log errors, clean GPUI shutdown, no leftover processes, isolated config roots removed.
- Rust 1.100.0 was installed additively with a minimal profile (597 MB; the default toolchain is unchanged) because Rust 1.99.1 cannot compile vendored GPUI (`trim_prefix_suffix` is unstable there).
- The installed Argus was not modified, stopped or run; no elevation or OS changes.

## Disk and build status (updated 2026-12-19, final)

- Allowances for this run: 15 GB on D:, 5 GB incremental on C:. Final measured: cargo target 11.30 GiB, fork source about 75 MB, packages about 50 MB - about 11.5 GiB on D:, within the cap. On C: the cargo home is 1.7 GB including the registry and the additive Rust 1.100.0 toolchain, within the cap.
- The debug incremental compilation cache (2.5 GB, created by this run's own builds) was deleted mid-run to stay under the cap; it is fully regenerable. Pre-existing caches were not touched.
- **The Cargo registry cannot move to D:.** D: is exFAT, and unpacking a crate there fails with `failed to set mtime ... The parameter is incorrect. (os error 87)`. Only C: is NTFS, so the registry stays on C: under the owner's allowance. This is an observed build constraint of this machine, not a documented limit of Cargo.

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

The **current release build** (all fork commits through `1187f34`; `cargo +1.100.0 build --release -p argus --bin argus` after the `argus-service` helper binaries) is 60,213,248 bytes, SHA256 `716494E79D0E9E5B541925E2A90FED538C95E658F9823C06009AF8AF0D7D62EA`. Package `D:\LyfeOS\private\Argus-fork-package\argus-lyfeos-release.zip` (exe, MODIFICATIONS.md, sbom.cdx.json), 22,593,992 bytes, SHA256 `63DD54C9C04BF3B306939B3BED3ECC63EB47FEB6187DCBB854009343EE2EABD1`. Fresh hidden isolated runs (10 s warm-up discarded, 65 one-second samples; CPU averaged over the whole run including startup, so absolute values read higher than the earlier window-only method - the trend is comparable):

| Interval | CPU % of one core | WS avg | WS max | Private avg |
|---|---|---|---|---|
| 1 s | 4.13% | 93.8 MiB | 98.8 MiB | 60.3 MiB |
| 2 s | 3.72% | 89.6 MiB | 94.7 MiB | 60.3 MiB |
| 3 s | 2.79% | 93.7 MiB | 98.8 MiB | 60.0 MiB |
| 5 s | 2.60% | 89.6 MiB | 94.9 MiB | 60.0 MiB |

All runs exited 0 and retained their seeded `interval`/`minimizedInterval`/`trayInterval` in the isolated `settings.json`, proving config isolation from the installed Argus. Working set and private commit are flat across intervals - the earlier 1 s working-set anomaly did not reproduce.

**RAM investigation** (full report: [RAM_INVESTIGATION.md](RAM_INVESTIGATION.md)): repeated matched runs found private commit stable at about 60 MiB regardless of interval; working-set differences came from non-private residency (mapped/shared pages), and history retention measured about 0.1 MiB at 305 samples. No optimization candidate showed justified savings (all under 1 MiB at medium-to-high risk to graph fidelity or first-open latency), so **no RAM optimization was implemented** - changing risk-bearing code for unmeasurable gains was not justified by the evidence.

The matched-interval comparison against the installed original remains **blocked**: the owner forbade touching the installed Argus, so no original-binary measurement was made. No tray hover or VRAM rendering was visually verified: there is no noninterfering tray-flyout harness here, so it is deferred under the headless-work policy. DPI, accessibility and end-to-end automatic detection under real 3D load remain unverified for the same reason.

## AGPL and dependencies

- On distribution: keep the licence, copyright and warranty notices; mark modifications and dates; provide Corresponding Source with binaries and build scripts; offer source to remote users when §13 applies; publish an SBOM. The fork stays AGPL-3.0-or-later and the launcher stays a separate program.
- Licence inventory of all 909 locked packages: every component has a nonempty licence field (some use legacy slash-separated syntax). Three are MPL-2.0 (`cbindgen`, `dwrote`, `option-ext`, file-level copyleft with notice obligations), one is dual `Apache-2.0 OR GPL-2.0-only` (`self_cell`), two are `MIT OR Apache-2.0 OR LGPL-2.1-or-later` (`r-efi`) and eight workspace packages are AGPL-3.0-or-later. The rest are permissive (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, CC0, 0BSD, Unlicense, NCSA, BSL-1.0, MIT-0, Apache-2.0 WITH LLVM-exception or combinations). Vendored GPUI declares Apache-2.0. The CycloneDX SBOM is committed in the fork as `sbom.cdx.json`; each chosen licence still needs a review before distribution.

## Telemetry API

Implemented as `get_telemetry`, a new MCP tool: `Query::Telemetry` in `automation/protocol.rs`, a projection in `automation/answers.rs` (`now`, `sampledAt`, `sampleAgeSeconds`, CPU usage and package °C, memory used/total/percent, and per-GPU name, usage, °C, dedicated used/total and shared used), and its schema in `automation/tools.rs`. It reads the latest sample only and triggers no sampling; the existing opt-in same-user MCP pipe is the local authentication boundary. A separate authenticated JSON pipe (session token in a user-ACL file, rate limits, frame bounds) remains a design for a future independent consumer.

## GPU memory

`GpuStats` already carries `dedicated_used` and `shared_used` from resident segment statistics; the tray sensors display them from the same sample.

## Gaming and idle profiles (implemented)

Manual presets (`44c373d`): each preset stores the three intervals and applies them through the existing sampler controls, and disabling restores the previous values. Opt-in automatic detection (`2151c6d`): conservative hysteresis on the existing 3D engine samples (enter at 60% for 3 samples, exit after 6 below), manual controls always win, no duplicate polling. Both are wired into the Settings UI (`1187f34`) with persistence. No process-policy changes.

## Gaps

- No visual tray verification, screenshot, DPI or accessibility check: the tray flyout has no noninterfering automation harness here (headless-work policy).
- No matched benchmark against the installed original: the owner forbade touching it.
- Automatic gaming detection is unit-tested but has no end-to-end run under real 3D load (would interfere with the owner's desktop).
- RAM investigation completed ([RAM_INVESTIGATION.md](RAM_INVESTIGATION.md)): no reproducible overhead anomaly and no justified optimization; none implemented.
- The SBOM is generated but a per-licence distribution review is still needed.
- Upstream maintenance and rebasing are an ongoing cost; the native tray already covers most needs.

## Swarm

Earlier rounds: orchestrator SubQ Savant `variant: max` with 4 × Codex / `gpt-6.3-astra` / `reasoningEffort: low` workers (build feasibility, AGPL and telemetry design, tray implementation map, fork-diff review).

Final round (this document's latest updates): orchestrator Mistral Vibe (`mistral-5-0-flash`) through T3 Code, with 4 × Codex / `gpt-6.3-astra` / `reasoningEffort: low` workers, each verified via task status as executed model `gpt-6.3-astra` with `reasoningEffort: low`: (1) opt-in automatic gaming detection backend (`2151c6d`), (2) read-only RAM investigation with isolated benchmarks ([RAM_INVESTIGATION.md](RAM_INVESTIGATION.md)), (3) settings UI wiring (`1187f34`), (4) telemetry freshness/security and tray fallback tests (`9b9e6b9`). The orchestrator independently re-ran the test suites (199/1 exFAT-known and 615/0/18), reviewed every commit diff, built the release, ran the isolated benchmarks and smoke tests, and packaged the result.
