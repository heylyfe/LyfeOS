# Clock owner test (Windows 11 PC)

**STATUS: NOT RUN. Nothing here has been tried on Windows.** Linux tests and MSVC compile checks do not prove the window, world-zone detection, restart behavior, DPI, high contrast, or Notifications delivery.

Run manually as a normal user. Back up real data and use only unique test labels/zones. No administrator rights are needed.

## Prepare

1. Close Clock and the old combined Daily app. Back up `%APPDATA%\LyfeOS\Daily\clock.json` and `world-clocks.json` if present.
2. Build and launch:

   ```powershell
   cargo build --locked --release --manifest-path apps/clock/Cargo.toml
   & (Resolve-Path "apps/clock/target/release/clock.exe")
   ```

3. Expected: one Clock window with its original icon, solid surfaces, no admin/network prompt, and no Calculator/Notes/Calendar controls.

## Functional steps

1. Choose **Timer 5m** or run `timer start 1m clock-owner-test`. Record its id and absolute deadline. Close and reopen Clock before the deadline; expected: the same id/deadline, not a restarted duration.
2. Leave Clock open until the deadline if you agreed to wait. Expected: at most one completion notification through Notifications, subject to policy, and completed status. Close Clock before another test deadline; expected limitation: nothing fires while closed.
3. Choose **Watch start**, wait briefly, **Watch pause**, and read the display. Restart Clock; expected: the accumulated value remains. Test `stopwatch reset`.
4. With Setup's existing per-user `LyfeOS.Notifications` AUMID registered, choose **Alarm +5m** or create a two-minute test alarm. Expected: one Notifications-core alarm while Clock remains open and no duplicate after restart. If registration is absent, mark toast steps blocked rather than passed.
5. Choose **World clocks**. Expected: UTC, Asia/Tokyo, and America/New_York with correct current offsets. Run `world add Europe/London`, restart, and verify it persists in `world-clocks.json`. Run `world remove Europe/London` and verify it disappears. Test an invalid zone; expected: a visible error and no file change.
6. At 100%/200% DPI and in light/dark/high contrast, check every button, the command field, output, focus ring, and original icon. Expected: readable solid surfaces, the shiori on Status or World clocks according to the active view without covering text, and no clipping, glass, blur, or animation.

## Cleanup

Close Clock. Remove only the test timer/alarm by id or restore the backed-up `clock.json` and `world-clocks.json` while Clock is closed. Remove the owner-built executable through normal per-user cleanup. Record commit, Windows build, steps run/not run, actual toast behavior, theme/DPI findings, and cleanup confirmation. Unrun steps remain **not verified**.
