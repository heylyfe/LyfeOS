# Upstream audit
Record exact URL, commit, license, redistribution obligations, notices, dependencies, security, maintenance, performance and fork/integrate/build rationale. Reject unclear provenance. Maintain SBOM and attribution. No proprietary Windows binaries or unlicensed assets.

## App audits
- [Preview design](preview/DESIGN.md) and [dependency audit](../apps/preview/DEPENDENCIES.md): clean-room bounded document/image parsers, isolated workers, hayro 0.10.0 PDF page rendering, and an optional eframe/egui 0.35 UI. Exact crate versions and checksums are pinned in `apps/preview/Cargo.lock`. MPL-2.0 obligations for `resvg`/`usvg`, hayro notices, UI font licenses, and the target-specific `self_cell` Apache-2.0 license-branch choice are recorded. PR #18 design-token provenance is in `apps/preview/UI_TOKENS.md`.
