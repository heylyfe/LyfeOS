# Daily apps and Launcher owner test (Windows 11 PC)

**STATUS: NOT RUN. Nothing here has been tried on Windows.** Complete the app-specific procedures first:

1. [Calculator](../calculator/OWNER-TEST.md)
2. [Clock](../clock/OWNER-TEST.md)
3. [Notes](../notes/OWNER-TEST.md)
4. [Calendar](../calendar/OWNER-TEST.md)

Then perform these shared Setup and Launcher checks manually as a normal user. Use dedicated test data and back up `%APPDATA%\LyfeOS\Daily` and the sticky-note vault before starting.

## Setup components

1. Install `calculator`, `clock`, `notes`, and `calendar` independently through the normal per-user Setup test process.
2. Expected: four separate Start Menu entries and stable paths under `%LOCALAPPDATA%\Programs\LyfeOS\<id>\launch.exe`. Each starts only its own window and original icon.
3. Inspect each `setup-component.json`: `features` is empty. Expected: no startup, context-menu, OpenWith, admin, or machine-wide integration was requested. Any HKCU change is limited to Setup's existing reversible per-user mechanism.
4. Uninstall one component and verify the other three still launch and existing data remains. Reinstall it for the Launcher checks.

## Launcher quick actions

1. Enter `calc 0.1+0.2` and `sci sqrt(9)`. Expected: inline `0.3` and `3`; Enter performs no file write and does not require Calculator to be installed.
2. Close Clock and the legacy combined Daily app, enter `timer 2m daily-split-owner-test`, and press Enter. Expected: the timer is saved in the existing `clock.json` and Clock opens through `clock\launch.exe`. With Clock open, repeat with a different label; expected: the running-window guard refuses the write and explicitly says no timer was created. If the legacy app is still installed, close Clock, open that app, and verify the same refusal with a third label; otherwise mark the legacy check not tested.
3. Enter `note daily split owner test`. Expected: an inline filename and a plain file in the existing sticky-note vault. No note text appears in Launcher recents. Open the file in Notes and verify it.
4. Create a current-day event and alarm. Expected: Launcher's empty query shows both through `TodayProvider`; typing each exact title/label returns its ranked result. Event activation opens `calendar\launch.exe`; alarm activation opens `clock\launch.exe`. Neither opens an ICS file or executes a command.
5. Close Calendar and Clock. Expected: Launcher can still read today's files but delivers no reminder itself. Reopen each app to resume its own notifications.
6. Back up and corrupt only disposable shared data. Expected: a visible `Daily unavailable` fallback while ordinary app search continues. Restore the backup afterward.

## Appearance and rollback

Test light/dark/high contrast and 100%/200% DPI across all four apps and Launcher. Expected: shared `UiTheme` colors, solid surfaces, original icons, readable text, visible focus, the active-view shiori without covered labels, no glass/blur/animation, and no clipped controls. Record actual Narrator and keyboard behavior; no result is pre-claimed.

Close all four apps and Launcher. Uninstall the test components through Setup and restore only the backed-up test data. Verify existing notes, events, timers, and alarms were not deleted by the split. Record commit, Windows build, PC hardware, steps run/not run, exact failures, and cleanup confirmation. Unrun steps remain **not verified**.
