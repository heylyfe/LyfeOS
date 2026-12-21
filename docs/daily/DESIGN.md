# Daily design

Status: calculator, clock, sticky notes, calendar, reminders, ICS, and Launcher today results are implemented. **Daily has 46 passing Linux tests and Launcher has 12.** Formatting and Clippy pass with warnings denied on Linux and for the MSVC target; MSVC all-target checks pass as cross-compile-checks only. **Nothing ran on Windows. No window, IANA-zone detection, DST transition, toast, Launcher hotkey, DPI, Narrator, high-contrast, performance, or physical restart result is claimed.** See [OWNER-TEST.md](OWNER-TEST.md) and [Launcher OWNER-TEST](../launcher/OWNER-TEST.md).

## 1. Scope and architecture

Daily provides:

- Standard/scientific calculator and offline conversions without currency.
- Persistent one-shot timers, alarms, and one stopwatch.
- Plain Markdown sticky notes compatible with Notepad.
- Timed calendar events with month/week/day agenda views, recurrence, reminders, and ICS import/export.
- Read-only today events and alarms for Launcher through a trait.

```text
Win32 agenda/command shell / CLI
       │ Command + ClockNow + injected or system IANA zone
       ▼
Daily<B: DeliveryBackend>
  ├─ calculator.rs / notes.rs / clock.rs
  ├─ calendar.rs ── occurrence expansion ── month/week/day views
  │                  ├─ reminders ── Notifier<B> ── notifications-core
  │                  └─ today.rs ── events + alarms
  ├─ ics.rs ── one plain .ics file per event / VCALENDAR import-export
  └─ storage.rs / time.rs

Launcher TodayProvider ── DailyTodayProvider ── daily::today::today (read-only)
```

`app.rs` owns commands and transactional clock/calendar mutations. `execute_with_zone` accepts an explicit `chrono_tz::Tz` for deterministic tests; normal execution uses `iana-time-zone` and falls back to UTC only if zone detection fails. Calendar loads are read-only until an explicit add/import/replace/export action.

Non-goals: cloud sync, telemetry, Python, network rates, all-day/custom floating events, arbitrary command execution, a resident scheduler, autostart, admin/registry behavior, or a final graphical calendar framework.

## 2. Calculator, clock, and notes

Calculator defaults are unchanged: checked `rust_decimal` arithmetic for standard mode and conversions; approximate 15-significant-digit `f64` intermediates for scientific functions; radians; decimal `KB` versus binary `KiB`; US volume units; no currency or network provider.

Clock state remains `%APPDATA%\LyfeOS\Daily\clock.json`, with atomic writes, absolute deadlines, one-shot timers/alarms, one stopwatch, and Notifications-core delivery. Desktop toasts are not scheduled: nothing fires while Daily is closed, and overdue unfinished items are submitted on the next launch. Delivery is at least once, so a crash between toast acceptance and the state save can duplicate an item.

Sticky notes remain UTF-8 Markdown in `%USERPROFILE%\Documents\LyfeOS Notes\Sticky Notes`, with atomic writes, path/symlink protection, and recoverable hidden `.trash`. The real Notepad `Vault` compatibility test remains in the suite.

## 3. Calendar event model and plain files

Each event is one UTF-8 `.ics` file under:

```text
%APPDATA%\LyfeOS\Daily\calendar\events\<UID>.ics
```

There is no event database. Users can back up, inspect, or edit these files directly. `Calendar::open` and Launcher's today provider do not create folders. New events use atomic no-clobber publication; replacements and exports use temporary-file `sync_all` plus atomic replacement. Reminder receipts are separate at `%APPDATA%\LyfeOS\Daily\calendar-reminders.json`.

```rust
Event {
    uid, summary, description, location,
    start: EventTime::Local(NaiveDateTime, Tz) | EventTime::Utc(DateTime<Utc>),
    end: EventTime,
    recurrence: Once | Repeating { frequency, rule },
    reminder_minutes: Option<u32>,
}
```

Defaults and bounds:

