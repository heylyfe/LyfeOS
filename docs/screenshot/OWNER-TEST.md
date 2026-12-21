# Screenshot owner test — Marie's Windows 11 PC

Run these steps manually on the physical PC. They intentionally require desktop interaction; the development agent did not run them and must not claim their results. Use a local build from this PR, with no admin prompt, Defender exclusion, debugger attached to a game, or anti-cheat change. Keep videos and screenshots outside Git; record only text results.

## 1. Build and start

Open PowerShell in the repository root:

```powershell
cd apps/screenshot
cargo build --locked --release
.\target\release\screenshot.exe config show
Start-Process -FilePath (Resolve-Path .\target\release\screenshot.exe)
```

Expected: `config show` reports PrintScreen, region, auto-save false, annotate false, sound true, and notification true. The host has no normal visible window. If another app owns Print Screen, the host reports a registration error. Stop it, choose a different shortcut, and restart:

```powershell
Get-Process screenshot -ErrorAction SilentlyContinue | Stop-Process
.\target\release\screenshot.exe config set screenshot.hotkey Ctrl+Alt+S
Start-Process -FilePath (Resolve-Path .\target\release\screenshot.exe)
```

Record which hotkey was used. Restart after every `config set`; the running host does not reload settings. Keep it running until delayed PNG paste tests are finished.

## 2. Idle behavior and hotkey/freeze latency

1. In Task Manager, confirm there is one `screenshot.exe` process and no continuing disk, network, GPU, or CPU activity after one minute. Network activity is expected to be zero.
2. For a numeric idle sample, run:

```powershell
$p = Get-Process screenshot
$cpu = $p.CPU
Start-Sleep -Seconds 60
$p = Get-Process screenshot
"CPU seconds used during idle: " + ($p.CPU - $cpu)
"Working set MiB: " + ([math]::Round($p.WorkingSet64 / 1MB, 2))
"Private memory MiB: " + ([math]::Round($p.PrivateMemorySize64 / 1MB, 2))
```

3. Use a 240 fps phone camera pointed at the screen, or another owner-approved high-speed camera. Record 20 hotkey presses followed by Esc. Count frames from physical key-down to the first complete frozen overlay. At 240 fps, 100 ms is about 24 frames. Also record 20 region releases followed by an immediate Ctrl+V into Paint.
4. Report minimum, median, maximum, dropped/failed trials, display topology, and power state. Do not replace outliers with an average alone. The approximately 100 ms freeze target passes only if the observed distribution supports it; no Linux core benchmark can answer this.

## 3. Region, cancel, and zero-size selection

1. Put sentinel text on the clipboard with `Set-Clipboard "before screenshot"`.
2. Press the hotkey, then Esc. Paste into Notepad. Expected: the sentinel text is unchanged and no image was copied.
3. Press the hotkey and click/release without dragging. Expected: a non-zero-size error; no clipboard replacement; the selection remains available.
4. Drag a non-zero region and release. Expected: the frozen overlay disappears immediately, a “Copied” toast with thumbnail appears, and Ctrl+V in Paint pastes the selected pixels without another click.
5. Repeat with notification disabled later in section 9; copying must still work without the toast.

## 4. Keyboard modes

For each row, press the capture hotkey, then the listed key. Each mode key commits immediately.

| Key | Expected capture |
| --- | --- |
| F | Monitor under the cursor |
| 1, then 2 if present | Enumerated monitor 1, then monitor 2 |
| A | Foreground window bounds, without its invisible resize borders where DWM supplies them |
| D | Full virtual desktop across all monitors |
| Shift+F | Same full virtual desktop |
| Enter after dragging | Current region |

Paste each into Paint and check dimensions and content. Test A with Notepad, then with a window on a secondary monitor. A minimized or unavailable foreground window must produce a clear error rather than a stale capture.

## 5. Paste interoperability and delayed PNG

Keep Screenshot running throughout this section.

1. **Paint:** copy a region and immediately Ctrl+V. Confirm exact pixels and dimensions.
2. **Word:** open a new local document, Ctrl+V, and confirm the image appears. Do not save it to the repository.
3. **Discord:** open a direct message or test channel, Ctrl+V into the message box, and confirm an image attachment preview appears. Do not send it; discard the draft.
4. Repeat Paint first, then wait five minutes and paste into Word and Discord. This exercises a delayed request after the initial DIB paste. Record which targets appear to request PNG; the test does not assume all targets do.
5. Copy another region, confirm DIB paste into Paint, then stop Screenshot before any PNG paste. Try Word/Discord and record whether delayed PNG is unavailable. Expected limitation: already rendered DIB can remain, but delayed formats can be lost when the owner exits. Restart Screenshot afterward.

