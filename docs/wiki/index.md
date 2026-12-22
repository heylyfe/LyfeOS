# LyfeOS wiki

Start here. Read this page first, then open only the linked pages your task needs. Conventions are in [SCHEMA.md](SCHEMA.md).

Seeded at commit `d763fa2` on `main`. Corrected through commit `61c5973` on `feat/llm-wiki`. Tags: `[verified]` checked against repo files, `[owner]` stated by the owner, `[assumption]` unchecked, `[open]` unresolved.

## Pages

- [LyfeOS](entities/lyfeos.md): what the project is and its working principles.
- [Apps and roadmap phases](entities/apps-and-phases.md): apps, their phases and the current V1 priorities.
- [Target hardware](entities/target-hardware.md): the machine benchmarks must be run on.
- [Decision 0001: wiki scope](decisions/0001-wiki-scope.md): why the wiki exists and what it is not.
- [Decision 0002: no OS changes yet](decisions/0002-no-os-changes-yet.md).
- [Decision 0003: Rust first, decided by benchmarks](decisions/0003-rust-by-benchmark.md).
- [Decision 0004: Explorer and Storage as one UI](decisions/0004-explorer-and-storage-one-ui.md).
- [Decision 0005: JARVIS deferred](decisions/0005-jarvis-deferred.md).
- [Decision 0006: Monitor keeps Argus branding](decisions/0006-monitor-keeps-argus-branding.md).
- [Architecture (proposed)](entities/architecture.md), [ASCII and startup](entities/ascii-and-startup.md), [storage and caps](entities/storage-and-caps.md).
- [Upstream candidates](research/upstream-candidates.md): research status of candidate projects. Research is not approval.
- [Repo documents map](relationships/repo-docs-map.md): how the owner documents relate to each other.
- [Log](log/): one file per wiki change, in date order.
- [App relationships](relationships/apps-relationships.md): how Explorer, Search, Monitor and JARVIS depend on each other.
- [Inbox](inbox/): unprocessed items. Empty when healthy.

## Owner documents (authoritative, do not rewrite)

- [AGENTS.md](../../AGENTS.md): agent rules.
- [ROADMAP.md](../../ROADMAP.md): phases and gates.
- [README.md](../../README.md), [CONTRIBUTING.md](../../CONTRIBUTING.md), [agent.md](../../agent.md).
- [docs/ARCHITECTURE.md](../ARCHITECTURE.md), [docs/DESIGN.md](../DESIGN.md), [docs/THIRD_PARTY.md](../THIRD_PARTY.md).
- [docs/RUST_CANDIDATES.md](../RUST_CANDIDATES.md), [docs/JARVIS-HANDOFF-v3.md](../JARVIS-HANDOFF-v3.md).

## Open questions

- [open] The application stack is not chosen. ARCHITECTURE.md asks for native C#/WinUI/WPF/Rust prototypes first.
- [open] Whether subagents load AGENTS.md automatically. Not verified; subagent prompts should name `docs/wiki/index.md` explicitly.
