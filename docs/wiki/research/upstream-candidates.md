# Upstream candidates

Status: research only. Nothing here is approved for import, fork or installation. The owner-written source is [docs/RUST_CANDIDATES.md](../../RUST_CANDIDATES.md), which says it was checked 2026-12-18. Read that file for the full table. Do not copy its contents here.

- [verified] RUST_CANDIDATES.md says candidate feature lists are author claims, not independent benchmarks.
- [verified] Its immediate decisions: check RustyFiles' built-in disk treemap before building custom storage views; decide Rust versus native by benchmarks, not video claims; AGPL and GPL candidates need an architectural and licensing review before mixing into the monorepo.
- [verified] Security guidance: do not follow unofficial mirrors, disable Defender, or run unreviewed setup scripts.
- [verified] Each candidate report must record the upstream URL and commit, SPDX licence evidence, a dependency audit, the Windows fit, a performance baseline, and a recommendation (fork, integrate a library, clean-room build or skip). docs/RUST_CANDIDATES.md and docs/THIRD_PARTY.md both say this.
- [verified] Flux Launcher is PolyForm Noncommercial 1.0.0, not open source. Do not copy its code (`apps/search/THIRD_PARTY.md` on `vibe/main`).
- [open] Licence of Clipjar, EcoPaste, Sonora, eDirStat, kadr, speedmeter and PSNET is marked "verify" in RUST_CANDIDATES.md. No licence record for them was found in the Markdown files on `vibe/main` at b9d5e7a.
- [verified] Argus is AGPL-3.0-or-later. `docs/monitor/ARGUS_AUDIT.md` on `feature/monitor-argus-launcher` reviews its obligations: launching an unmodified copy as a separate program is fine, while bundling, forking for distribution or linking needs a new review. No Argus code is in the repo.
- [open] Whether Argus code may ever be brought into the monorepo. The owner decides; licensing questions are parked for now.
- [owner] GPL code stays out of the main binary and runs only in separate worker processes (ROADMAP.md on `vibe/main`).
