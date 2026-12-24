# Calendar

Offline plain-file events with clickable month/week grids, recurrence, Notifications reminders, and strict ICS import/export. It reuses the existing `daily-core` calendar rather than introducing a database or a new event format. CLI month/week commands retain their text agendas.

**Nothing has run on Windows.** Grid rendering, keyboard/focus behavior, IANA-zone detection, DST behavior, DPI, high contrast, ICS file handling, and toast delivery need the [owner test](../../docs/calendar/OWNER-TEST.md).

## Run

```powershell
cargo build --locked --release --manifest-path apps/calendar/Cargo.toml
.\apps\calendar\target\release\calendar.exe
```

`setup-component.json` installs `calendar.exe` as the independent per-user `calendar` component with no optional shell features.

The window provides Today, current Week, current Month, Add event, Import ICS, Export ICS, and a command field. **Month** is a fixed six-week, Monday-first grid of 42 real owner-draw buttons; days outside the month are muted but remain clickable. **Week** normalizes any date to its Monday-first seven-day week, including cross-month weeks. **Today** shows the current week focused on today.

Click a day, or Tab to it and press Enter/Space, to show only that day's details below the grid. Today uses `accentFill`/`accentText`; the selected day uses an accent border and a non-overlapping shiori. Up to three solid token-colour dots indicate events, while each button's accessible name contains the full ISO date and exact event count. The active Today/Week/Month button uses accent fill. There is no canvas-drawn substitute for keyboard-accessible day controls.

```text
calendar today
calendar week 2026-01-12
calendar month 2026-01
dentist Tuesday 3pm
Mum's birthday 3 May every year
event add 2026-01-15T10:00 2026-01-15T11:00 UTC Planning
event repeat <uid> WEEKLY 2
event reminder <uid> 15
calendar export <path.ics>
calendar import <path.ics>
tick
```

Each event remains one plain UTF-8 `.ics` file in `%APPDATA%\LyfeOS\Daily\calendar\events`; receipts remain in `calendar-reminders.json`. Local times require an IANA zone, floating and custom-zone events are rejected, ambiguous fall-back times choose the earlier instant, and nonexistent spring-forward times are errors.

Anything that is not a command is an event to add. It understands English and French day and month names, `tomorrow`, `3 May`, `14/07` (day first), `2026-07-14`, `3pm`, `15:00`, `14h30`, `3-5pm`, `for 2 hours` and `every day|week|month|year|Monday`. A time without an end lasts one hour; a day without a time is an all-day event. The reply shows the date it understood.

All-day events are dates without a time zone, so a birthday stays on its date when you travel. Import skips what Calendar does not show (attendees, links, colours) and keeps one reminder per event. It still refuses a file with exceptions to a repeat or a repeat rule it cannot follow, instead of showing wrong days. A calendar holds up to 1,024 events.

Reminders due in the next 30 days (at most 64) are handed to Windows, so they show with Calendar closed; repeating events further out are topped up each time Calendar runs. While it is open, Calendar checks once per minute and shows them itself. Windows drops a reminder if the PC is off at that time. Failed deliveries remain pending, and a crash between toast acceptance and receipt saving can duplicate a reminder.

## From the taskbar clock

`calendar flyout` shows a small calendar in the corner beside the clock: the day, what is on it, the month and a line to add something. A click elsewhere or Esc closes it. It works by itself, without the add-on below.

`windhawk/taskbar-clock-calendar.wh.cpp` makes a click on the Windows 11 clock start it. Windows has no supported way to do that, so [Windhawk](https://windhawk.net) loads the add-on into Explorer. It is **off by default**: Settings, **Desktop and taskbar**, **Taskbar clock** names the two risks (a broken taskbar after a Windows update, a banned game account), asks for a yes, and then shows the steps. Setup never installs any of it.

- The add-on reads `OpenFromClock` in `HKCU\Software\LyfeOS\Calendar` at each click, so off is off at once. When it is off, or Calendar is missing or does not start, the clock does what Windows made it do.
- The bell and Windows+N still open the notifications. Enter on the clock with the keyboard still opens Windows' own calendar.
- Step 2 in Settings limits Windhawk to `explorer.exe`, so that it does not load into games. An anti-cheat can still see that it runs.
- If the taskbar breaks: Ctrl+Win+W opens Windhawk's own window with safe mode, or uninstall Windhawk.
- **Never run in a real Explorer.** It compiles with Windhawk 1.7.3's own headers. The names of the two Windows functions it hooks come from published Windhawk mods.

No cloud, telemetry, admin features, autostart, glass, blur, or animation is used. Dependencies and licenses are in [SBOM.md](SBOM.md).
