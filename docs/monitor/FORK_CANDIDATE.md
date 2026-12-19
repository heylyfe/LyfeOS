# Monitor · Argus fork candidate

Evaluation for the P1 Monitor workstream on 2026-12-19. This is a prototype assessment, not product integration; the P1 gate and [issue 3](https://github.com/heylyfe/LyfeOS/issues/3) scope still apply. See [TRAY_INTEGRATION.md](TRAY_INTEGRATION.md) for the native tray inventory and [ARGUS_AUDIT.md](ARGUS_AUDIT.md) for licensing and launcher details.

## Direction

The owner corrected the earlier assumption: **one tray indicator**, whose hover or right-click shows a compact panel with temperatures plus CPU/GPU/RAM readings, while Argus keeps its exact graphs and layout. A fork is only for what native settings cannot do, and any fork must stay AGPL-compliant.

## Fork

- Upstream: [Ray-lea/Argus](https://github.com/Ray-lea/Argus) v0.9.1 at [`6344fdefdf31cf0af6459530de81d8d256bf0b7c`](https://github.com/Ray-lea/Argus/tree/6344fdefdf31cf0af6459530de81d8d256bf0b7c), AGPL-3.0-or-later.
- Local candidate: `D:\LyfeOS\private\Argus-fork`, branch `lyfeos/monitor-fork`, commits `3a8c9c5` and `a469cd8` (shallow clone). It is outside the LyfeOS repository and is not distributed.
- [MODIFICATIONS.md](D:/LyfeOS/private/Argus-fork/MODIFICATIONS.md) records the changes and date. `LICENSE`, third-party notices and upstream files are preserved. No Argus code was imported into LyfeOS.

## Implemented in the fork

1. **Exact sampling intervals** (compiled and unit-tested). Foreground, minimized and tray sampling offer exactly 1, 2, 3 or 5 seconds, defaulting to 2. `FOREGROUND_INTERVALS` and `DEFAULT_FOREGROUND_INTERVAL` join the background constants in `crates/argus-app/src/settings.rs`; `set_interval` validates against them; the Settings selector, onboarding and compact bar use the shared constants; legacy 0.5, 10 and 30-second values normalize to 2 seconds. Affected tests were updated, including the upstream test that used to reject 3000 ms.
2. **Tray panel sensors** (format-checked only). The single tray indicator's hover card and quick panel now show CPU temperature, the busiest GPU's temperature and its dedicated/shared GPU memory. They come from the existing snapshot (`cpu_temperature`, `GpuStats::temperature`, `dedicated_used`, `shared_used`) with no extra sensor or GPU polling. Panel height guess adjusted.

Not implemented: the `get_telemetry` MCP projection and gaming/idle profiles (both designed below).

## Validation

- `cargo check -p argus-app --lib` and `--tests`: pass. `cargo test -p argus-app --lib interval`: 1 passed. Rust 1.99.1 with `--ignore-rust-version` (upstream declares 1.100.0).
- The GPUI binary check was stopped by the disk guard: its C: registry downloads would exceed the 250 MB cap. `src-gpui` changes (tray UI, selector constants) are verified only by `rustfmt --check`; no tray rendering, DPI or accessibility test ran.
- The fork was never built as an application or run. The installed Argus was not modified or stopped; no elevation or OS changes were made.

## Disk and build status (updated 2026-12-19)

- The owner raised the incremental D: cap to 15 GB. Measured on 2026-12-19: the fork including `.git` and the SBOM is 67,282,147 bytes (64.2 MiB) and the cargo target is 1,221,738,649 bytes (1.165 GiB), about 1.29 GB together, safely within the cap.
- **The Cargo registry cannot move to D:.** D: is exFAT, and unpacking a crate there fails with `failed to set mtime ... The parameter is incorrect. (os error 87)`. Only C: is NTFS, so the registry stays on C: under the 250 MB incremental cap. This is an observed build constraint of this machine, not a documented limit of Cargo.
- **The GPUI UI cannot be compiled under that cap.** The aborted UI check already needed more than 164 MB beyond the 136 MB argus-app batch.
- The Cargo home (`C:\Users\Nathan\.cargo`, registry plus toolchain cache) is back at 927.7 MB versus 927.6 MB before the task; the registry alone measures 791.7 MB. A `cargo metadata` run had downloaded 875 MB into it; that batch was deleted and the Cargo home restored. Historical download volumes are not independently verifiable from the remaining files.

## Measured overhead

None for the fork, since it was not run. The installed Argus baseline in [TRAY_INTEGRATION.md](TRAY_INTEGRATION.md) (0.44% of one core and 37.4 MB working set for the UI) is the reference for a later fork benchmark.

## AGPL and dependencies

- On distribution: keep the licence, copyright and warranty notices; mark modifications and dates; provide Corresponding Source with binaries and build scripts; offer source to remote users when §13 applies; publish an SBOM. The fork stays AGPL-3.0-or-later and the launcher stays a separate program.
- Licence inventory of all 909 locked packages: every component has a nonempty licence field (some use legacy slash-separated syntax). Three are MPL-2.0 (`cbindgen`, `dwrote`, `option-ext`, file-level copyleft with notice obligations), one is dual `Apache-2.0 OR GPL-2.0-only` (`self_cell`), two are `MIT OR Apache-2.0 OR LGPL-2.1-or-later` (`r-efi`) and eight workspace packages are AGPL-3.0-or-later. The rest are permissive (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, CC0, 0BSD, Unlicense, NCSA, BSL-1.0, MIT-0, Apache-2.0 WITH LLVM-exception or combinations). Vendored GPUI declares Apache-2.0. The CycloneDX SBOM is committed in the fork as `sbom.cdx.json`; each chosen licence still needs a review before distribution.

## Telemetry API design (not implemented)

Prefer extending the existing opt-in MCP server with a narrowly permissioned `get_telemetry` tool: a `telemetry.rs` projection of the latest immutable sample (`version`, `sampled_at_ms`, `interval_ms`, CPU usage and °C, RAM usage, per-GPU usage/°C and dedicated/shared used and total bytes; `null` when unmeasured) plus tests with injected snapshots and clocks. Use a separate JSON pipe only for an independently permissioned, persistent consumer. Authentication: same-user named-pipe ACL, reject remote clients, random 256-bit session token in a user-ACL-restricted file, rotated on restart; rate-limit to one request per sampling interval, bound frames and connections, and never trigger sampling. Same-user malware can still read the token.

## GPU memory

`GpuStats` already carries `dedicated_used` and `shared_used` from resident segment statistics; the tray sensors display them from the same sample.

## Gaming and idle profiles (design only)

Manual presets, not automatic detection: each preset stores the three intervals and applies them through the existing sampler controls, defaults to today's values, and restores the previous values when disabled. No process-policy changes.

## Gaps

- Tray UI is uncompiled, with no screenshot, DPI or screen-reader check; the C: cap blocks the GPUI build.
- The fork is unbuilt as an app and unrun; overhead is unmeasured.
- `get_telemetry` and profiles are designs.
- The SBOM is generated but a per-licence distribution review is still needed.
- Upstream maintenance and rebasing are an ongoing cost; the native tray already covers most needs.

## Swarm

Orchestrator: SubQ Savant, `variant: max`. Workers: 3 × Codex / `gpt-6.3-astra` / `reasoningEffort: low`, all executed as `gpt-6.3-astra`: build feasibility, AGPL and telemetry design, tray implementation map.
