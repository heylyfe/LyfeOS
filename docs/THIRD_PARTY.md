# Upstream audit

Record exact URL, commit, license, redistribution obligations, notices, dependencies, security, maintenance, performance and fork/integrate/build rationale. Reject unclear provenance. Maintain SBOM and attribution. No proprietary Windows binaries or unlicensed assets.

## Automation prototype direct dependencies

Package metadata and `.cargo_vcs_info.json` were inspected from the exact crates used by the build. Existing direct dependencies use `MIT OR Apache-2.0`; `ed25519-dalek 2.2.0` uses `BSD-3-Clause`. Distributions must retain the applicable copyright and license notices. Exact direct versions are pinned in `apps/automation/Cargo.toml`, and all transitive versions and checksums are recorded in `apps/automation/Cargo.lock` as the prototype SBOM. No upstream source was copied into this repository and no binaries are committed.

| Crate | Exact source revision | Use and audit notes |
|---|---|---|
| `serde 1.0.210` | [serde-rs/serde `89c4b02bf32ceae5b17d89f93a452ccc195ca038`](https://github.com/serde-rs/serde/tree/89c4b02bf32ceae5b17d89f93a452ccc195ca038/serde) | Typed worker/plan serialization. Derive macros are build-time only. Package includes MIT and Apache license texts. |
| `serde_json 1.0.128` | [serde-rs/json `d96b1d9b643b49a0bb92a8cf280daf6aa08f37cc`](https://github.com/serde-rs/json/tree/d96b1d9b643b49a0bb92a8cf280daf6aa08f37cc) | Local stdin/stdout worker JSON and canonical permission encoding. Messages are capped at 64 KiB; no network use. Package includes MIT and Apache license texts. |
| `sha2 0.10.8` | [RustCrypto/hashes `28a7b0da94a581e71e85d264836e1c3f8343338e`](https://github.com/RustCrypto/hashes/tree/28a7b0da94a581e71e85d264836e1c3f8343338e/sha2) | SHA-256 identity receipts, backup previews, and read-only undo verification. Package includes MIT and Apache license texts. |
| `ed25519-dalek 2.2.0` | [dalek-cryptography/curve25519-dalek `8016d6d9b9cdbaa681f24147e0b9377cc8cef934`](https://github.com/dalek-cryptography/curve25519-dalek/tree/8016d6d9b9cdbaa681f24147e0b9377cc8cef934/ed25519-dalek) | Optional recipe signing and strict verification; Rust 1.81 minimum. Uses only `std` and `zeroize`; default features and the `fast` precomputed-table path are disabled. [BSD-3-Clause license](https://github.com/dalek-cryptography/curve25519-dalek/blob/8016d6d9b9cdbaa681f24147e0b9377cc8cef934/ed25519-dalek/LICENSE); retain its copyright, conditions, and disclaimer. This is not MIT/Apache-2.0. |
| `libc 0.2.161` | [rust-lang/libc `63b4a641b774f451d4faa2e1b8d3ec0fe7e03c44`](https://github.com/rust-lang/libc/tree/63b4a641b774f451d4faa2e1b8d3ec0fe7e03c44) | Linux only; used for `kill(-pgid, SIGKILL)` and `ESRCH`. Package includes MIT and Apache license texts. |
| `windows-sys 0.59.0` | [microsoft/windows-rs `308e08ec259027ebbef11b8ef838923626bf821e`](https://github.com/microsoft/windows-rs/tree/308e08ec259027ebbef11b8ef838923626bf821e/crates/libs/sys) | Windows only; Job Object, process, and `ShellExecuteW` declarations. No Windows binary is redistributed by this repository. License expression verified from package metadata; retain upstream notices in distributions. |
| `static_assertions 1.1.0` | [nvzqz/static-assertions-rs `18bc65a094d890fe1faa5d3ccb70f12b89eabf56`](https://github.com/nvzqz/static-assertions-rs/tree/18bc65a094d890fe1faa5d3ccb70f12b89eabf56) | Development only; proves the JARVIS adapter lacks execution, approval, and reset traits. Package includes MIT and Apache license texts. |

This is a prototype dependency inventory, not a distribution approval or a claim of independent security, maintenance, or performance benchmarking. Transitive crates still require license/security review before packaging. No performance claims are made.

## Referenced LyfeOS crates on `vibe/main`

These were read-only design references at commit [`e7243f01a22d0dc608c343fc3d1405d92f114547`](https://github.com/heylyfe/LyfeOS/tree/e7243f01a22d0dc608c343fc3d1405d92f114547). That branch was not merged, checked out, or copied into this PR. Automation has no path dependency on any of these crates.

| Reference | Version and upstream URL | Licence status and use limit |
|---|---|---|
| `updater-core`, `apps/updater/src/manifest.rs` | 0.1.0; [source at the reference commit](https://github.com/heylyfe/LyfeOS/tree/e7243f01a22d0dc608c343fc3d1405d92f114547/apps/updater) | No licence metadata or Updater licence file was present in the referenced snapshot. No code was copied or redistributed; only the general canonical-JSON/`verify_strict` design pattern was reused. All rights remain with their owners. |
| `settings`, `apps/settings/src/schema.rs` | 0.1.0; [source](https://github.com/heylyfe/LyfeOS/tree/e7243f01a22d0dc608c343fc3d1405d92f114547/apps/settings) and [MIT licence](https://github.com/heylyfe/LyfeOS/blob/e7243f01a22d0dc608c343fc3d1405d92f114547/apps/settings/LICENSE), copyright LyfeOS contributors | Informed the typed settings-menu fields and validated default-off model. No code or direct dependency was taken; any future copied code or distribution must retain the MIT notice. |
| `resource-engine`, `apps/resource-engine/src/sensor.rs` and `policy.rs` | 0.1.0; [source at the reference commit](https://github.com/heylyfe/LyfeOS/tree/e7243f01a22d0dc608c343fc3d1405d92f114547/apps/resource-engine) | No licence metadata or licence file was present in the referenced snapshot. No code was copied; only the trait/adapter boundary was used as a design reference. Its documentation disclaims physical Windows sensor, game, and anti-cheat validation. |
| `resource-engine-jarvis`, `apps/resource-engine-jarvis/src/adapter.rs` | 0.1.0; [source at the reference commit](https://github.com/heylyfe/LyfeOS/tree/e7243f01a22d0dc608c343fc3d1405d92f114547/apps/resource-engine-jarvis) | No licence metadata or licence file was present in the referenced snapshot. No code was copied; the reference reinforces keeping JARVIS behind a narrower adapter rather than granting host powers. |

Unclear licence status is a blocker for copying or distributing those reference crates, not a claim that their ideas cannot be discussed. The new Automation types and tests were written independently for this PR.

## Automation CI action

| Action | Exact source revision | Use and licence |
|---|---|---|
| `actions/checkout` | [`11bd71901bbe5b1630ceea73d27597364c9af683` (v4.2.2)](https://github.com/actions/checkout/tree/11bd71901bbe5b1630ceea73d27597364c9af683) | Reads the pull-request branch for Linux and Windows jobs. [MIT License](https://github.com/actions/checkout/blob/11bd71901bbe5b1630ceea73d27597364c9af683/LICENSE), copyright GitHub, Inc. and contributors; retain the notice in redistributions. |
