# Launcher owner test (Windows 11 PC)
**STATUS: NOT RUN. Nothing in this document has been tried on Windows.** The Linux headless tests and MSVC-target compile/lint checks do not prove the Win32 overlay, global hotkey, focus behavior, Search or shared today adapters, Setup discovery, accessibility, DPI, Calculator/Clock/Notes/Calendar integration, toast delivery, Screenshot hosting, JARVIS confirmation, or activation works on a physical PC.

Run these steps only with the owner's explicit permission, on the owner's PC or a genuinely isolated Windows test session, signed in as a normal user. No step needs administrator rights. Do not run GUI automation on the active desktop without separate permission. Estimated time: 60–90 minutes, excluding build time and optional timer waits. Optional JARVIS launch testing needs separate explicit approval.

Record the Windows build, PC hardware, Launcher commit, and the step number plus first error for every failure. Do not report success for steps that were not run. Do not use real notes, timers, folders, or files as test fixtures.

## Before starting

1. Close Launcher, Calculator, Clock, Notes, Calendar, the legacy combined Daily app, Screenshot, and any JARVIS test instances. Pressing the test hotkey should not interfere with an important window. Do not change IME, notification, or other app settings.
2. Back up Launcher's real config/recents and Clock's real clock. Keep the backup path; cleanup uses it. Run this in PowerShell and record the printed path:

   ```powershell
   $backup = "$env:USERPROFILE\Desktop\LyfeOS Launcher backup $(Get-Date -Format yyyyMMdd-HHmmss)"
   New-Item -ItemType Directory -Force $backup | Out-Null
   if (Test-Path "$env:APPDATA\LyfeOS\Launcher") {
       Copy-Item "$env:APPDATA\LyfeOS\Launcher" "$backup\Launcher" -Recurse
   }
   $clockFile = "$env:APPDATA\LyfeOS\Daily\clock.json"
   if (Test-Path $clockFile) { Copy-Item $clockFile "$backup\clock.json" }
   $backup
   ```

   Keep Clock and the legacy Daily app closed while the clock is backed up or restored. Do not delete or restore the real clock while either app is running.
3. Create a disposable document/JARVIS root and test file:

   ```powershell
   $testRoot = "$env:USERPROFILE\Documents\LyfeOS Launcher Test"
   New-Item -ItemType Directory -Force $testRoot | Out-Null
   Set-Content "$testRoot\launcherowner.txt" "Launcher owner test"
   ```

4. Confirm Clock, Notes, Calendar, and Screenshot were installed through Setup if those tests will be run. Timer actions also need Setup's existing per-user `LyfeOS.Notifications` AUMID registration. Do not add registry entries manually. If registration is absent, record the action initialization error and mark the affected steps blocked rather than failed or passed.
5. Build from the PR checkout. This owner-run build is separate from the agent's compile-only check:

   ```powershell
   cargo build --locked --release --manifest-path apps/launcher/Cargo.toml
   $launcher = (Resolve-Path "apps/launcher/target/release/launcher.exe").Path
   $clock = "$env:LOCALAPPDATA\Programs\LyfeOS\clock\launch.exe"
   $screenshot = "$env:LOCALAPPDATA\Programs\LyfeOS\screenshot\launch.exe"
   ```

6. Start it with `& $launcher`. Expected: no admin prompt and no Launcher window. The process waits for the hotkey. Record any console, SmartScreen, or network prompt exactly; do not bypass a security warning.

## Part A: hotkey, focus, grid, and keyboard

1. Open Notepad and leave it focused. Press `Ctrl+Space`.
   - Expected: one solid Launcher window opens on Notepad's monitor, centered in the work area. Search has a visible focus caret. There is no glass, blur, animation, taskbar replacement, or Start replacement.
2. Type `notepad`.
   - Expected: ranked results replace the grid. Arrow keys move one selection; the selected row is visible.
3. Press Esc.
   - Expected: Launcher hides and Notepad is foreground again. If Windows denies foreground restoration, record the exact behavior; do not call it a pass.
