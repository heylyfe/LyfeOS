# LyfeOS wiki

Start here. Read this page first, then open only the linked pages your task needs. Conventions are in [SCHEMA.md](SCHEMA.md).

## Which branch to check

- [verified] `main` (`d763fa2`) holds owner documents only. The application code, and newer versions of AGENTS.md, ROADMAP.md, README.md, docs/ARCHITECTURE.md, docs/DESIGN.md and docs/THIRD_PARTY.md, are on `vibe/main` (checked at `b9d5e7a`, 2026-12-22).
- Check code and owner documents on `vibe/main` before relying on a claim here. `git show origin/vibe/main:<path>` works without switching branch. [docs/VIBE-MAIN.md](https://github.com/heylyfe/LyfeOS/blob/vibe/main/docs/VIBE-MAIN.md) lists what is merged there.
- Lines that say "at d763fa2" describe `main`.

Seeded at commit `d763fa2` on `main`. Re-checked against `vibe/main` at `b9d5e7a`. Tags: `[verified]` checked against repo files, `[owner]` stated by the owner, `[assumption]` unchecked, `[open]` unresolved.

## Pages

- [LyfeOS](entities/lyfeos.md): what the project is and its working principles.
- [Apps and roadmap phases](entities/apps-and-phases.md): apps, their phases and the current V1 priorities.
- [Target hardware](entities/target-hardware.md): the machine benchmarks must be run on.
- [Decision 0001: wiki scope](decisions/0001-wiki-scope.md): why the wiki exists and what it is not.
- [Decision 0002: no OS changes yet](decisions/0002-no-os-changes-yet.md).
- [Decision 0003: Rust first, decided by benchmarks](decisions/0003-rust-by-benchmark.md).
- [Decision 0004: Explorer and Storage as one UI](decisions/0004-explorer-and-storage-one-ui.md).
- [Decision 0005: JARVIS deferral, superseded](decisions/0005-jarvis-deferred.md): JARVIS is active.
- [Decision 0006: Monitor keeps Argus branding](decisions/0006-monitor-keeps-argus-branding.md).
- [Decision 0007: owner answers, 2026-12-22](decisions/0007-owner-answers-2026-12-22.md): phases, base colours, Search phase, upstream names, feed name.
- [Decision 0008: app replacements](decisions/0008-app-replacements.md): what is built, integrated or skipped.
- [Decision 0009: Session, the per-user system layer](decisions/0009-session.md): how the apps are connected, and why it is not a service.
- [Decision 0010: LyfeOS as an OS is a changed Windows stick](decisions/0010-os-stick.md): what the stick changes and keeps.
- [Decision 0011: Calendar from the taskbar clock](decisions/0011-taskbar-clock.md): the one exception to "no injection".
- [Decision 0012: LyfeOS for Linux is built on Bazzite](decisions/0012-linux-bazzite.md): what the Linux system is and where it is made.
- [Architecture (proposed)](entities/architecture.md), [ASCII and startup](entities/ascii-and-startup.md), [storage and caps](entities/storage-and-caps.md).
- [Upstream candidates](research/upstream-candidates.md): research status of candidate projects. Research is not approval.
- [Repo documents map](relationships/repo-docs-map.md): how the owner documents relate to each other.
- [Log](log/): one file per wiki change, in date order.
- [App relationships](relationships/apps-relationships.md): how Explorer, Search, Monitor and JARVIS depend on each other.
- [Inbox](inbox/): unprocessed items. Empty when healthy.

## Owner documents (authoritative, do not rewrite)

- [AGENTS.md](../../AGENTS.md): agent rules.
- [ROADMAP.md](../../ROADMAP.md): phases and gates.
- [docs/TASKS.md](../TASKS.md): every open task for agents, with a prompt for each.
- [README.md](../../README.md), [CONTRIBUTING.md](../../CONTRIBUTING.md), [agent.md](../../agent.md).
- [docs/ARCHITECTURE.md](../ARCHITECTURE.md), [docs/DESIGN.md](../DESIGN.md), [docs/THIRD_PARTY.md](../THIRD_PARTY.md).
- [docs/RUST_CANDIDATES.md](../RUST_CANDIDATES.md), [docs/JARVIS-HANDOFF-v3.md](../JARVIS-HANDOFF-v3.md).

## Open questions

- [open] The shared UI framework is not chosen. See [architecture](entities/architecture.md).
- [open] Whether subagents load AGENTS.md automatically. Not verified; subagent prompts should name `docs/wiki/index.md` explicitly.
