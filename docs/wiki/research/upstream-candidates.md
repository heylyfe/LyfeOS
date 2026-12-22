# Upstream candidates

Status: research only. Nothing here is approved for import, fork or installation. The owner-written source is [docs/RUST_CANDIDATES.md](../../RUST_CANDIDATES.md), which says it was checked 2026-12-18. Read that file for the full table. Do not copy its contents here.

- [verified] RUST_CANDIDATES.md says candidate feature lists are author claims, not independent benchmarks.
- [verified] Its immediate decisions: check RustyFiles' built-in disk treemap before building custom storage views; decide Rust versus native by benchmarks, not video claims; AGPL and GPL candidates need an architectural and licensing review before mixing into the monorepo.
- [verified] Security guidance: do not follow unofficial mirrors, disable Defender, or run unreviewed setup scripts.
- [verified] Each candidate report must record the upstream URL and commit, SPDX licence evidence, a dependency audit, the Windows fit, a performance baseline, and a recommendation (fork, integrate a library, clean-room build or skip). docs/RUST_CANDIDATES.md and docs/THIRD_PARTY.md both say this.
- [open] Licence of Flux Launcher, Clipjar, EcoPaste, Sonora, eDirStat, kadr, speedmeter and PSNET is marked "verify" in RUST_CANDIDATES.md. None has been checked yet.
- [open] Whether Argus (AGPL-3.0-or-later) can be used at all in the monorepo. ROADMAP.md says to preserve AGPL obligations, but no licensing review is recorded.