4. Press `Ctrl+Space`, clear the query, and inspect the empty grid.
   - Expected: recent items appear first, followed by alphabetized apps in a start-menu-style icon grid. Every icon has a text label.
5. Press Tab, navigate with all four arrows, then press Tab again. Press Down from the edit control.
   - Expected: focus visibly alternates between search and results; Down enters the result list; no focus loops or unexpected window openings occur.
6. Press `Ctrl+Space` to open Launcher, then click Notepad without selecting an item.
   - Expected: Launcher hides on focus loss and does not pull focus back or reopen by itself.
7. Press `Ctrl+Space`, then press it again.
   - Expected: the second explicit hotkey press hides Launcher.
8. Open Launcher and press Ctrl+Q. Press `Ctrl+Space` again.
   - Expected: Launcher exits, unregisters the hotkey, and nothing opens. Restart with `& $launcher`, open it, and use Alt+F4; expected: the same clean exit.
9. Start two instances with `& $launcher` twice.
   - Expected: one hotkey owner; the second explicit launch shows the existing window rather than creating a competing window.

## Part B: apps, files, Setup stable launchers, Workspaces, and JARVIS entry points

1. With Launcher open, search for a known Start Menu app such as Calculator.
   - Expected: the app appears with its original Launcher icon kind, not an asset copied from the app. Enter opens it once. Record any shortcut type that does not appear.
2. Search for `launcherowner`.
   - Expected: `launcherowner.txt` appears from the bounded local file search. Enter opens it with its normal Windows association. No command window or elevated process appears.
3. Test a disposable Setup-layout app. Verify `$root` below is exactly the new test folder before running these commands:

   ```powershell
   $root = "$env:LOCALAPPDATA\Programs\LyfeOS\launcher-owner-test"
   $release = "a" * 64
   $bin = "$root\releases\$release\payload\bin"
   New-Item -ItemType Directory -Force $bin | Out-Null
   Copy-Item "$env:SystemRoot\System32\notepad.exe" "$root\launch.exe"
   Copy-Item "$env:SystemRoot\System32\notepad.exe" "$bin\notepad.exe"
   Set-Content "$root\launch.json" '{"exe":"bin/notepad.exe"}'
   $current = @{ format = "app-current-v1"; release = $release } | ConvertTo-Json -Compress
   Set-Content "$root\current.json" $current
   ```

4. Reopen Launcher and search for `Launcher Owner Test`.
   - Expected: the fixture appears as a LyfeOS app and Enter opens Notepad through the stable `launch.exe`.
5. Close Launcher with Ctrl+Q. Create a second active release and reopen Launcher:

   ```powershell
   $release = "b" * 64
   $bin = "$root\releases\$release\payload\bin"
   New-Item -ItemType Directory -Force $bin | Out-Null
   Copy-Item "$env:SystemRoot\System32\notepad.exe" "$bin\notepad.exe"
   $current = @{ format = "app-current-v1"; release = $release } | ConvertTo-Json -Compress
   Set-Content "$root\current.json" $current
   ```

   - Expected: the same item still opens through `<id>\launch.exe`; no release id is cached in Launcher's config.
6. Ctrl+Q, delete only the disposable fixture, then reopen Launcher.
   - Expected: the fixture and its recent item disappear. Its recent target no longer exists.

   ```powershell
   $root = "$env:LOCALAPPDATA\Programs\LyfeOS\launcher-owner-test"
   if ($root -eq "$env:LOCALAPPDATA\Programs\LyfeOS\launcher-owner-test") {
       Remove-Item -Recurse -Force -LiteralPath $root
   }
   ```

7. If Workspaces is installed by Setup, search for `Workspaces` and activate it. Record what the installed entry point actually does.
   - Expected boundary: Launcher opens the stable app entry point only. Saved layouts are not listed or applied by Launcher. If Workspaces is not installed, mark this **not tested**.
