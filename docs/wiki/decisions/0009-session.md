# Decision 0009: Session, the per-user system layer

Status: built and merged into `vibe/main`, 2026-12-23. Never run on Windows.

- [owner] On 2026-12-23 the owner asked to move from single apps to the operating system layer that connects them: on Windows, without a kernel rewrite and without Linux.
- [verified] At `f82424e` on `vibe/main` no app used a named pipe, a service or shared events (searched `apps`, `crates` and `services`).
- Decision: one normal user process, `apps/session`. Not a service, no admin rights, no shell replacement. Reasons and protocol: [docs/session/DESIGN.md](../../session/DESIGN.md).
- [verified] `WM_SETTINGCHANGE` cannot be posted: `PostMessageW` fails with error 1159 in Wine 9. Send it with a timeout instead, as `tell_apps_theme_changed` in `crates/design-tokens` does.
- [open] Memory, idle CPU and behaviour with anti-cheat. The owner test settles it.