Record app versions and exact success/failure for each target. A failure is interoperability evidence, not something to hide by converting every PNG eagerly.

## 6. Multiple monitors, negative coordinates, and mixed DPI

Perform these display changes manually through Windows Settings and restore the original layout afterward.

1. Arrange a secondary monitor to the **left** of the primary in Settings > System > Display. Capture a region crossing the boundary in both directions. Expected: no positive-origin offset, clipped strip, or duplicated rows; the readout and pasted image agree.
2. Arrange a secondary monitor **above** the primary and repeat. These layouts exercise negative virtual-desktop coordinates.
3. Set primary to 100% and secondary to 150% scaling. Capture entirely on each monitor, then across the boundary. Expected: physical-pixel dimensions are consistent, the frozen images align, and the selection is not scaled twice.
4. Swap which monitor is primary and repeat one cross-boundary capture.
5. During a selection, change the monitor arrangement or unplug the secondary. Expected: the overlay closes with “monitors changed”/topology error and no commit. If safe, also hold a drag while another person unplugs the cable; never pull a cable under a desk or interrupt the owner's active work.

Record monitor models, resolutions, scale percentages, arrangement, and actual pasted dimensions.

## 7. Locked clipboard and retry

Fake-backend tests cover repeated locks, but the real Win32 retry path also needs a physical test. The following is a **test-only PowerShell diagnostic**, not part of Screenshot or its dependencies.

1. In PowerShell window A, run:

```powershell
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class ClipboardLock {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool OpenClipboard(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool CloseClipboard();
}
"@
$opened = [ClipboardLock]::OpenClipboard([IntPtr]::Zero)
"Clipboard open: $opened"
Read-Host "Keep this window open; press Enter only after the Screenshot attempt"
[ClipboardLock]::CloseClipboard()
```

2. While window A waits at `Read-Host`, use window B to press the Screenshot hotkey, drag a region, and release. Expected: up to four attempts with bounded backoff, then a clear locked-clipboard error; no “Copied” success toast and no auto-save success claim.
3. Press Enter in window A to release the clipboard. Repeat the capture without restarting Screenshot. Expected: it succeeds.
4. Record the actual wait, error text, and whether the previous clipboard content remained intact. If `OpenClipboard` itself returns false, another app already holds it; close that app or stop the test rather than weakening clipboard security.

## 8. Auto-save and safe paths

1. Stop Screenshot. In PowerShell:

```powershell
.\target\release\screenshot.exe config set screenshot.save_folder "$env:USERPROFILE\Pictures\ScreenshotOwnerTest"
.\target\release\screenshot.exe config set screenshot.auto_save true
Start-Process -FilePath (Resolve-Path .\target\release\screenshot.exe)
```

2. Capture and release. Expected: clipboard paste succeeds first-class, and a UTC-named PNG appears in `%USERPROFILE%\Pictures\ScreenshotOwnerTest`. Open the PNG and compare it with the clipboard image.
3. Make the folder unavailable or read-only using owner-approved local permissions, then capture again. Expected: clipboard copy still succeeds and the toast says auto-save failed. Restore permissions afterward; do not disable Defender or take ownership with admin tools.
4. While Screenshot is stopped, verify invalid values are rejected without changing the previous setting:

```powershell
.\target\release\screenshot.exe config set screenshot.save_folder "\\server\share\screenshots"
.\target\release\screenshot.exe config set screenshot.hotkey Alt+F4
.\target\release\screenshot.exe config show
```

Expected: UNC and Alt+F4 errors; the prior valid values remain. Restore auto-save false when finished:

```powershell
Get-Process screenshot -ErrorAction SilentlyContinue | Stop-Process
.\target\release\screenshot.exe config set screenshot.auto_save false
```

## 9. Annotation, notification, and sound options

