# Clock

Offline timers, one stopwatch, one-shot alarms, and persistent world clocks in an independent window. Alarms and timer completion use `notifications-core`; shared evaluation and persistence live in `daily-core`.

**Nothing has run on Windows.** Window behavior, world-zone detection, DPI, high contrast, and toast delivery need the [owner test](../../docs/clock/OWNER-TEST.md).

## Run

```powershell
cargo build --locked --release --manifest-path apps/clock/Cargo.toml
.\apps\clock\target\release\clock.exe
```

`setup-component.json` installs `clock.exe` as the independent per-user `clock` component with no optional shell features.

The window provides Timer 5m, Watch start/pause, Alarm +5m, Status, World clocks, and a command field. Status is the default active view and World clocks can be selected instead; their owner-draw button carries the non-overlapping shiori. It refreshes functional status once per second only while running.

```text
timer start 1h30m tea
timer pause|resume|cancel <id>
stopwatch start|pause|reset
alarm add 2030-01-02T03:04 stretch
alarm add @<unix-ms> stretch
alarm cancel <id>
world list
world add Europe/London
world remove Europe/London
status
tick
```

World clocks default to UTC, Asia/Tokyo, and America/New_York, with at most 16 zones. They are stored in `%APPDATA%\LyfeOS\Daily\world-clocks.json`. Existing timers, alarms, and stopwatch state remain in `%APPDATA%\LyfeOS\Daily\clock.json`.

Notifications are not scheduled by Windows: nothing fires while Clock is closed. Overdue unfinished items are submitted on the next launch, and a crash between toast acceptance and the state save can duplicate a notification. Setup must separately register the existing per-user `LyfeOS.Notifications` AUMID before toast testing.

No cloud, telemetry, admin features, autostart, glass, blur, or animation is used. Dependencies and licenses are in [SBOM.md](SBOM.md).
