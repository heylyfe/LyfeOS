# Decision 0012: LyfeOS for Linux is built on Bazzite

Status: draft pull request, 2026-12-28. Sits beside the Windows LyfeOS and replaces nothing of it.

- [owner] On 2026-12-27 the owner asked for a Linux LyfeOS that is "VERY easy to setup" on a well-optimised base. On 2026-12-28: start the Bazzite fork, without the apps in it yet.
- Decision: our own image on top of Bazzite KDE, and an ISO that installs it without internet. Reasons, files and limits: [docs/linux/README.md](../../linux/README.md).
- [owner] 2026-12-29: one LyfeOS with KDE and XFCE, and the installer asks which one. Both have to work before new features.
- Kept: Bazzite's signed kernel, Secure Boot, updates and rollback.
- [open] A real PC, the graphics card, games, anti-cheat, and Fedora's and Bazzite's naming rules before anyone else gets it.