| Area | Default / limit |
|---|---|
| Event times | Timed events only; start/end must both be local in one IANA zone or both UTC. Floating and all-day values are errors. |
| Duration | Positive, maximum 31 days. |
| Reminder | Off for newly created events; 1 minute to 7 days before start when enabled. |
| Files | Maximum 256 events, 1 MiB per ICS input/file, 8192 bytes per physical line. |
| Views | Day, 7-day week, and 28–31-day month agenda views in the existing thin shell; no graphical grid yet. |
| Expansion | Maximum 450-day query range, 10,000 recurrence steps per event, and 4,096 returned occurrences. Exceeding a bound is an explicit error. |
| Today results | Events overlapping the viewer's local date plus alarms starting that date, sorted by instant and capped at 64. |

UIDs are restricted to 128 ASCII letters/digits/`-_.@`, which makes filenames safe. Summaries, descriptions, locations, invalid UTF-8, symlinks, duplicate UIDs, and corrupt reminder state are validated explicitly.

## 4. Time zones, DST, and recurrence

Local event times require an IANA `TZID`; UTC values use `Z`. `chrono-tz` supplies the IANA rules and `iana-time-zone` detects the current user zone. Custom `VTIMEZONE` definitions are skipped, not executed or treated as a new zone; a non-IANA zone is rejected.

- **Ambiguous fall-back time:** choose the earlier instant deterministically.
- **Nonexistent spring-forward time:** return an error naming the local time and zone. Daily does not silently normalize it to 03:00 or skip it.
- **Recurrence:** candidates are generated in the event's local/UTC timescale and each candidate start/end is resolved separately. A daily 01:30 event therefore stays at 01:30 while its UTC offset changes.
- **Viewer grouping:** resolved instants are converted into the viewer's zone before day/month/week grouping. A Tokyo morning event can correctly appear on the previous date in New York.
- **Daily/weekly:** `INTERVAL`, `COUNT`, `UNTIL`, and weekly `BYDAY` are supported. Weeks start Monday; an empty weekly `BYDAY` uses DTSTART's weekday.
- **Monthly:** the original day is clamped to the target month's last day, so January 31 can produce February 28 and March 31.
- **Yearly:** invalid dates are skipped, so February 29 occurs only in leap years.
- **RFC limit:** `COUNT` and `UNTIL` cannot be combined. Unsupported `RRULE` parts such as `BYMONTH` are errors.

Expansion is bounded and includes occurrences before the query when applying `COUNT`. Old or pathological recurrence that reaches the step/result limit fails explicitly rather than returning a partial view.

## 5. ICS import and export

The strict codec supports folded lines, UTF-8 text escapes, `UID`, `DTSTAMP`, `DTSTART`, `DTEND`, `SUMMARY`, `DESCRIPTION`, `LOCATION`, `RRULE`, and display `VALARM` with a negative whole-minute `TRIGGER`. Export writes one `VCALENDAR`; each stored event file contains one event in a calendar wrapper.

`VTIMEZONE` blocks are accepted and skipped. Metadata including `DTSTAMP`, `CREATED`, `LAST-MODIFIED`, `SEQUENCE`, `STATUS`, `TRANSP`, `CATEGORIES`, and `COLOR` is accepted but intentionally not preserved on re-export. Unsupported components, properties, all-day values, floating times, non-display alarms, non-IANA zones, and recurrence parts fail explicitly. Import validates the complete input before writing, but an I/O failure during the subsequent per-file writes can leave a partially imported batch; the error is returned and no success is claimed. Export is atomic.

## 6. Reminders

`Calendar::tick` expands occurrences around the current instant and submits due event reminders to the existing `notifications-core` `Notifier` as source `daily`, severity `Warning`, with occurrence-specific deduplication keys. Shared quiet-hours, gaming, rate-limit, history, and Windows Do Not Disturb policy applies.

- The app checks reminders at most once per minute, not on every one-second clock tick.
- Successful or policy-handled receipts persist by event UID, occurrence start, and reminder offset. Failed backend delivery remains pending for retry.
- Overdue reminders for events still in progress fire on the next launch. Reminders for events already ended are marked handled without a toast.
- There is no autostart or background service, so no reminder fires while Daily is closed.
- As with clock alarms, a crash after notification acceptance but before the receipt save can duplicate a reminder.

