# Wiki schema

This file tells agents how the project wiki is organised and when to use it. It is development infrastructure. It does not add roadmap items, and it never overrides the owner-written documents.

## Purpose

The wiki keeps project knowledge that outlives one session: decisions and their reasons, verified facts about the repo, research findings, and open questions. Agents should find things here before re-investigating them.

## Authority order

1. Source code and verified current behaviour.
2. Owner-written documents: AGENTS.md, ROADMAP.md, README.md, CONTRIBUTING.md, agent.md and docs/*.md (except anything under docs/wiki/).
3. The wiki.

If the wiki contradicts code or an owner document, the wiki is wrong. Fix the wiki in the same change, or record the conflict in `log.md` and the relevant page.

## Layout

- `index.md`: entry point and page list. Update it when a page is added, renamed or removed.
- `entities/`: stable facts about components, apps, hardware and concepts.
- `decisions/`: numbered decision records. Each one states the context, the decision, the reasons and its source.
- `research/`: findings about upstream candidates, benchmarks and investigations. Research is not approval.
- `relationships/`: how systems, documents and apps connect.
- `inbox/`: unprocessed discoveries. Move each item to a proper page or delete it once it's handled.
- `log.md`: append-only chronological record of significant wiki changes.

## Page format

Every page starts with a title and a short "Status" line, then content. Tag each factual line:

- `[verified]`: checked against a repo file or command output. Cite the file and commit.
- `[owner]`: stated by the owner in chat or in an owner-written document. Cite where.
- `[assumption]`: plausible but not checked. Say how to check it.
- `[open]`: unresolved question. Say who or what can settle it.

Keep pages short. Prefer a link to an owner document over copying its text. Do not paste long excerpts.

## When to read

- At the start of a task, read `index.md`, then only the pages relevant to the task.
- Before investigating an upstream candidate, check `research/` first.
- Before proposing an architecture or stack change, check `decisions/` first.

## When to update

Update the wiki only for something a future agent genuinely needs:

- a decision and its reasoning,
- a verified fact that was costly to establish or that others are likely to get wrong,
- a finding that changes a previous conclusion,
- an unresolved question that blocks work.

Do not record routine task progress, passing observations, or anything already stated in an owner document. A change that only alters code does not need a wiki update unless it changes a fact a page states.

When you do update, prefer editing the existing page to creating a new one. Check `index.md` for an existing page first.

## Multi-agent rules

- Work on a feature branch and submit the wiki change through the normal PR.
- Keep edits small and focused, so merges stay easy.
- Append to `log.md` at the end of the file. If a merge conflicts there, keep both entries in chronological order.
- Do not rewrite a page another branch is actively changing. If a page is claimed in a PR, wait for it or add to the `inbox/`.
- Subagents must be told explicitly to read `docs/wiki/index.md`. Do not assume they see this schema.

## Log entry format

```
## [YYYY-MM-DD] operation | short title
```

Operations: `seed`, `decision`, `research`, `fact`, `question`, `correct`. Use one line of detail under the heading if needed.

## Limits

- Plain Markdown only. No database, generated indexes or scripts are part of this system.
- Never record secrets, credentials, personal data, or the owner's private life.
- Never store binaries, models or Windows media.
