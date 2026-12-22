# Daily apps design

Status: the combined Daily window is replaced by four independent apps over one headless `daily-core` crate. **Nothing ran on Windows.** Linux tests and MSVC compile/lint checks do not claim window, font, DPI, high-contrast, IANA-zone, toast, or Launcher activation results.

## 1. Architecture and compatibility

```text
apps/calculator/calculator.exe ─┐
apps/clock/clock.exe            │
apps/notes/notes.exe            ├─► apps/daily-core (daily_core, headless)
apps/calendar/calendar.exe      │      calculator + session / clock + world clocks
                                │      notes / calendar + ICS / today / runtime
apps/launcher ──────────────────┘      notifications-core / design-tokens
```

Each app has its own executable, top-level window, original generated icon, and `setup-component.json`. Setup fragments name independent `calculator`, `clock`, `notes`, and `calendar` components and have empty `features` lists. Installation remains per-user; no fragment requests startup, context-menu, OpenWith, admin, or machine-wide integration. Any Setup HKCU use remains within Setup's existing reversible per-user mechanism.

The old `apps/daily` package and combined window were removed after the four replacements compiled and Launcher tests passed. `apps/daily-core` has no binary and no Win32 module. Native helper code is opt-in through `design-tokens/win32`; core and Linux builds do not enable it.

Existing data is deliberately **not migrated**:

- Clock: `%APPDATA%\LyfeOS\Daily\clock.json`.
- World clocks: `%APPDATA%\LyfeOS\Daily\world-clocks.json` (new).
- Events: `%APPDATA%\LyfeOS\Daily\calendar\events\<UID>.ics`.
- Reminder receipts: `%APPDATA%\LyfeOS\Daily\calendar-reminders.json`.
- Notes: `%USERPROFILE%\Documents\LyfeOS Notes\Sticky Notes`, including `.trash` and Notepad vault compatibility.

## 2. Calculator

`calculator_session.rs` owns expression input, Standard/Scientific/Programmer modes, session memory, sign toggle, backspace/clear, evaluation, recall, last-result copying, and a 32-entry session history. The evaluator retains exact `rust_decimal` Standard arithmetic and approximate Scientific functions in degrees or radians (session choice, degrees first). After `+` or `-` a plain percentage is a share of the left side (`200 + 10%` is `220`); elsewhere it divides by 100. Programmer mode is checked unsigned `u64` with hex/binary/octal literals, bitwise operators, shifts, and Hex/Dec/Oct/Bin result formatting.

The evaluator also retains offline length, mass, temperature, time, data, speed, and volume conversions; currency conversion remains unavailable. Typed `convert <category> <value> <from> <to>` commands use the same session and history as keypad expressions.

The Win32 front-end keeps the five-column keypad, 25 Standard keys and ten Scientific keys, and adds twelve Programmer keys plus a base selector. Keys are 52 px at 96 DPI and never below 48 px. The display uses a 28 px font. Owner-draw buttons use `BS_OWNERDRAW` and `WM_DRAWITEM`, `UiTheme` surface/border colors, an 8 px radius, accent fill for `=`, and a scaled focus ring of at least 2 px. The mode button carries the rose shiori, positioned by `shiori_layout` so it never covers the label. Keyboard input calls the same session methods as button input. History is session-only; memory is session-only. Default-off mini mode hides history, shows the Standard keypad always-on-top, and restores the previous mode on exit. Copy button, window-local `Ctrl+C`, and default `Ctrl+Alt+C` copy the last result; registration conflicts are reported without overriding another app.

## 3. Clock

Existing absolute-deadline timers, one stopwatch, and one-shot alarms are unchanged. `timer pomodoro`/`timer focus` starts one 25-minute timer with no automatic break cycle. Repeating alarms add an optional record with chosen weekdays, local minute, and IANA zone to the same alarm store; one-shot records omit it. Successful repeats advance to the next valid local occurrence, skipping spring-forward gaps and choosing the earlier fall-back instant. Missed repeats produce at most one catch-up notification before advancing, and occurrence-specific dedup keys prevent suppression of later occurrences. `world_clock.rs` adds a strict, bounded JSON store with at most 16 IANA zones. Defaults are UTC, Asia/Tokyo, and America/New_York. Zone offsets come from `chrono-tz`; no network time service is used.

The window exposes quick actions, Focus 25m, a Repeat alarm command template, and the full command syntax. Status is the default active view; choosing World clocks moves the non-overlapping shiori to that view. It refreshes functional status once per second only while open. `Daily::tick_clock` delivers only timers/alarms through `notifications-core`; it does not tick calendar reminders. Everything due in the next 30 days is also handed to Windows as scheduled notifications (`daily_core::schedule`), 3 seconds after the real deadline, so it shows with Clock closed and without a background process of ours. The open app delivers on time and removes that copy; the next launch settles items Windows already showed. Windows drops them if the PC is off at that time. The existing crash-window duplicate limitation remains.

## 4. Notes

The manager creates, lists, opens, and moves notes to `.trash`. Each note opens an independent small editor window with Save and a default-off **Always on top** checkbox. The choice is per window and not persisted. A process-local registry prevents two windows editing the same file simultaneously; atomic no-clobber creation and atomic saves remain in core.

While the manager window is open, default `Ctrl+Alt+M` creates and opens a UTC-timestamped quick-capture note; filename suffixes make simultaneous captures unique. Registration conflicts are reported without overriding another app, and there is no autostart or background service. **Colour** cycles through session-only Theme/Sakura/Mint/Butter/Sky/Lilac choices resolved from design tokens. Pastels use token ink text with at least 4.5:1 contrast; high contrast always falls back to shared high-contrast surface/text roles. Colour is not persisted in the Markdown.

