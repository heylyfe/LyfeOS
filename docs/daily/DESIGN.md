# Daily design

Status: headless core and thin Win32 shell implemented. Linux formatting, clippy, and 32 integration tests pass; Linux and MSVC-target clippy pass with `-D warnings`; the `x86_64-pc-windows-msvc` all-target check passes. **Nothing ran on Windows. No window, toast, local-time, DPI, Narrator, high-contrast, performance, or restart behavior was physically verified.** See [OWNER-TEST.md](OWNER-TEST.md).

## 1. Scope and non-goals

Daily combines three independently useful tools behind one small application API:

- **Calculator:** standard arithmetic, scientific functions, and offline unit conversions.
- **Clock:** one-shot timers, one-shot alarms, and one stopwatch, with persistent state and Notifications-core delivery.
- **Sticky notes:** plain UTF-8 Markdown files compatible with Notepad's vault.

Non-goals for this change: currency or exchange rates, network access, cloud sync, telemetry, Python, recurring alarms, a notification service, autostart, admin/elevated behavior, registry writes, default-app registration, a rich Markdown renderer, or a final shared-framework UI. No binary, model, media, or secret is added to Git.

## 2. Architecture

```text
Win32 shell / CLI
       │ Command + Markdown editor text + ClockNow
       ▼
Daily<B: DeliveryBackend> ── calculator.rs (pure decimal parser/evaluator/conversions)
       │                    ├─ clock.rs (persistent state + tick)
       │                    ├─ notes.rs (Markdown filesystem core)
       │                    └─ Notifier<B> ── notifications-core ── Windows toast / FakeBackend
       ▼
storage.rs / time.rs
```

`app.rs` owns command parsing, per-user paths, transactional clock mutations, and the response given to either front-end. `frontend.rs` is the thin UI boundary. `windows.rs` contains only Win32 control/window work; `main.rs` provides the headless command host. Tests call the same cores and `Daily::execute` API as the UI.

## 3. Calculator decisions and defaults

| Area | Decision |
|---|---|
| Standard mode | `+`, `-`, `*`, `/`, parentheses, unary signs, and decimal/scientific-notation numbers. Functions, constants, and `^` are rejected in this mode. |
| Numeric representation | `rust_decimal` 1.43.0, default features off except `std`. Base-10 arithmetic is exact within its approximately 28–29 significant-digit range; overflow, division by zero, and invalid input are explicit errors. Repeating results use the crate's decimal rounding. |
| Scientific mode | Right-associative `^`, integer exponents from -1000 through 1000, `pi`, `e`, `tau`, `min`, `max`, `abs`, `floor`, `ceil`, `round`, `trunc`, `sqrt`, trig/hyperbolic functions, `ln`, `log`/`log10`, and `exp`. Angles are **radians**. |
| Scientific precision | Transcendental functions and fractional powers use finite `f64` intermediates and round the result to 15 significant decimal digits. They are approximate, not decimal-exact. Invalid domains and non-finite results are errors. |
| Input bounds | 256 expression characters and bounded parser recursion/tokens; no eval, subprocess, or dynamic code. |
| Conversions | Length, mass, temperature, time, data, speed, and volume. Exact decimal or rational factors are applied with checked decimal arithmetic. |
| Conversion defaults | `KB` = 1000 bytes and `KiB` = 1024 bytes; volume uses US customary units; temperature rejects values below absolute zero; speed includes m/s, km/h, mph, and knots. |
| Currency | **Not implemented.** There are no currency units, rates, providers, network calls, or cached rate files. |

Precision tests include `0.1 + 0.2 = 0.3`, a 28-digit fractional addition, `1 / 3`, operator precedence, `2^2.0`, fractional powers, exact unit factors, binary/decimal data units, and absolute-zero validation.

## 4. Clock and restart model

### State

`%APPDATA%\LyfeOS\Daily\clock.json` is a strict, version-1 JSON document. Unknown versions and corrupt state are errors; Daily never silently replaces them with an empty clock. Writes use a temporary file in the same directory, `sync_all`, and atomic replacement. Linux uses `rename`; Windows uses `MoveFileExW` with replace and write-through flags.

| Item | Default and persisted representation |
|---|---|
| Timers | Multiple one-shot timers; 1 ms to 365 days; labels limited to 128 non-control characters. Running timers store absolute Unix-millisecond deadlines; paused timers store remaining milliseconds; completed timers remain visible. |
| Alarms | Multiple one-shot alarms with absolute Unix-millisecond deadlines and a persisted `fired` flag. Past times are rejected at creation. |
| Stopwatch | One stopwatch with accumulated milliseconds and an optional start timestamp. Start, pause, reset, and elapsed state survive reload. |
| IDs | A persisted monotonic ID shared by timers and alarms; exhaustion and duplicates are rejected. |
| Tick | The Win32 shell checks once per second. A no-op tick does not rewrite the JSON file. |

### Notifications

Every due timer and alarm is submitted to the existing `notifications-core` `Notifier`; Daily has no parallel toast implementation.

- Source: `daily`.
- Timer: `Warning`, title `Timer finished`.
- Alarm: `Critical`, title `Alarm`.
- Deduplication keys: `daily-timer-<id>` and `daily-alarm-<id>`.
- Shared enabled/source/severity, quiet-hours, gaming/full-screen, rate-limit, history, and Windows Do Not Disturb policy still applies. In the shared defaults, critical alarms break through quiet hours/gaming, but away/first-hour quiet states remain silent.
- A backend failure leaves the item pending for retry. Other policy outcomes are recorded by Notifications-core and count as handled.
- No action buttons are added. The shared toast activation receiver is not implemented in this change; only delivery is in scope.

