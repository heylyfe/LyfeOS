# Daily

Offline calculator, persistent clock, calendar, and Markdown sticky notes for Windows 11. Rust-first, per-user only, with tested headless cores and a thin Win32 front-end.

**Nothing has run on Windows yet.** Linux tests and MSVC cross-compile-checks do not validate the windows, IANA-zone detection, DST behavior, Launcher integration, or toast delivery. See [the design](../../docs/daily/DESIGN.md) and [owner test](../../docs/daily/OWNER-TEST.md).

## Run

```powershell
cargo build --locked --release
.\target\release\daily.exe
```

The solid window has Calculator, Clock, Calendar, Notes, and Run buttons, a command field, a Markdown editor, and an output pane. Buttons are owner-drawn with `UiTheme::dark()`: raised surface fill, 8 px radius, border colour, accent Run fill/text, a shiori on the active mode, and a 2 px focus ring at 96 DPI, scaled with `Metrics`. `help` lists commands. Calendar month/week views are text agenda views in this interim shell, not a graphical grid.

```text
calc 0.1 + 0.2
sci sqrt(9) + 2^3
convert length 10 km mi
timer start 1h30m tea
stopwatch start
alarm add 2030-01-02T03:04 stretch

calendar today
calendar week 2026-01-12
calendar month 2026-01
event add 2026-01-15T10:00 2026-01-15T11:00 UTC Planning
event repeat <uid> WEEKLY 2
event reminder <uid> 15
calendar export <path.ics>
calendar import <path.ics>

note new Idea
note list
note open Idea.md
note save Idea.md
```

Event start/end use `YYYY-MM-DDTHH:MM[:SS]` and an explicit IANA zone such as `UTC`, `America/New_York`, or `Asia/Tokyo`. Events are one-shot by default and have no reminder until `event reminder` is set; `0` disables it. Recurrence supports `DAILY`, `WEEKLY`, `MONTHLY`, and `YEARLY` with an interval. Weekly `BYDAY`, `COUNT`, and `UNTIL` are supported through ICS import.

CLI `note save` reads Markdown from stdin and refuses empty input. Non-Windows CLI `tick` is rejected; tests inject fake notification backends through the library API.

## Calendar files, time zones, and reminders

- Each event is a plain UTF-8 `.ics` file under `%APPDATA%\LyfeOS\Daily\calendar\events`. Export writes one standard VCALENDAR; import accepts the documented subset below.
- Local times require an IANA `TZID`; UTC uses the `Z` suffix. Floating times, all-day events, custom non-IANA zones, and unsupported properties are rejected rather than guessed.
- Ambiguous fall-back times choose the earlier instant. Nonexistent spring-forward times are explicit errors. Recurrence is expanded in the event's local timescale, then converted to UTC for display in the viewer's zone.
- Daily/weekly/monthly/yearly recurrence is bounded. Monthly events clamp to short month ends; yearly February 29 events skip non-leap years. `COUNT` and `UNTIL` cannot be combined.
- Reminders use `notifications-core` and are checked once per minute while Daily runs. Receipts persist in `calendar-reminders.json`; failed deliveries remain pending. There is no scheduler, autostart, or background service, so reminders do not fire while Daily is closed.
- ICS support includes `VTIMEZONE` skipping, folded lines, escaped text, `DTSTART`/`DTEND`, `SUMMARY`, `DESCRIPTION`, `LOCATION`, `RRULE`, and display `VALARM`. Unsupported components, properties, recurrence parts, all-day values, and non-display alarms fail explicitly. `DTSTAMP`, `CREATED`, `LAST-MODIFIED`, `SEQUENCE`, `STATUS`, `TRANSP`, `CATEGORIES`, and `COLOR` are accepted as metadata but intentionally not preserved on re-export.

## Launcher

Launcher's optional `daily-adapter` feature supplies today's events and alarms through its `TodayProvider` trait as `CalendarEvent` and `Alarm` result items. Activating one opens Daily's stable Setup `launch.exe` with no arguments; it does not open an `.ics` file or execute a command. Daily must be running separately for reminders.

## Other defaults and limits

- Standard arithmetic uses exact base-10 decimal arithmetic within `rust_decimal` range. Scientific functions are approximate and use radians.
- Conversions cover length, mass, temperature, time, data, speed, and US/metric volume. **No currency conversion, rates, or network access.**
- Timers and alarms are one-shot. One stopwatch is provided. Timer maximum is 365 days.
- Clock state is `%APPDATA%\LyfeOS\Daily\clock.json`; writes are atomic and corrupt state is rejected rather than silently reset.
- Alarms and reminders use `notifications-core`. Daily does not register the required `LyfeOS.Notifications` AUMID; Setup must do that per user before toast testing.
- Notes are UTF-8 Markdown files in `%USERPROFILE%\Documents\LyfeOS Notes\Sticky Notes`, inside Notepad's default vault. Deleted notes move to hidden `.trash` for manual recovery.
- No Python, cloud, telemetry, admin features, registry writes, default-app changes, or binaries in Git.

Exact dependencies and upstream revisions are in [SBOM.md](SBOM.md).

## Verification

- `cargo test --locked --all-targets`: 46 tests passed on Linux.
- `cargo check --locked --all-targets --target x86_64-pc-windows-msvc` and strict Clippy for that target passed as cross-checks.
- **Nothing ran on Windows.** Owner-draw painting, focus visibility, fonts, and DPI still require the owner test.