8. If JARVIS is installed by Setup, search for `JARVIS` and activate it. Record the actual entry-point behavior.
   - Expected boundary: this is only the app entry point, not the `ask JARVIS:` Core action tested below. Launcher does not enable voice, live mode, models, microphones, or Full Access. If JARVIS is not installed, mark the entry-point step **not tested**; the headless Core action can still be tested as below.

## Part C: quick actions

### C1. Calculator

1. Open Launcher and enter each query, recording the exact result:
   - `2+2` → inline `= 4`.
   - `2^3` → inline `= 8` using the Scientific fallback.
   - `sci sqrt(9)` → inline `= 3`.
   - `calc 1/0` → inline Calculator error, not a crash or a file/app result.
2. Press Enter on an answer.
   - Expected: nothing else opens and the answer remains available. Clear the query and confirm no Calculator quick action appears in recents.

### C1b. Windows and sound

1. Open Notepad and a browser, type part of a tab title, press Enter. Expected: that window comes to the front, also when it was minimized.
2. Type `mute ` and the name of an app that is playing. Expected: only that app goes silent and Launcher closes. `unmute` brings it back.
3. Type unsaved text in Notepad, then `close notepad` in Launcher. Expected: Notepad asks before closing.

### C2. Notes quick action

1. Enter `note LyfeOS Launcher owner test 7d8702` and press Enter.
   - Expected: one inline result reports the created relative filename. Record that filename exactly; it may have a numeric suffix if a collision was correctly avoided.
2. Verify the file exists under `%USERPROFILE%\Documents\LyfeOS Notes\Sticky Notes` and contains only the entered note text. Do not choose an existing real note.
3. Inspect `%APPDATA%\LyfeOS\Launcher\recents.json` if present.
   - Expected: no `action:` entry and no copy of the note prompt/text. The intentional note file itself is not a recent-history leak.
4. Leave the note in place until cleanup so the exact created file can be removed safely.

### C3. Clock timer and running-window guard

1. If Clock is installed, start it with `& $clock` and leave its window open. In Launcher enter `timer 2m launcher-owner-open-7d8702` and press Enter.
   - Expected: an error says to close Clock and explicitly says no timer was created. Verify the unique label is absent from `%APPDATA%\LyfeOS\Daily\clock.json`. If the timer was created, stop the test and record the data-safety failure.
2. Close Clock completely and confirm its window/process is gone. Do not reopen it until the next step finishes. Enter `timer 2m launcher-owner-7d8702` and press Enter.
   - Expected: Clock opens through its stable Setup launcher and shows the new timer with the same absolute deadline. The label/deadline is in Clock's clock file, not Launcher recents.
3. If Clock instead reports an open failure after the save, expected behavior is a warning that the timer **was already created**. Do not enter the timer again. Record the exact error and open Clock manually once to verify the saved timer.
4. Close and reopen Clock before the deadline.
   - Expected: the same timer/id/deadline remains; it does not restart from two minutes.
5. Leave Clock open until the deadline if the owner agreed to the wait.
   - Expected: at most one timer completion notification, subject to Windows/Clock quiet-hour policy, and one completed status. Record actual toast behavior, including silence; no delivery success is currently claimed. If Clock is closed, no timer can fire.

### C4. Screenshot

1. If Screenshot is installed, enter exact `shot` and press Enter.
   - Expected: Screenshot's Setup host opens once. No capture occurs until the owner uses Screenshot's own capture control. `shot` does not appear in recents.
2. If Screenshot is not installed, expected behavior is an inline “Screenshot is not installed” item. Mark host testing **not tested**; do not install anything solely for this test without separate permission.

### C5. JARVIS Core: default deny, write confirmation, and optional launch

1. Start with the default test config: `jarvis_allow_roots: []`, `jarvis_enable_write: false`, and `jarvis_enable_launch: false`. Restart Launcher after any config change.
2. Enter `ask JARVIS: help` and press Enter.
   - Expected: an inline JARVIS response appears; the query clears without an extra requery, and focus returns to the search box. No model download, microphone, cloud prompt, or file change occurs.