**Send to Inbox** saves the current editor and calls Notepad's create-new unique-file writer through the opt-in `daily-core/notepad-inbox` feature, enabled only by Notes. It creates `Inbox/<name>.md`, then numeric suffixes, without overwriting and keeps the source note. Other Daily apps and Launcher do not activate Notepad's editor dependency graph. Notepad's rebuildable index discovers the plain file on its normal refresh/rebuild.

Files stay plain UTF-8 Markdown in the existing Notepad-compatible vault. No note content is sent to Launcher recents, cloud, telemetry, or a database.

## 5. Calendar

The existing event model, plain one-file-per-event ICS store, strict ICS subset, recurrence/DST rules, reminders, and CLI text agendas are unchanged. `calendar_grid.rs` adds a headless view over the same occurrences: Month always has 42 Monday-first cells with outside-month days muted, and Week normalizes to seven Monday-first cells, including cross-month weeks. Cells carry today/selected state inputs and full occurrence details for accessible names, dots, and selected-day output; there is no second event store or database.

The Win32 front-end replaces the full text agenda with real owner-draw day buttons. Click, Tab, Enter, and Space select a day and show only its details. Today uses `accentFill`/`accentText`; selection uses an accent border, 2 px focus ring, and `shiori_layout` so the rose ribbon never covers the day label or event dots. Up to three solid UiTheme-colour dots represent occurrences, while the button's accessible name contains the full ISO date and exact count. The active Today/Week/Month button uses accent fill rather than a second ribbon. Today shows the current week focused on today; Week and Month retain their command-driven dates.

`Daily::tick_calendar` delivers only event reminders, at most once per minute while Calendar runs. Clock alarms and calendar reminders therefore have independent owners. Reminders in the next 30 days are handed to Windows the same way as Clock's, so they show with Calendar closed. Failed deliveries remain pending and the existing crash-window duplicate limitation remains.

## 6. Shared native look

`design_tokens::ui::UiTheme` supplies all color roles and `Metrics` supplies DPI-scaled values. The opt-in Win32 helper reads high contrast and the per-user `AppsUseLightTheme` value read-only, defaulting to dark when unknown. It provides themed brushes, Yu Gothic UI fonts, owner-draw drawing with the upstream rose shiori/non-overlap layout for active views, and original geometric Calculator/Clock/Notes/Calendar icons generated in memory.

All surfaces are solid. There is no glass, blur, transparency effect, gradient, shader, decorative animation, third-party icon asset, or binary in Git. Theme changes invalidate and repaint existing windows. Physical Narrator, focus, high-contrast, and 100%/200% DPI checks remain owner steps.

## 7. Launcher compatibility

Launcher now imports `daily_core` while keeping its existing `ActionBackend` and `TodayProvider` boundaries:

- Inline calc answers still use the shared evaluator and perform no file write.
- `timer ...` still writes the same `clock.json`, then opens Setup `clock\launch.exe`. The running-window guard checks both `LyfeOS.Clock.Window` and the legacy `LyfeOSDailyWindow` during upgrades; it is not a cross-process lock.
- `note ...` still creates the same plain Markdown file and returns an inline result without requiring a Setup target or storing note text in recents.
- Today events open Setup `calendar\launch.exe`; today alarms open Setup `clock\launch.exe`. Missing apps are omitted independently. Corrupt shared data retains the visible error fallback.
- Launcher delivers no timer, alarm, or calendar reminder itself.

## 8. Safety, reversibility, and dependencies

Rust only; no cloud, telemetry, admin feature, autostart, service, default-app change, or new network provider. Rollback is to close the four apps, remove their per-user Setup components, and optionally restore the backed-up data files. Removing the new apps does not delete existing Daily data.

No new third-party package family is introduced. The apps reuse the existing exact `windows-sys` 0.61.2 (MIT OR Apache-2.0, https://github.com/microsoft/windows-rs). Notes alone activates the existing first-party Notepad path dependency and its already-recorded regex graph for the Inbox writer; the other Daily apps retain the smaller default `daily-core` graph. New first-party app manifests declare MIT OR Apache-2.0 and include both license texts. Exact versions, upstream revisions, target-specific packages, inactive lock entries, and reproduction commands are recorded in each app's `SBOM.md`, `apps/daily-core/SBOM.md`, `apps/launcher/SBOM.md`, and `docs/THIRD_PARTY.md`. No advisory-scan pass is claimed.

## 9. Verification and owner steps

Linux checks cover formatting, Clippy with warnings denied, core/app/Launcher tests, and Setup fragment validation. Current suites include 69 `daily-core` tests with `notepad-inbox` enabled, 20 Launcher tests (19 with no default features), CLI integration suites for each app, 30 design-token tests, and 37 Setup tests. MSVC commands are compile/lint checks only. The full design-token crate retains its documented pre-existing `TokenSet::from_str` Clippy lint and formatting differences in four untouched files; the changed token files are rustfmt-clean, and MSVC Clippy passes when only that legacy lint is allowed.

Manual PC procedures are separated per app:

- [Calculator OWNER-TEST](../calculator/OWNER-TEST.md)
- [Clock OWNER-TEST](../clock/OWNER-TEST.md)
- [Notes OWNER-TEST](../notes/OWNER-TEST.md)
- [Calendar OWNER-TEST](../calendar/OWNER-TEST.md)
- [Shared/Launcher OWNER-TEST](OWNER-TEST.md)

**Nothing ran on Windows. No Windows binary was linked or executed during development.**
