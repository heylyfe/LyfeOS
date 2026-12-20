# Upstream audit
Record exact URL, commit, license, redistribution obligations, notices, dependencies, security, maintenance, performance and fork/integrate/build rationale. Reject unclear provenance. Maintain SBOM and attribution. No proprietary Windows binaries or unlicensed assets.

## Resource-engine-bench provenance and license review

The policy core is first-party code vendored exactly from commit `397c18bbd0ebf69e781a47e74d7462b5688676e0`; see `apps/resource-engine-bench/VENDORED-CORE.md` for the archive and diff procedure. It is not an external dependency and no new license is asserted for it or the bench crate. Both crates use `publish = false`; repository licensing remains an owner decision.

`Cargo.lock` is the exact package SBOM. The table below was generated from `cargo metadata --locked --format-version 1`. License fields and direct manifests were reviewed, not every line of transitive source. No copyleft license was present in the locked metadata. MIT, Apache-2.0, Unlicense, and Unicode-3.0 terms are permissive for this use. Upstream licenses and notices must be retained when redistributing the corresponding packages. Cargo downloads those packages and their notices rather than this repository vendoring them.

| Package | Locked version | Declared license | Upstream |
|---|---|---|---|
| itoa | 1.0.19 | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa |
| memchr | 2.8.4 | Unlicense OR MIT | https://github.com/BurntSushi/memchr |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | https://github.com/dtolnay/proc-macro2 |
| quote | 1.0.47 | MIT OR Apache-2.0 | https://github.com/dtolnay/quote |
| serde | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| syn | 2.0.119 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| syn | 3.0.10 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident |
| windows | 0.61.3 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-collections | 0.2.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-core | 0.61.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-future | 0.2.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-link | 0.1.3 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-numerics | 0.2.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-result | 0.3.4 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-strings | 0.4.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-threading | 0.1.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| zmij | 1.0.23 | MIT | https://github.com/dtolnay/zmij |

Direct dependencies were selected for JSON serialization and supported Windows APIs. Transitive packages are build/runtime implementation details recorded here for provenance; no performance or security claim is inferred from license metadata. `windows` is used only for the Windows target. `serde` and `serde_json` are used on all targets for JSONL and summaries.

## Resource-engine-bench CI actions

Manifests were reviewed at the recorded commits. This is a CI dependency and manifest review, not a claim of a line-by-line security audit. Both actions are CI-only integrations; no action source is vendored or redistributed, no fork is made, and no product performance claim is based on them. MIT license and notice obligations remain with any redistribution of the upstream action source.

| Action | Exact source and revision | License | Dependencies and security scope | Integration rationale |
|---|---|---|---|---|
| Checkout | https://github.com/actions/checkout commit `11d5960a326750d5838078e36cf38b85af677262` (`v4.4.0`, also `v4`) | MIT | Uses the GitHub runner and git. Workflow grants `contents: read` and sets `persist-credentials: false`; no SSH key or extra token is configured. | Checkout only the repository needed by the CI jobs. |
| Rust toolchain | https://github.com/dtolnay/rust-toolchain commit `e3de266d830a87de7ef0d2a8fd0427848d6e58f1` (`stable` branch at review) | MIT | Composite action invokes rustup and official Rust distribution endpoints. Rust is pinned to `1.100.1`; only requested components/targets are installed. Review covers the manifest and download path, not the entire rustup toolchain. | Reproducible Linux fixture/core tests, formatting, lint, and MSVC compile-checks. |