3. Enter `ask JARVIS: create folder <testRoot>\default-denied`, using the actual disposable path, and press Enter.
   - Expected: Core refuses the disabled write and `<testRoot>\default-denied` does not exist. Do not enable Full Access or broaden the root to work around the refusal.
4. Only after the default-deny check, stop Launcher and write this test config. Restart Launcher afterward:

   ```powershell
   @{
       hotkey = "Ctrl+Space"
       jarvis_allow_roots = @($testRoot)
       jarvis_enable_write = $true
       jarvis_enable_launch = $false
   } | ConvertTo-Json | Set-Content "$env:APPDATA\LyfeOS\Launcher\config.json"
   ```

5. Enter `ask JARVIS: create folder <testRoot>\jarvis-denied` and press Enter.
   - Expected: a pending response plus clickable Yes/No items; the folder does not yet exist. Type `no` or `non` and press Enter. Expected: a Refused response and still no folder.
6. Repeat the request for `<testRoot>\jarvis-approved`. Before the Core timeout, type `yes` or `oui`, or click Yes.
   - Expected: one completed Core response and exactly one new folder. Record the response and verification text. Denial/approval prompts and responses must not appear in Launcher recents.
7. Optional pending-focus check: request another disposable folder, press Esc before answering, reopen within the Core timeout, and answer No.
   - Expected: Esc hides rather than approves; the pending Core turn can still be denied. After the timeout, a stale confirmation should fail without creating the folder. Record the actual timeout behavior.
8. With `jarvis_enable_launch` still false, ask `ask JARVIS: open <testRoot>\launcherowner.txt`.
   - Expected: permission refusal and no newly opened file. This verifies the default launch boundary even though write is enabled.
9. **Skip this step unless the owner separately approves launch testing.** Stop Launcher, set `jarvis_enable_launch` to `true` in the same test config, and restart. Ask to open the disposable text file; answer No first and verify nothing opens. Repeat and answer Yes only for that exact disposable path.
   - Expected: one user-level open through JARVIS Core's native launcher, with Core's honest verification result. No admin prompt or arbitrary parameters. Restore `jarvis_enable_launch` to `false` immediately afterward and restart Launcher. Never enable Full Access for this test.

## Part D: recents and configuration

1. Restore a minimal default test config before these steps. Activate the disposable text file successfully, hide Launcher, and reopen with an empty query.
   - Expected: the file is the first recent item. `%APPDATA%\LyfeOS\Launcher\recents.json` contains format `launcher-recents-v1` and no query text, note text, timer label, JARVIS prompt, or telemetry.
2. Activate the same item again.
   - Expected: one entry moves to the front; no duplicate id is created.
3. Run `& $launcher --clear-recents` and reopen Launcher.
   - Expected: recent items are gone; apps remain. The command exits without registering a hotkey.
4. Stop Launcher. Set `"hotkey": "Ctrl+Alt+L"` in the test config, restart, and try both shortcuts.
   - Expected: `Ctrl+Alt+L` opens Launcher; the old `Ctrl+Space` no longer does.
5. Set `"hotkey": "Alt+Space"` and restart.
   - Expected: startup reports that the shortcut is reserved and does not register it. Restore `Ctrl+Space` or `Ctrl+Alt+L` afterward.
6. Test `recent_limit: 0`, an unknown JSON field, an invalid hotkey, a relative JARVIS root, and more than 16 roots.
   - Expected: zero disables new recents; unknown fields, invalid hotkeys, relative roots, and excessive roots fail visibly rather than being silently accepted.
7. If an IME or another app uses `Ctrl+Space`, record the conflict and use a custom hotkey. Do not disable the IME or change another app's settings for this test.

## Part E: accessibility, DPI, and idle behavior

1. Start Narrator with the owner's permission. Open Launcher and navigate search, ordinary results, and action results using only the keyboard.
   - Record the announced control types, item names, selection changes, and whether grid/report/action-result changes are understandable. No Narrator result is currently claimed.
