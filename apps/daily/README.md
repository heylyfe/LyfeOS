# Daily

Offline calculator, persistent clock, and Markdown sticky notes for Windows 11. Rust-first, per-user only, with a tested headless core and a thin Win32 front-end.

**Nothing has run on Windows yet.** Linux tests and MSVC cross-compile-checks do not validate the window, local time zone behavior, or toast delivery. See [the design](../../docs/daily/DESIGN.md) and [owner test](../../docs/daily/OWNER-TEST.md).

## Run

```powershell
cargo build --locked --release
.\target\release\daily.exe
```

The window has Calculator, Clock, Notes, and Run buttons, a command field, a Markdown editor, and an output pane. `help` lists commands. Examples:

```text
calc 0.1 + 0.2
sci sqrt(9) + 2^3
convert length 10 km mi
convert data 1 KiB B
convert temperature 32 F C
timer start 1h30m tea
timer pause 1
stopwatch start
stopwatch pause
alarm add 2030-01-02T03:04 stretch
status
note new Idea
note list
note open Idea.md
note save Idea.md
note delete Idea.md
```

`note new` and `note save` use the Markdown editor. Alarm times use local Windows time; `@<unix-ms>` selects an absolute timestamp. Durations accept `500ms`, `30s`, `5m`, `2h`, `1d`, and compound values such as `1h30m`; a bare number means seconds.

The same commands work as headless CLI arguments, except CLI `note save` reads Markdown from stdin and refuses empty input; `note new` creates the default heading. Non-Windows builds expose the core for tests with fake backends, reject CLI `tick`, and do not provide OS notification delivery.

## Defaults and limits

- Standard arithmetic uses exact base-10 decimal arithmetic within `rust_decimal` range. Scientific functions are approximate and use radians.
- Conversions cover length, mass, temperature, time, data, speed, and US/metric volume. **No currency conversion, rates, or network access.**
- Timers and alarms are one-shot. One stopwatch is provided. Timer maximum is 365 days.
- Clock state is `%APPDATA%\LyfeOS\Daily\clock.json`; writes are atomic and corrupt state is rejected rather than silently reset.
- Alarms and timers use `notifications-core`. Daily does not register the required `LyfeOS.Notifications` AUMID; Setup must do that per user before toast testing.
- Daily must be running to check deadlines. There is no autostart or background service. Missed alarms fire on the next launch, not while the app is closed.
- Notes are UTF-8 Markdown files in `%USERPROFILE%\Documents\LyfeOS Notes\Sticky Notes`, inside Notepad's default vault. Deleted notes move to the hidden `.trash` subfolder for manual recovery.
- No Python, cloud, telemetry, admin features, registry writes, default-app changes, or binaries in Git.

Exact dependencies and upstream revisions are in [SBOM.md](SBOM.md).