### Restart limitation — deliberate, not hidden

The Notifications design records that desktop Win32 apps cannot schedule toasts. Daily therefore does **not** claim system alarm scheduling:

1. Deadlines and fired state survive process exit and reboot.
2. While Daily is closed, no timer or alarm can fire.
3. On the next launch, every overdue, unfinished item is submitted immediately through Notifications-core.
4. No autostart, resident service, or registry entry is added to disguise that limitation.
5. Delivery is at least once: a crash after Windows accepts a toast but before `clock.json` is replaced can produce a duplicate on restart.

Windows date/time input such as `2030-01-02T03:04` is converted from local time with `TzSpecificLocalTimeToSystemTime`; `@<unix-ms>` bypasses local conversion. The non-Windows headless parser interprets the same civil format as UTC. DST gaps, ambiguous times, and time-zone changes require owner testing.

## 5. Sticky notes and Notepad compatibility

Default root: `%USERPROFILE%\Documents\LyfeOS Notes\Sticky Notes`. This is a subfolder of Notepad's default `%USERPROFILE%\Documents\LyfeOS Notes` vault. Notepad recursively indexes `.md` and `.markdown`, so no database, export, or proprietary format is needed. An integration test opens the real Notepad `Vault`, reads a Daily note through `read_note`, rebuilds the index, and verifies deleted/trash notes are not indexed.

| Area | Decision |
|---|---|
| Format | UTF-8 plain Markdown, `.md` or `.markdown`, maximum 1 MiB. The first level-1 heading supplies the display title; otherwise the file stem is used. |
| Layout | One folder, no subdirectories. Hidden files and symlinks are skipped/rejected. |
| Names | Titles are limited to 80 characters and converted to readable Unicode slugs. Invalid Windows characters and reserved device names are rejected/escaped. Collisions add `-2`, `-3`, and so on. |
| Create | Temp file + `sync_all` + same-volume hard-link publication, which fails rather than overwrite on a race. File systems without hard-link support return an explicit error. |
| Save | Explicit save only; temp file + `sync_all` + atomic replacement. `save` requires an existing note, so it cannot accidentally create an arbitrary path. |
| Paths | One normal file name only. Absolute paths, drive paths, both separator types, parent components, control/invalid characters, hidden files, reserved names, and traversal are rejected on every host. |
| Delete | Moves the file into `.trash` inside the sticky-note root, adding a suffix on collision. Notepad ignores that hidden directory. Restore is a manual move back; trash is not securely erased and is never auto-emptied. |
| External edits | There is no watcher or three-way merge. `save` re-opens the file and then explicitly replaces it; a concurrent external edit can be overwritten. The thin shell prompts before closing with unsaved editor changes. |

## 6. Win32 and visual design

The interim shell deliberately uses a command field, a multiline Markdown editor, a read-only output pane, and Calculator/Clock/Notes/Run buttons rather than duplicating core logic in a large widget layer. Standard Edit/Button controls provide keyboard operation and system high-contrast behavior. The shell calls `SetProcessDpiAwarenessContext` and lays out from `GetDpiForWindow`.

The window background uses the shared dark design-token color. Surfaces are solid; there is no glass, blur, shader, animation, or continuous rendering. The once-per-second callback checks clock state and updates output only when there is something to report. Standard system control colors are retained instead of owner-drawing over high-contrast themes.

CLI `note save` reads Markdown from stdin and refuses empty input so a headless invocation cannot accidentally erase a note; `note new` uses the default heading. Non-Windows CLI `tick` is rejected rather than allowing a fake backend to mark an alarm delivered.

Not implemented or not verified: a calculator keypad, rich Markdown preview, toast activation, Narrator announcements, IME behavior, focus appearance, 100/200% DPI inspection, reduced-motion inspection, screenshots, and measured idle CPU/working set. These remain owner-test items, not claims.

## 7. Safety and reversibility

Daily writes only per-user clock state and the selected notes folder. It has no network, telemetry, cloud, Python, elevation, service, autostart, shell, security-setting, or default-app behavior. It does not write the Notifications AUMID; Setup must register `LyfeOS.Notifications` separately and reversibly before toast delivery can work.

Rollback is to close Daily, remove the installed binary through the future Setup module, and optionally remove `%APPDATA%\LyfeOS\Daily` and the user's `Sticky Notes` folder after backup. Daily never deletes those locations itself. No unrelated files are touched.

## 8. Dependencies and verification

Direct third-party dependencies are `rust_decimal` 1.43.0 (MIT), `serde` 1.0.230, and `serde_json` 1.0.157 (MIT OR Apache-2.0), plus the existing Windows-only Notifications dependency graph. Notepad is a dev-dependency for the real vault compatibility test. Exact source revisions, all 33 activated third-party packages, first-party path crates, licenses, and reproduction commands are in [apps/daily/SBOM.md](../../apps/daily/SBOM.md). `cargo-deny` and `cargo-audit` were unavailable; no advisory-scan pass is claimed.

Commands run on Linux x86_64 with Rust 1.100.1:

```sh
cd apps/daily
cargo fmt -p daily -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo check --locked --all-targets --all-features --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings
```

Result: 32 tests passed (7 app, 10 calculator, 8 clock, 7 notes), both clippy passes clean, formatting clean, and MSVC compile-check clean. **The MSVC commands cross-compile-check from Linux; they did not build or run a Windows binary. Nothing ran on Windows.**
