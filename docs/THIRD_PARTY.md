# Upstream audit
Record exact URL, commit, license, redistribution obligations, notices, dependencies, security, maintenance, performance and fork/integrate/build rationale. Reject unclear provenance. Maintain SBOM and attribution. No proprietary Windows binaries or unlicensed assets.

## App audits
- [Preview design](preview/DESIGN.md) and [dependency audit](../apps/preview/DEPENDENCIES.md): clean-room bounded document/image parsers and Linux isolated workers; exact crate versions and checksums are pinned in `apps/preview/Cargo.lock`. MPL-2.0 obligations for `resvg`/`usvg` are recorded; no PDF engine is bundled.
