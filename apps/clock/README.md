# Clock

Offline timers, a 25-minute Focus preset, one stopwatch, one-shot and weekday-repeating alarms, and persistent world clocks in an independent window. Alarms and timer completion use `notifications-core`; shared evaluation and persistence live in `daily-core`.

**Nothing has run on Windows.** Window behavior, world-zone detection, DPI, high contrast, and toast delivery need the [owner test](../../docs/clock/OWNER-TEST.md).

## Run

```powershell
cargo build --locked --release --manifest-path apps/clock/Cargo.toml
.\apps\clock\target\release\clock.exe
```

`setup-component.json` installs `clock.exe` as the independent per-user `clock` component with no optional shell features.

The window provides Timer 5m, Watch start/pause, Alarm +5m, Status, World clocks, Focus 25m, Repeat alarm, and a command field. Status is the default active view and World clocks can be selected instead; their owner-draw button carries the non-overlapping shiori. It refreshes functional status once per second only while running.

```text
timer start 1h30m tea
timer pomodoro [label]
timer focus [label]
timer pause|resume|cancel <id>
stopwatch start|pause|reset
alarm add 2030-01-02T03:04 stretch
alarm add @<unix-ms> stretch
alarm cancel <id>
alarm repeat 07:30 Mon,Wed,Fri America/New_York Stretch
world list
world add Europe/London
world remove Europe/London
status
tick
```

World clocks default to UTC, Asia/Tokyo, and America/New_York, with at most 16 zones. They are stored in `%APPDATA%\LyfeOS\Daily\world-clocks.json`. Existing timers, alarms, and stopwatch state remain in `%APPDATA%\LyfeOS\Daily\clock.json`.

Focus is one 25-minute timer, not an automatic focus/break cycle. Repeating alarms use chosen weekdays (`Mon` through `Sun`), a local `HH:MM`, and an IANA zone in the same `clock.json`; one-shot records are unchanged. Spring-forward gaps skip to the next selected weekday, fall-back ambiguity chooses the earlier instant, and missed repeats coalesce to one catch-up notification before advancing to the next future occurrence. Repeat notifications use occurrence-specific dedup keys.

Timers and alarms due in the next 30 days (at most 64) are handed to Windows as scheduled notifications, so they show with Clock closed and nothing of ours stays running. While Clock is open it shows them itself and takes back Windows' copy, which is set 3 seconds later. The next launch marks what went off and says so instead of ringing again. Windows drops a scheduled notification if the PC is off for more than about five minutes past its time. A crash between toast acceptance and the state save can duplicate a notification. Setup registers the per-user `LyfeOS.Notifications` name that Windows needs to show any of this.

No cloud, telemetry, admin features, autostart, glass, blur, or animation is used. Dependencies and licenses are in [SBOM.md](SBOM.md).
