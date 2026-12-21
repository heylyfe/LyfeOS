# Calendar owner test (Windows 11 PC)

**STATUS: NOT RUN. Nothing here has been tried on Windows.** Linux tests and MSVC compile checks do not prove agenda rendering, zone detection, DST behavior, DPI, high contrast, ICS handling, Launcher activation, or toast delivery.

Run manually as a normal user with dedicated test events. Back up `%APPDATA%\LyfeOS\Daily\calendar` and `calendar-reminders.json` before starting.

## Build and views

```powershell
cargo build --locked --release --manifest-path apps/calendar/Cargo.toml
& (Resolve-Path "apps/calendar/target/release/calendar.exe")
```

1. Expected: one Calendar window with its original icon and no other Daily tool.
2. Choose **Today**, **Week**, and **Month**. Expected: readable text agendas with the correct current dates, not a graphical grid.
3. Run `event add 2026-01-15T10:00 2026-01-15T11:00 UTC Calendar owner test`. Record the UID. Expected: `%APPDATA%\LyfeOS\Daily\calendar\events\<UID>.ics` is readable UTF-8 ICS. Run `calendar week 2026-01-12` and `calendar month 2026-01`; expected: the event appears in both agendas.
4. Run `event repeat <UID> WEEKLY 2`. Expected: January 15 and 29 appear, not January 22. Restart Calendar and verify the event and recurrence remain.

## ICS, zones, and reminders

1. Choose **Export ICS**, enter a disposable path, and inspect the VCALENDAR. Choose **Import ICS** on the same file; expected: the duplicate is skipped without overwriting the original.
2. Run `event add 2026-03-08T02:30 2026-03-08T03:30 America/New_York Nonexistent test`. Expected: a clear nonexistent-local-time error and no event file.
3. Import a daily 01:30 `America/New_York` event across March 7–10, 2026. Expected: 01:30 local remains constant while the UTC offset changes after DST.
4. With Setup's existing per-user `LyfeOS.Notifications` AUMID registered, create an event two minutes ahead and run `event reminder <UID> 1`. Expected: one reminder while Calendar is open and no duplicate after restart. Close Calendar before another reminder; expected limitation: nothing fires while closed.
5. Open Launcher and inspect today's event. Expected: activation opens Calendar's stable Setup `launch.exe`, not the ICS file. An alarm result opens Clock instead.
6. Test 100%/200% DPI and light/dark/high contrast. Expected: readable solid agendas, themed command/output controls, visible focus, one shiori on the active Today/Week/Month button without covered text, and no clipping, glass, blur, or animation.

## Cleanup

Close Calendar and Launcher. Remove only the dedicated test ICS files/export or restore the backed-up calendar and receipts while Calendar is closed. Remove the owner-built executable through normal per-user cleanup. Record commit, Windows build, steps run/not run, actual zone/toast/Launcher behavior, and cleanup confirmation. Unrun steps remain **not verified**.
