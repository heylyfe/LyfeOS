# Upstream audit
Record exact URL, commit, license, redistribution obligations, notices, dependencies, security, maintenance, performance and fork/integrate/build rationale. Reject unclear provenance. Maintain SBOM and attribution. No proprietary Windows binaries or unlicensed assets.

## apps/archive (clean-room crate, 2026-12-20)
Clean-room safe-extraction library written for LyfeOS; no upstream code copied. Direct dependencies: `zip` 4.6.1 (MIT, https://github.com/zip-rs/zip), `tar` 0.4.47 (MIT OR Apache-2.0, https://github.com/alexcrichton/tar-rs), `flate2` 1.1.11 (MIT OR Apache-2.0, https://github.com/rust-lang/flate2-rs), `sevenz-rust` 0.6.1 (Apache-2.0, https://github.com/dyz1990/sevenz-rust), `sha2` 0.10.9 (MIT OR Apache-2.0, https://github.com/RustCrypto/hashes). Full per-crate licence audit of the resolved trees for linux and windows-msvc targets: [apps/archive/DEPENDENCIES.md](../apps/archive/DEPENDENCIES.md). No GPL/LGPL/AGPL code; all pure Rust. Rationale: roadmap P2 Archive requires safe extraction with traversal/symlink/bomb protection; reviewed candidates (7-Zip, ArchiveRclick) are C++/UI-integrated, so a small audited Rust library is the integration point.

## JARVIS prototype inventory

The clean-room JARVIS prototype imports no upstream application, inference, ASR or TTS code/assets. Its locked Rust dependency license metadata and provenance limits are recorded in [apps/jarvis/THIRD_PARTY.md](../apps/jarvis/THIRD_PARTY.md). That inventory is not a completed legal audit or generated SBOM; distribution requires notice and license review.

## App audits
- [Preview](../apps/preview/DEPENDENCIES.md): clean-room bounded text, Markdown, JSON, image, and archive-listing parsers; exact crate versions and checksums are pinned in `apps/preview/Cargo.lock`.