1. With `screenshot.annotate` false, press the hotkey, drag, and hold **Ctrl while releasing**. Expected: only this gesture opens the editor.
2. Try **B** box, **A** arrow, **T** text (click, type printable ASCII, click OK), **L** blur, and **R** redact. Drag each shape. Use Ctrl+Z to undo the last operation.
3. Press Enter. Expected: the annotated image is already on the clipboard; paste into Paint. Press Esc on a second annotation session and verify the clipboard was not replaced.
4. Confirm the current limits: at most 64 operations, 256 characters, single-line printable ASCII in the Windows text prompt. Do not treat this as a full editor.
5. Stop Screenshot and run:

```powershell
.\target\release\screenshot.exe config set screenshot.notification false
Start-Process -FilePath (Resolve-Path .\target\release\screenshot.exe)
```

Capture once: expected copy/paste works with no toast. Stop, set `screenshot.notification true` and `screenshot.sound false`, restart, and capture: expected a silent toast. Restore sound true afterward. Also set `screenshot.annotate true` once to verify every capture opens the editor, then restore false.

## 10. Reduced motion, contrast, and keyboard access

1. Turn Windows Settings > Accessibility > Visual effects > Animation effects off. Capture and annotate. Expected: no transition or animation is needed and capture behavior is unchanged. Restore the original setting.
2. Try the light, dark, and high-contrast themes used by LyfeOS. Record whether the crosshair, border, and dimension readout remain visible over light and dark desktop content.
3. Complete monitor/window/desktop captures using only keyboard mode keys. Tab is not a selection-navigation substitute; the custom overlay does not yet have a verified Narrator/UI Automation tree. Record any screen-reader failure as an open accessibility blocker.

## 11. Fullscreen game and protected content — no bypass

1. Launch a game Marie owns that uses anti-cheat normally. Do not attach a debugger and do not change the game, anti-cheat, Defender, drivers, or exclusions.
2. Press the Screenshot hotkey. Record whether the frozen overlay appears, whether the game keeps focus, and whether Esc returns cleanly. If the game prevents the overlay, record that limitation; do not inject or use another capture method to bypass it.
3. If capture is permitted, copy a region, leave the game normally, and paste into Paint. Ask whether the game or anti-cheat showed any warning. Stop immediately if it does and report the exact text.
4. Play owner-authorized DRM/protected video content and capture it. Expected: Windows shows the same protected result, normally black. Do not attempt to circumvent protection. Record the actual result.

These are compatibility observations for one PC and one game, not a general anti-cheat certification.

## 12. Autostart — blocked until Setup merges the fragment

`apps/screenshot/setup-component.json` is not active by itself. If the signed Setup catalogue has not merged it and packaged `screenshot/screenshot.exe`, mark autostart **BLOCKED** and do not create an HKCU Run value manually.

Once a signed Setup release contains it:

1. Install Screenshot through Setup. Confirm “Start Screenshot with Windows” is off by default and sign-in does not start it.
2. Enable only that feature through Setup. Sign out/in manually. Expected: one Screenshot process starts in the same user session, with no admin prompt.
3. Disable the feature through Setup and sign out/in again. Expected: no automatic start and no leftover Run value.
4. Uninstall through Setup. Expected: executable/shortcut/feature removal follows Setup's journal and rollback report. Delete local Settings/thumbnails/auto-save files separately only if Marie wants them removed.

## 13. Rollback and result report

1. Stop `screenshot.exe`. Uninstall through Setup if installed; otherwise remove only the local build output.
2. Restore the original hotkey/settings or the backed-up Settings file. Restore display arrangement, DPI, animation, game, and notification settings changed for the tests.
3. Remove `%LOCALAPPDATA%\LyfeOS\Screenshot\thumbnails` and the test auto-save folder only after confirming they contain no unrelated files.
4. Report: Windows build, PC hardware, app versions, hotkey, monitor/DPI topology, every latency sample, idle CPU/RAM samples, paste matrix, failures, anti-cheat/DRM observations, accessibility blockers, and rollback result. State **not tested** for anything not physically run.

| Area | Pass / fail / blocked | Evidence and notes |
| --- | --- | --- |
| Hotkey/freeze and release latency | | |
| Region/cancel/zero-size/modes | | |
| Paint / Word / Discord, immediate and delayed | | |
| Multi-monitor / negative coordinates / mixed DPI | | |
| Monitor unplug / locked clipboard | | |
| Auto-save and invalid paths | | |
| Annotation / toast / sound | | |
| Reduced motion / contrast / screen reader | | |
| Fullscreen anti-cheat game / protected black | | |
| Idle CPU and memory | | |
| Setup autostart and rollback | | |
