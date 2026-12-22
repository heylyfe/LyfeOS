# Decision 0001: wiki scope

Status: accepted 2026-12-22.

- [owner] The owner approved a project wiki on branch `feat/llm-wiki` as development infrastructure, not a roadmap feature.
- [owner] ROADMAP.md must not change and no P0 priorities may change.
- [owner] The owner-written documents stay in place and are not rewritten to populate the wiki.
- [owner] The wiki must support fresh Claude Code sessions and subagents, and must stay lightweight: no database, no unnecessary scripts, no complicated automation.
- Consequence: agents read `docs/wiki/index.md` at task start and update the wiki only for significant discoveries. See [SCHEMA.md](../SCHEMA.md).
