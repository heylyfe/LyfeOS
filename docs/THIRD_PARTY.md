# Upstream audit
Record exact URL, commit, license, redistribution obligations, notices, dependencies, security, maintenance, performance and fork/integrate/build rationale. Reject unclear provenance. Maintain SBOM and attribution. No proprietary Windows binaries or unlicensed assets.

## Resource-engine CI actions

Manifests were reviewed at the recorded commits. This is a CI dependency and manifest review, not a claim of a line-by-line security audit. Both actions are CI-only integrations; no action source is vendored or redistributed, no fork is made, and no product performance claim is based on them. MIT license and notice obligations remain with any redistribution of the upstream action source.

| Action | Exact source and revision | License | Dependencies and security scope | Integration rationale |
|---|---|---|---|---|
| Checkout | https://github.com/actions/checkout commit `11d5960a326750d5838078e36cf38b85af677262` (`v4.4.0`, also `v4`) | MIT | Uses the GitHub runner and git. Workflow grants `contents: read` and sets `persist-credentials: false`; no SSH key or extra token is configured. | Checkout only the repository needed by the two CI jobs. |
| Rust toolchain | https://github.com/dtolnay/rust-toolchain commit `e3de266d830a87de7ef0d2a8fd0427848d6e58f1` (`stable` branch at review) | MIT | Composite action invokes rustup and official Rust distribution endpoints. Rust is pinned to `1.100.1`; only the requested components/target are installed. Review covers the manifest and download path, not the entire rustup toolchain. | Reproducible Linux formatting/lint/tests and an MSVC target compile-check without adding a crate dependency. |

The crate's `Cargo.lock` contains only `resource-engine`; its third-party package SBOM is therefore empty. CI action versions are recorded here rather than tracked as floating tags in the workflow.
