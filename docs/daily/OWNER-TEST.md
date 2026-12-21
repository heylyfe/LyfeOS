# Daily owner test — Windows 11

**Nothing in this Daily change ran on Windows.** Linux tests and MSVC cross-compile-checks do not establish Windows behavior. The steps below are acceptance tests, not reported results. Do not mark an unrun step as a pass.

Tester: ______. Windows build: ______. Daily commit: ______. Time zone/DST status: ______. Display/DPI arrangement: ______.

## 1. Build and notification prerequisite

1. On a physical Windows 11 x64 PC, open a terminal in `apps/daily` and run:

   ```powershell
   cargo test --locked --all-targets
   cargo build --locked --release
   .\target\release\daily.exe --help
   .\target\release\daily.exe
   ```

2. Confirm no admin prompt, network prompt, browser, service, autostart entry, or second process appears.
3. Confirm Setup has registered the existing per-user AUMID `LyfeOS.Notifications`. Daily deliberately does not register it. If it is not registered, mark toast steps **blocked** and record the delivery error; do not hand-edit the registry as part of this test.
4. Confirm the window uses solid surfaces with no glass or blur and that Calculator, Clock, Notes, Run, the command field, Markdown editor, and output pane are reachable by keyboard.

Expected: clear build/run behavior and an explicit notification-registration blocker if Setup has not done its part. Actual: ______.

## 2. Calculator precision and errors

Enter each command and record the actual output:

| Command | Expected |
|---|---|
| `calc 0.1 + 0.2` | `0.3` |
| `calc 0.1234567890123456789012345678 + 0.0000000000000000000000000001` | `0.1234567890123456789012345679` |
| `calc 1 / 3` | `0.3333333333333333333333333333` |
| `calc 2 + 3 * 4` | `14` |
| `sci -2^2` | `-4` |
| `sci 2^3^2` | `512` |
| `sci 2^2.0` | `4` |
| `sci sqrt(9)` | `3` |
| `sci max(2, 7) + min(3, 4)` | `10` |
| `calc sqrt(4)` | Clear scientific-mode error |
| `calc 1 / 0` | Clear division-by-zero error |
| `sci sqrt(-1)` | Clear domain error |

Also try a 257-character expression, deeply nested parentheses, non-ASCII operators, and an incomplete expression. Expected: bounded, readable errors and no crash or subprocess. Actual: ______.

## 3. Offline conversions

Verify:

- `convert length 12 in ft` → `1`.
- `convert mass 1 lb oz` → `16`.
- `convert time 1.5 h min` → `90`.
- `convert data 1 KB B` → `1000`; `convert data 1 KiB B` → `1024`.
- `convert speed 36 km/h m/s` → `10`.
- `convert volume 1 us-gallon l` → `3.785411784`.
- `convert temperature 32 F C` → `0`; `convert temperature 0 C K` → `273.15`.
- `convert temperature -300 C K`, unknown units, and `convert currency 1 USD EUR` produce clear errors.

Disconnect network or use an offline test session and repeat several conversions. Expected: identical results and no network request. Actual: ______.

## 4. Timer and stopwatch persistence

1. Run `timer start 2m persistence-test`, then `status`. Record the ID.
2. Close Daily before the deadline and reopen it. Expected: the same timer and deadline remain; it does not restart from two minutes.
3. Pause with `timer pause <id>`, wait, and check `status`. Expected: remaining time does not decrease while paused. Reopen and verify the paused state survives.
4. Resume with `timer resume <id>` and allow it to finish while Daily is open. Expected: one `Timer finished` notification through Windows and one completed status entry. Wait another tick; expected: no duplicate.
5. Run `stopwatch start`, wait five seconds, close/reopen, and check `status`. Expected: elapsed time includes time since the original start. Pause, reopen again, and verify the paused value does not advance. Reset and verify zero.

Actual notification text, timing error, persistence result, and any duplicates: ______.

## 5. Alarm restart and missed-alarm behavior

1. Set an alarm two minutes ahead with `alarm add <local-ISO-time> restart-test`; use `status` to record its absolute `@<unix-ms>` value and ID.
2. Close Daily before the deadline. **Expected limitation:** no alarm fires while Daily is closed because there is no scheduler, service, or autostart.
3. Wait until after the deadline, reopen Daily, and keep it open for two ticks. Expected: one overdue critical notification is submitted through Notifications-core shortly after launch.
4. Close and reopen again. Expected: the fired alarm remains in status but does not notify again.
5. Set another alarm, cancel it with `alarm cancel <id>`, and verify it never fires.
6. Test `@<unix-ms>` explicitly and verify it denotes the same absolute instant across a time-zone change.

