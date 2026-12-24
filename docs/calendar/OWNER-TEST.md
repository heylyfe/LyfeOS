# Calendar owner test (Windows 11 PC)

**STATUS: NOT RUN. Nothing here has been tried on Windows.** Linux tests and MSVC compile checks do not prove grid rendering, keyboard/focus behavior, zone detection, DST behavior, DPI, high contrast, ICS handling, Launcher activation, or toast delivery.

Run manually as a normal user with dedicated test events. Back up `%APPDATA%\LyfeOS\Daily\calendar` and `calendar-reminders.json` before starting.

## Build and views

```powershell
cargo build --locked --release --manifest-path apps/calendar/Cargo.toml
& (Resolve-Path "apps/calendar/target/release/calendar.exe")
```

1. Expected: one Calendar window with its original icon and no other Daily tool.
2. Choose **Month**. Expected: six Monday-first rows and 42 clickable day buttons, with adjacent-month days muted. Choose **Week** and run `calendar week 2026-01-31`; expected: one Monday-first row from January 26 through February 1, with all seven days visible. **Today** shows the current week focused on today.
3. Click several days, including an outside-month day. Expected: only the selected day's details appear below the grid; its border and non-overlapping shiori move, and today retains its accent fill. Tab to a day and press Enter and Space; expected: the same selection works without a mouse. Inspect Narrator's button name if available; expected: full ISO date and exact event count.
4. Press **Add event**, type `dentist tomorrow 3pm` and press Enter. Expected: the notice names tomorrow's date, 15:00 to 16:00, and a dot appears. Type `party tomorrow`; expected: an event marked `All day`. Import a birthday or holiday `.ics` file; expected: its days show `All day`.
5. Run `event add 2026-01-15T10:00 2026-01-15T11:00 UTC Calendar owner test`. Record the UID. Expected: `%APPDATA%\LyfeOS\Daily\calendar\events\<UID>.ics` is readable UTF-8 ICS. Run `calendar week 2026-01-12` and `calendar month 2026-01`; expected: CLI text agendas still contain the event, and the graphical grids show a dot on January 15. Add a second event that day; expected: two dots and an accessible name ending in `2 events`.
6. Run `event repeat <UID> WEEKLY 2`. Expected: January 15 and 29 have dots, not January 22. Restart Calendar and verify the event, recurrence, dots, and selected-day details remain.

## ICS, zones, and reminders

1. Choose **Export ICS**, enter a disposable path, and inspect the VCALENDAR. Choose **Import ICS** on the same file; expected: the duplicate is skipped without overwriting the original.
2. Run `event add 2026-03-08T02:30 2026-03-08T03:30 America/New_York Nonexistent test`. Expected: a clear nonexistent-local-time error and no event file.
3. Import a daily 01:30 `America/New_York` event across March 7–10, 2026. Expected: 01:30 local remains constant while the UTC offset changes after DST.
4. With Setup's existing per-user `LyfeOS.Notifications` AUMID registered, create an event two minutes ahead and run `event reminder <UID> 1`. Expected: one reminder while Calendar is open and no duplicate after restart. Create another one, close Calendar, and wait. Expected: Windows shows it once, about 3 seconds late, and reopening Calendar says it went off while closed instead of showing it again.
5. Open Launcher and inspect today's event. Expected: activation opens Calendar's stable Setup `launch.exe`, not the ICS file. An alarm result opens Clock instead.
6. Test 100%/200% DPI and light/dark/high contrast. Expected: readable solid day cells and selected-day details, themed command/output controls, at least 48 px day-button height, visible 2 px focus rings, today/selected states that do not rely on colour alone, event dots that do not cover labels, and one non-overlapping selected-day shiori. No clipping, glass, blur, or animation is expected; record any deficiency.

## The taskbar clock (about 15 minutes, no game open)

This loads code into the taskbar. Read both risks in Settings first, and do not start a game with anti-cheat before step 3 is done.

1. Run `calendar flyout`. Expected: a small calendar in the corner beside the clock, with round corners and the keyboard in its text line. Add `dentist tomorrow 3pm`. Click the desktop; expected: it closes. Open it again and press Esc.
2. In Settings, **Desktop and taskbar**, turn on **Open my Calendar from the clock**. Expected: it says "This needs Windhawk. Download it?" and names both risks. Press **Not now**; expected: it stays off. Turn it on again, click the dimmed part (nothing should happen), then press **Accept and download**. Expected: a WinGet window and one permission prompt.
3. Do step 2 there. Then start a game without anti-cheat and look in Process Explorer whether `windhawk.dll` is in it. Expected: no.
4. Do step 3 there, and click the clock. Expected: the small calendar, and not Windows' own. Click the clock again; expected: it closes and stays closed. Write down how long it takes to open, and any compile error.
5. Press the bell and Windows+N. Expected: Windows' notifications. Try a second monitor and a taskbar that hides.
6. Turn the switch off and click the clock. Expected: Windows' own calendar, at once. Turn it on, sign out and in, and click again.
7. Press **Remove**. Expected: Windhawk is gone from Windows' list of apps, and the clock is Windows' own.

## Cleanup

Close Calendar and Launcher. Remove only the dedicated test ICS files/export or restore the backed-up calendar and receipts while Calendar is closed. Remove the owner-built executable through normal per-user cleanup. Record commit, Windows build, steps run/not run, actual zone/toast/Launcher behavior, and cleanup confirmation. Unrun steps remain **not verified**.
