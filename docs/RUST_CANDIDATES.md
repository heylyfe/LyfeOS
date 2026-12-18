# Rust-first upstream shortlist (research, not approved imports)
Checked 2026-12-18. Links to public GitHub source. **Rust is not automatically faster**: measure CPU, RAM, cold/warm startup, UI responsiveness and file integrity against native alternatives on the same Windows machine. Candidate feature lists are author claims, not independent benchmarks. Verify source provenance, current commits, license files, build reproducibility, dependencies, updater, telemetry, AV warnings, Windows integration and accessibility before adoption. Do not copy code until audit passes.

## Recommended order of investigation
| Workstream | Candidates | Licence observed | Agent action |
|---|---|---|---|
| Explorer + Storage | [RustyFiles](https://github.com/gelenmedya/rustyfiles), [Arke](https://github.com/Koimsurai/Arke), [Bytewhiffer](https://github.com/cnhy-nero-diskard/bytewhiffer), [eDirStat](https://github.com/xangelix/edirstat) | RustyFiles MIT; Arke AGPL-3.0; Bytewhiffer MIT; eDirStat verify | Compare actual RustyFiles built-in disk treemap FIRST to avoid implementing a duplicate; if missing functionality, evaluate isolated storage engine. No WizTree executable reuse. |
| Monitor | [Argus](https://github.com/Ray-lea/Argus), [Ferrotop](https://github.com/Freeflite/Ferrotop), [TMOP](https://github.com/tekikaito/tmop) | Argus AGPL-3.0-or-later; others verify | Compare process accuracy, per-process disk/network metrics, privilege model and poll overhead. Prefer read-only default. |
| Search | [Flux Launcher](https://github.com/m1nuzz/flux-launcher), [Anything](https://github.com/PierrunoYT/Anything) | Flux verify; Anything GPL-3.0-or-later | Compare Everything IPC vs custom indexing. Note Anything reports ~1.6 GB RAM for 13M entries; user PC has 16GB RAM. |
| Clipboard | [Clipjar](https://github.com/Startrek666/Clipjar), [EcoPaste](https://github.com/kloewer/ecopaste) | verify | Test sensitive clipboard exclusions, memory and local-only storage; no passwords retained. |
| Audio | [decibar](https://github.com/shadesofdeath/decibar), [Sonora](https://github.com/HI-moogy/Sonora) | decibar MIT; Sonora verify | decibar for minimal mixer; Sonora early alpha and advanced routing. Avoid adding background DSP by default. |
| Workspaces | [GlazeWM](https://github.com/glzr-io/glazewm) | GPL-3.0 | Optional layouts only, no mandatory shell replacement or conflicts with games. |
| Preview + Archive | RustyFiles built-in DirectLook/rarchive, [ArchiveRclick](https://github.com/kirinonakar/ArchiveRclick), [Rust Hover Preview](https://github.com/cosmokud/rust-hover-preview) | ArchiveRclick MIT; others verify | Prefer integrated preview and archive-as-folder; sandbox malformed files, test traversal, symlinks, ZIP bombs. |
| Screenshot | [kadr](https://github.com/lezneve/kadr) | verify | Optional utility, preserve Snipping Tool and shortcuts without consent. |
| Network | [speedmeter](https://github.com/PercyGFX/speedmeter), [PSNET](https://github.com/psmux/psnet) | verify | Passive diagnostics; verify correct adapter accounting and privilege needs; do not force overlay. |
| Editor | [Lapce](https://github.com/lapce/lapce) | Apache-2.0 | Later backlog; existing editor may be preferable; avoid unnecessary duplicate. |
| Settings, Packages, Recovery, Updates, AI, Sandbox | No validated Rust foundation yet | n/a | Don't force Rust; use supported Windows APIs and existing Unsloth/Strata preferred tools after audit. |

## Immediate decisions for agents
1. **Explorer and WizTree-like Storage should be one UI.** RustyFiles already advertises folder sizes and a disk treemap; verify implementation and performance before building custom storage views. Other disk projects are component research, not separately branded applications.
2. **Rust-first, not Rust-only.** Decide by benchmarks and Windows interoperability, not video claims. GPU-accelerated GPUI can still consume GPU resources; measure minimized/idle rendering during gaming.
3. **Open-source licence != arbitrary reuse.** AGPL/GPL candidates carry source and distribution obligations for derivatives/combined works. Get an explicit architectural/licensing review before mixing into a monorepo. MIT/Apache need notices and dependency audits too.
4. **Security:** Some file-manager README pages warn of malicious unofficial downloads/mirrors and AV detections. Do not follow unofficial mirrors, disable Defender or execute unreviewed setup scripts. Prefer audit/build source with pinned dependencies.
5. **Scope:** P0 research first, no fork/import/installation until reviewed. Each candidate report must include upstream URL+commit, SPDX license evidence, source/dependency audit, maintainability, native Windows fit, unique LyfeOS additions, performance baseline, tests, rejection reasons and recommendation (fork / integrate library / clean-room build / skip).

## Benchmark protocol
Cold/warm launch, navigate 1k/20k/100k files, copy/move/undo with checksums and rollback, treemap large NTFS drive, search latency and index memory, process counter correctness, idle CPU/GPU/RAM, GPU usage while gaming, accessibility and anticheat compatibility on real hardware. Repeat trials and report variation. No author marketing benchmarks as proof.
