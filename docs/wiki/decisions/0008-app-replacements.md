# Decision 0008: which Windows apps LyfeOS replaces

Status: accepted by the owner in the project chat, 2026-12-20 to 2026-12-22. The full list is in ROADMAP.md, "Owner decisions", on `vibe/main`.

- [owner] First goal: replace every built-in Windows app with per-user apps, without changing the OS. The OS image comes later.
- [owner] No Camera or Voice Recorder app. Remote desktop is Parsec.
- [owner] Browser: Brave as published plus `apps/browser-setup`. Reason: a browser is too much to build or maintain. The owner looked at lighter Brave forks on 2026-12-22 and kept this choice.
- [owner] Mail is our own hub (`apps/mail`), built from ready-made parts.
- [verified] Mail cannot send yet and has no Outlook/Hotmail sign-in (`apps/mail/README.md` on `vibe/main`).
- [owner] Weather is our own light app (`apps/weather`).
- [verified] It shows one city and asks Open-Meteo, whose free service is for non-commercial use only (`apps/weather/README.md`).
