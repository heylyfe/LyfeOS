# Launcher owner test (Windows 11 PC)

**STATUS: NOT RUN. Nothing in this document has been tried on Windows.** The Linux headless tests and MSVC-target compile checks do not prove the Win32 overlay, global hotkey, focus behavior, Search or Daily adapters, Setup discovery, accessibility, DPI, or activation works on a physical PC.

Run these steps only with the owner's explicit permission, on the owner's PC or a genuinely isolated Windows test session, signed in as a normal user. No step needs administrator rights. Do not run GUI automation on the active desktop without separate permission. Estimated time: 45–60 minutes.

Record the Windows build, PC hardware, Launcher commit, and the step number plus first error for every failure. Do not report success for steps that were not run.

## Before starting

1. Close any running Launcher and Search test instances. Pressing the test hotkey should not interfere with an important window.
2. If `%APPDATA%\LyfeOS\Launcher` already exists, copy it to a backup folder on the Desktop. This preserves the owner's real config and recents.
3. Create a disposable test file:

   ```powershell
   New-Item -ItemType Directory -Force "$env:USERPROFILE\Documents\LyfeOS Launcher Test" | Out-Null
   Set-Content "$env:USERPROFILE\Documents\LyfeOS Launcher Test\launcherowner.txt" "Launcher owner test"
   ```

4. Build from the PR checkout. This owner-run build is separate from the agent's compile-only check:

   ```powershell
   cargo build --locked --manifest-path apps/launcher/Cargo.toml
   $launcher = (Resolve-Path "apps/launcher/target/debug/launcher.exe").Path
   ```

5. Start it with `& $launcher`. Expected: no admin prompt, no window, no console in a release build, and no network prompt. The process waits for the hotkey.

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

## Part B: apps, files, Setup stable launchers, Workspaces, and JARVIS

1. With Launcher open, search for a known Start Menu app such as Calculator.
   - Expected: the app appears with its original Launcher icon kind, not an asset copied from the app. Enter opens it once. Record any shortcut type that does not appear.
2. Search for `launcherowner`.
   - Expected: `launcherowner.txt` appears from the bounded local file search. Enter opens it with its normal Windows association. No command window or elevated process appears.
3. Test a disposable Setup-layout app. Verify the path below is exactly the new test folder before running these commands:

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
       Remove-Item -Recurse -Force $root
   }
   ```

7. If Workspaces is installed by Setup, search for `Workspaces` and activate it. Record what the installed entry point actually does.
   - Expected boundary: Launcher opens the stable app entry point only. Saved layouts are not listed or applied by Launcher. If Workspaces is not installed, mark this **not tested**.
8. If JARVIS is installed by Setup, search for `JARVIS` and activate it. Record the actual entry-point behavior.
   - Expected boundary: Launcher does not enable voice, live mode, models, microphones, or Full Access. If the installed target is the default jarvis-host, it may remain off or print usage. If JARVIS is not installed, mark this **not tested**.

## Part C: recents and configuration

1. Activate the disposable text file successfully, hide Launcher, and reopen with an empty query.
   - Expected: the file is the first recent item. `%APPDATA%\LyfeOS\Launcher\recents.json` contains format `launcher-recents-v1` and no query text or telemetry.
2. Activate the same item again.
   - Expected: one entry moves to the front; no duplicate id is created.
3. Run `& $launcher --clear-recents` and reopen Launcher.
   - Expected: recent items are gone; apps remain. The command exits without registering a hotkey.
4. Stop Launcher. Set `"hotkey": "Ctrl+Alt+L"` in `%APPDATA%\LyfeOS\Launcher\config.json`, restart, and try both shortcuts.
   - Expected: `Ctrl+Alt+L` opens Launcher; the old `Ctrl+Space` no longer does.
5. Set `"hotkey": "Alt+Space"` and restart.
   - Expected: startup reports that the shortcut is reserved and does not register it. Restore `Ctrl+Space` or `Ctrl+Alt+L` afterward.
6. Test `recent_limit: 0`, an unknown JSON field, and an invalid hotkey.
   - Expected: zero disables new recents; unknown fields and invalid hotkeys fail visibly rather than being silently accepted.
7. If an IME or another app uses `Ctrl+Space`, record the conflict and use a custom hotkey. Do not disable the IME or change another app's settings for this test.

## Part D: accessibility, DPI, and idle behavior

1. Start Narrator with the owner's permission. Open Launcher and navigate search and results using only the keyboard.
   - Record the announced control types, item names, selection changes, and whether the grid/report mode change is understandable. No Narrator result is currently claimed.
2. Enable a Windows high-contrast theme while Launcher is open, then disable it.
   - Expected: text and surfaces follow system colors in high contrast and return to the solid palette afterward. Text remains readable; no blur appears.
3. Test 100% and 200% DPI, and move Launcher between monitors if available.
   - Expected: the window stays inside the work area, fonts and controls scale, columns do not clip, and focus stays within Launcher. Record clipping or focus jumps exactly.
4. Turn Windows animation effects off.
   - Expected: behavior is unchanged because Launcher has no animation.
5. Leave Launcher hidden for 60 seconds while watching Task Manager.
   - Expected: no visible window, recurring rendering, or query activity. Record CPU and working-set observations as measurements, not estimates. No idle-memory target has been approved or verified.
6. If the owner wants performance evidence, measure cold open and input-to-paint over at least 20 repeated runs on the named PC, including variance and working set. Do not compare these numbers with another PC or claim a gaming/anti-cheat result.

## Part E: Daily today results

Follow [Daily OWNER-TEST section 13](../daily/OWNER-TEST.md#13-launcher-today-results) with dedicated test data. It covers current-zone events and alarms, empty-query and typed ranking, safe activation through Daily's stable `launch.exe`, corrupt-data fallback, read-only behavior while Daily is closed, keyboard/Narrator names, DPI, and high contrast. Launcher must not deliver reminders or open an ICS file. Record actual titles, subtitles, activation behavior, and failures here; an unrun step remains **not verified**.

## Cleanup and rollback

1. Press Ctrl+Q or Alt+F4 and confirm `launcher.exe` is no longer running.
2. Run `& $launcher --clear-recents` if a recent-history test remains.
3. Delete the disposable document folder and confirm the Setup fixture under `launcher-owner-test` is gone.
4. Remove `%APPDATA%\LyfeOS\Launcher\config.json` and `recents.json`, or restore the backup made before starting.
5. Press the tested hotkeys. Expected: nothing from Launcher opens. Start, taskbar, Snap, default apps, and other Windows settings should be unchanged throughout.
6. Remove the owner-built executable using the normal per-user module cleanup. No registry or shell rollback is required.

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
Measured timings/memory (with sample count):
Cleanup confirmed:
```
