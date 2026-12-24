# Decision 0011: Calendar from the taskbar clock, with Windhawk

Status: draft PR, 2026-12-24. The only exception to "no injection" in AGENTS.md and ROADMAP.md.

- [owner] On 2026-12-24 the owner said that code in the taskbar is probably fine, and asked for a mod that makes the clock open LyfeOS's own calendar.
- Decision: an add-on for Windhawk, not an injector of our own. Windhawk stays a separate, optional program that Setup never installs. Off by default, behind a question that names a broken taskbar and a banned game account.
- It covers this one feature. Anything else that would load code into another program needs a new yes from the owner.
- Details: [apps/calendar/README.md](../../../apps/calendar/README.md), [docs/settings/SPEC.md](../../settings/SPEC.md).
- [open] Never run in a real Explorer, nor beside a real anti-cheat (`docs/calendar/OWNER-TEST.md`).
