# Calendar

Offline plain-file events with today/week/month text agendas, recurrence, Notifications reminders, and strict ICS import/export. It reuses the existing `daily-core` calendar rather than introducing a database or a new event format.

**Nothing has run on Windows.** Agenda rendering, IANA-zone detection, DST behavior, DPI, high contrast, ICS file handling, and toast delivery need the [owner test](../../docs/calendar/OWNER-TEST.md).

## Run

```powershell
cargo build --locked --release --manifest-path apps/calendar/Cargo.toml
.\apps\calendar\target\release\calendar.exe
```

`setup-component.json` installs `calendar.exe` as the independent per-user `calendar` component with no optional shell features.

The window provides Today, current Week, current Month, Add event, Import ICS, Export ICS, and a command field. Month/week views are text agendas, not a graphical grid. The active Today/Week/Month button carries the non-overlapping shiori.

```text
calendar today
calendar week 2026-01-12
calendar month 2026-01
event add 2026-01-15T10:00 2026-01-15T11:00 UTC Planning
event repeat <uid> WEEKLY 2
event reminder <uid> 15
calendar export <path.ics>
calendar import <path.ics>
tick
```

Each event remains one plain UTF-8 `.ics` file in `%APPDATA%\LyfeOS\Daily\calendar\events`; receipts remain in `calendar-reminders.json`. Local times require an IANA zone, floating/all-day/custom-zone events are rejected, ambiguous fall-back times choose the earlier instant, and nonexistent spring-forward times are errors.

Reminders are checked once per minute only while Calendar runs. Nothing fires while it is closed; failed deliveries remain pending, and a crash between toast acceptance and receipt saving can duplicate a reminder.

No cloud, telemetry, admin features, autostart, glass, blur, or animation is used. Dependencies and licenses are in [SBOM.md](SBOM.md).