## 7. Launcher today results

`apps/launcher/src/today.rs` defines:

```rust
pub trait TodayProvider {
    fn today(&mut self) -> Vec<Item>;
}
```

`DailyTodayProvider`, behind Launcher's default `daily-adapter` feature, calls `daily::today::today` read-only and maps entries to `ItemKind::CalendarEvent` and `ItemKind::Alarm`. Items appear first on the empty-query home grid and participate in typed fuzzy ranking with a small today boost. Existing recents and result limits still apply. If Daily is not installed, the adapter returns no items. If calendar/clock state is corrupt, it returns a visible `Daily unavailable` item instead of breaking app search.

Activation keeps Launcher's existing safety model: `ShellExecuteW("open", <Daily stable launch.exe>, no parameters)`. It does not open an `.ics` file, pass event data, or execute a command. A result opens Daily generally, not a specific event route. Launcher does not deliver reminders; Daily must run for that.

## 8. Win32 and visual design

Daily retains solid design-token surfaces, standard input controls, per-monitor DPI layout, and no glass, blur, shader, or continuous animation. Calculator, Clock, Calendar, Notes, and Run use `BS_OWNERDRAW`/`WM_DRAWITEM` with `UiTheme::dark()`: raised surface fill, 8 px radius, border colour, accent Run fill/text, a shiori on the active mode, and a 2 px focus ring at 96 DPI, scaled with `Metrics`. Daily intentionally remains dark when Windows high contrast is enabled; that mismatch requires owner review. A Calendar button exposes today/month/week agenda commands in the output pane. Launcher adds original calendar and alarm icons to its existing solid icon set; both result types also have text labels and kind labels.

Not implemented or verified: a graphical month grid, event editing form, toast activation, Narrator announcements, IME behavior, focus appearance, 100/200% DPI inspection, high-contrast transitions, reduced-motion inspection, screenshots, and measured CPU/working set. These remain owner-test items.

## 9. Safety, reversibility, and dependencies

Daily and Launcher use per-user files only. No network, cloud, telemetry, Python, elevation, service, autostart, shell replacement, security-setting, or default-app changes were added. Setup must separately and reversibly register `LyfeOS.Notifications` before toast testing. Rollback is to close the apps, remove their per-user modules, and optionally remove Daily/Launcher data after backing up the plain ICS/Markdown files.

New direct time dependencies are `chrono` 0.4.46, `chrono-tz` 0.10.4, and `iana-time-zone` 0.1.65, all MIT OR Apache-2.0. Launcher's Daily adapter is optional; `--no-default-features` builds pass on Linux and MSVC. Exact source revisions and activated graphs are recorded in [Daily SBOM](../../apps/daily/SBOM.md), [Launcher SBOM](../../apps/launcher/SBOM.md), and [THIRD_PARTY](../THIRD_PARTY.md). `cargo-deny` and `cargo-audit` were unavailable; no advisory-scan pass is claimed.

## 10. Verification

Commands run on Linux x86_64 with Rust 1.100.1:

```sh
cd apps/daily
cargo fmt -p daily -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo check --locked --all-targets --all-features --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings

cd ../launcher
cargo fmt -p launcher -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo check --locked --all-targets --all-features --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings
cargo check --locked --all-targets --no-default-features
cargo check --locked --all-targets --no-default-features --target x86_64-pc-windows-msvc
```

Results: **46 Daily tests passed** (7 app, 10 calculator, 11 calendar, 8 clock, 7 notes, 3 today) and **12 Launcher tests passed**. Tests cover exact calculator precision, alarm persistence, Notepad compatibility, ICS round trips and all-or-nothing capacity validation, month/week views, IANA-zone date boundaries, spring-forward gaps, fall-back ambiguity, daily/weekly/monthly/yearly recurrence, reminder retry/persistence, Launcher trait ranking, real Daily adapter mapping, and visible error fallback. **The MSVC commands are compile/lint checks only; nothing ran on Windows.**
