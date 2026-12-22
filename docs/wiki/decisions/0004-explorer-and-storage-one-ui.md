# Decision 0004: Explorer and Storage as one UI

Status: owner-documented direction.

- [verified] ROADMAP.md: Explorer includes Storage. Storage is a capability, not a separate required app.
- [verified] docs/RUST_CANDIDATES.md: check RustyFiles' built-in disk treemap first to avoid duplicating it. Build custom storage views only if it falls short.
- [verified] docs/RUST_CANDIDATES.md: other disk projects are component research, not separately branded applications.
- [verified] Both upstreams were audited. Arke was not imported; the storage engine adapts RustyFiles' design under MIT, with notice. See [apps and phases](../entities/apps-and-phases.md).