2. Enable a Windows high-contrast theme while Launcher is open, then disable it.
   - Expected: text and surfaces follow system colors in high contrast and return to the solid palette afterward. Text remains readable; no blur appears.
3. Test 100% and 200% DPI, and move Launcher between monitors if available.
   - Expected: the window stays inside the work area, fonts and controls scale, columns do not clip, and focus stays within Launcher. Record clipping or focus jumps exactly.
4. Turn Windows animation effects off only if the owner already intended to change that setting; otherwise skip it.
   - Expected: behavior is unchanged because Launcher has no animation.
5. Leave Launcher hidden for 60 seconds while watching Task Manager.
   - Expected: no visible window, recurring rendering, or query activity. Clock may have its own legitimate one-second tick while open; measure the processes separately. Record CPU and working-set observations as measurements, not estimates.
6. If the owner wants performance evidence, measure cold open and input-to-paint over at least 20 repeated runs on the named PC, including variance and working set. Do not compare these numbers with another PC or claim a gaming/anti-cheat result.

## Part F: shared today results

Follow the Launcher steps in [the shared owner test](../daily/OWNER-TEST.md#launcher-quick-actions) with dedicated test data. They cover current-zone events and alarms, empty-query and typed ranking, separate Calendar/Clock activation, corrupt-data fallback, read-only behavior while those apps are closed, keyboard/Narrator names, DPI, and high contrast. Launcher must not deliver reminders or open an ICS file. Record actual titles, subtitles, activation behavior, and failures here; an unrun step remains **not verified**.

## Cleanup and rollback

1. Press Ctrl+Q or Alt+F4 and confirm `launcher.exe` is no longer running. Close Clock and the legacy Daily app before restoring the clock. Close any apps opened by the tests.
2. Run `& $launcher --clear-recents` if a recent-history test remains.
3. Delete the disposable document/JARVIS root and confirm the Setup fixture under `launcher-owner-test` is gone:

   ```powershell
   Remove-Item -Recurse -Force -LiteralPath "$env:USERPROFILE\Documents\LyfeOS Launcher Test"
   ```

4. Remove only the exact note created in C2. Enter the relative filename reported by Launcher; the check below refuses paths outside the expected note root and names outside the unique test prefix:

   ```powershell
   $notesRoot = "$env:USERPROFILE\Documents\LyfeOS Notes\Sticky Notes"
   $noteLeaf = Read-Host "Exact relative test note filename"
   if ($noteLeaf -like "LyfeOS Launcher owner test 7d8702*.md" -and
       [IO.Path]::GetFileName($noteLeaf) -eq $noteLeaf) {
       Remove-Item -LiteralPath (Join-Path $notesRoot $noteLeaf)
   }
   ```

5. Restore Clock's real clock only while Clock is closed:
   - If `$backup\clock.json` exists, copy it back to `%APPDATA%\LyfeOS\Daily\clock.json` and verify the test labels are gone.
   - If no backup existed, open Clock and cancel only the test timer by its reported id; verify both unique test labels are gone. Do not delete the whole clock file or other real timers.
6. Restore the backed-up Launcher config/recents, or remove the test `%APPDATA%\LyfeOS\Launcher\config.json` and `recents.json`. Confirm JARVIS write/launch are off and roots empty in the restored/active config.
7. Press the tested hotkeys. Expected: nothing from the test Launcher opens. Start, taskbar, Snap, default apps, notification settings, and other Windows settings should be unchanged throughout.
8. Remove the owner-built executable using the normal per-user module cleanup. No Launcher shell or registry rollback is required; Setup owns any app/AUMID registration and its own rollback.

## Report format

```text
Commit:
Windows build:
PC hardware:
Steps run:
Steps not run:
First failure (step + exact error/behavior):
Focus or Narrator issues:
DPI/high-contrast issues:
Calculator results:
Note filename and cleanup confirmed:
Timer guard/persistence/toast behavior:
Screenshot behavior:
JARVIS default-deny/write/launch steps and approval scope:
Clock backup/restore confirmed:
Measured timings/memory (with sample count):
Cleanup confirmed:
```