Actual: ______. If a duplicate appears after a crash, record whether it matches the documented at-least-once crash window rather than hiding it.

## 6. Notification policy and delivery failure

With Setup's AUMID registration confirmed:

1. Send a timer and alarm during ordinary active use. Expected: both appear through Windows notifications, with Daily as source.
2. Enable Windows Do Not Disturb and repeat. Expected: Windows policy remains in charge; Daily does not bypass it.
3. During shared quiet hours, compare a warning timer with a critical alarm. Expected: default shared policy makes the timer silent and allows the critical alarm to break through, except away/first-hour states.
4. Test a permitted full-screen app and the shared gaming policy. Expected: Notifications-core suppression applies; no Daily-specific override exists.
5. Revoke or break the test toast registration only through the approved Setup/test harness. Expected: the item remains pending and Daily reports a retry rather than marking it fired. Restore the registration afterward.

No notification approval action is expected. Toast body/action activation is not implemented and must not be reported as working. Actual: ______.

## 7. Local time and DST

1. Record the Windows time zone and current UTC offset. Set an alarm for a known local time and compare its persisted `@<unix-ms>` with an independent clock.
2. Change the time zone, then inspect an existing alarm. Expected: its absolute instant does not move; only local presentation changes.
3. If the owner explicitly permits DST testing, test a nonexistent spring-forward time and an ambiguous fall-back time. Expected: a clear error or documented choice, never a silent multi-hour shift.
4. Test leap day, invalid month/day, hour 24, and a past alarm.

Actual zone, offsets, ambiguous-time behavior, and errors: ______.

## 8. Sticky notes and Notepad vault

1. In Daily, put `# Shared note` and a short non-sensitive Markdown list in the editor, then run `note new Shared`.
2. Close/reopen and use `note open Shared.md`. Expected: identical UTF-8 Markdown returns.
3. Edit and run `note save Shared.md`. Close with unsaved changes and test Yes, No, and Cancel on the prompt.
4. Open `%USERPROFILE%\Documents\LyfeOS Notes` as a vault in Notepad. Expected: `Sticky Notes/Shared.md` appears and its text/wikilinks can be read without export.
5. Edit the same file in Notepad, then open it in Daily. Expected: external text is read. Save over it in Daily only after noting the documented lack of conflict detection.
6. Test a Japanese title/body, a duplicate title, a 1 MiB boundary, invalid UTF-8, and path input such as `../outside.md`, `C:\outside.md`, `folder/note.md`, and `CON.md`. Expected: Unicode round-trip, collision suffix, explicit size/format errors, and no file outside the folder.
7. Run `note delete Shared.md`. Expected: the note disappears from Daily and Notepad's index but remains under `Sticky Notes\.trash`. Restore it manually and verify it returns. Check that repeated deletes do not overwrite older trash.

Actual paths, compatibility result, prompt behavior, and errors: ______.

## 9. Keyboard, accessibility, DPI, and visual policy

With explicit owner permission on the physical PC:

1. Complete every tool using keyboard only. Record focus order, focus visibility, and whether Enter activates the intended control.
2. Run Narrator and record names/roles/states for the command field, Markdown editor, output, and four buttons. The interim shell has no custom accessible-name layer, so deficiencies are valid findings.
3. Test 100% and 200% DPI, mixed-DPI monitors, high-contrast themes, and Windows reduced-motion settings. Expected: no clipping, unreadable text, glass/blur, animation, or custom colors defeating high contrast.
4. Test IME composition in a Japanese sticky note and confirm no composition text is lost on save.
5. Minimize/hide the window and observe output. Expected: no continuous rendering; only the once-per-second clock state check continues so alarms can fire.

Actual: ______.

## 10. Idle behavior and rollback

1. Leave Daily open and idle for 60 seconds. Record CPU, private working set, handles, and disk writes from Task Manager/Resource Monitor. No numeric budget is claimed by this PR; use the measurements to set one.
2. Close Daily and verify the once-per-second callback stops with the process.
3. Back up test notes, then remove only the test binary, `%APPDATA%\LyfeOS\Daily`, and the test `Sticky Notes` folder. Expected: no Daily state remains and unrelated Notepad vault files are unchanged.
4. Remove the test AUMID only through Setup's reversible process if it was created for this test. Daily itself must not have written registry state.

Actual measurements and rollback result: ______.

## Result

Pass / fail / blocked: ______. Sanitized notes and owner-approved evidence location: ______. Do not commit binaries, personal notes, screenshots, secrets, or media. Any unrun Windows step remains **not verified**.
