# Screenshot owner test — Marie's Windows 11 PC

**Nothing in this Screenshot change ran on Windows.** Linux tests and compile-only MSVC checks do not establish Windows behavior. No hotkey, capture, clipboard paste, annotation input, vault export/link resolution, OCR recognition, history shortcut, idle-resource, or latency result has been measured on a physical Windows PC. The steps below are acceptance tests, not reported results.

Tester: Marie. Build: annotation/vault follow-up branch `vibe/screenshot-annotate-vault-baad06` (initial capture shipped in PR #85; history/OCR in PR #89). Record Windows build, GPU driver, display/DPI layout, Screenshot commit, and installed OCR languages. Do not test on a work device or game where capture tools are forbidden.

## 1. Build and start

1. On Windows 11 x64, install the Rust MSVC toolchain and the repository's normal prerequisites.
2. In `apps/screenshot`, run:

   ```powershell
   cargo test --locked --all-targets
   cargo build --locked --release
   Start-Process -FilePath (Resolve-Path .\target\release\screenshot.exe)
   ```

3. Confirm one host starts, no admin prompt appears, no browser/network prompt appears, and no recorder starts.
4. If Print Screen is owned by another application, close that owner or run `screenshot.exe config set screenshot.hotkey Ctrl+Alt+S`, then restart Screenshot. Ctrl+Alt+R, Ctrl+Alt+T, and Ctrl+Alt+N are fixed and cannot be assigned as the capture hotkey.

Expected: clear conflict/error text rather than silent failure. Actual: ______.

## 2. Initial capture and paste latency

1. Open Paint, Word, and Discord (or another permitted chat app) side by side with a visible non-sensitive window.
2. Press Print Screen. Use a phone slow-motion recording or an external high-speed camera if latency is to be measured; do not infer it from a stopwatch alone.
3. Drag a region and release. Immediately press Ctrl+V in Paint, Word, and Discord. Repeat 20 times and record the time from key press to visible frozen overlay, and release to successful paste.
4. Test region, current monitor (F), numbered monitor (1–9), active window (A), and desktop (D). Press Escape during a drag and confirm nothing is copied.

Expected: overlay appears near the approximately 100 ms target; release copies without another click; Escape leaves the previous clipboard unchanged. Actual timings and paste results: ______.

## 3. Multi-monitor, negative coordinates, and mixed DPI

1. Arrange two or three monitors with one above/left of another so virtual coordinates include negative values.
2. Set different Scale values, for example 100% and 150%/200%, then sign out/in if Windows requires it.
3. Start a drag on each monitor, cross monitor boundaries, and capture each monitor with its number key.
4. Compare selection dimensions with the pasted image dimensions. Check that the overlay, crosshair, and readout appear on every display.

Expected: no offset crop, clipped overlay, reversed origin, or incorrect dimensions. Actual monitor arrangement/scales and failures: ______.

## 4. Clipboard delay and locked clipboard

1. Copy an image, then paste into an application that requests PNG rather than DIB. Confirm the delayed format arrives while the host remains running.
2. Keep another application's clipboard open or otherwise hold the clipboard lock, then attempt a capture. Repeat long enough to exceed the retry budget.
3. Confirm a clear error appears after retries and the previous clipboard remains intact. Release the lock and verify a later capture succeeds.

Expected: bounded retry, no infinite hang, no false `Copied` message. Actual applications, retry behavior, and errors: ______.

## 5. Capture history (20 entries, memory only)

1. Turn auto-save **off** in Settings. Note the save folder's contents and confirm Screenshot creates no history/thumbnail directory.
2. Make 21 distinct small captures. After each, press Ctrl+Alt+R once and paste into Paint: the newest capture should be pasted without adding another history entry.
3. Press Ctrl+Alt+R repeatedly without a new capture. Verify repeated presses walk backward through retained captures and stop at the oldest.
4. Verify the oldest of the original 21 is no longer available: at most 20 entries are retained, oldest-first eviction.
5. Make a new capture and press Ctrl+Alt+R: the cursor must reset to that newest capture.
6. Exit and restart Screenshot. Press Ctrl+Alt+R: history must be empty because it is process-local.
7. Monitor process memory while capturing large 4K images. Very large entries count against the 64 MiB combined budget and may not be retained; a warning must not undo a successful clipboard copy.

Expected: newest-first re-copy, backward walking that stops at the oldest, 20-entry/64 MiB bounds, no duplicate auto-save on re-copy, no files while auto-save is off, and no persistence after exit. Actual: ______.

## 6. Auto-save interaction

1. Enable auto-save and choose a new empty test folder. Capture one image and one OCR source image.
2. Confirm exactly one PNG per successful new capture, with a safe unique name and no traversal outside the chosen folder.
3. Re-copy from history several times and confirm no additional files appear.
4. Disable auto-save, capture again, and confirm no new file appears. Toast thumbnails must not create hidden cache files.

Expected: files only with auto-save, including successful OCR source captures; re-copy never duplicates files. Actual: ______.

## 7. Offline OCR text copy

1. Open **Settings > Time & language > Language & region** and record installed Windows display/recognition languages. Add a recognizer language through Windows Settings only if needed and permitted; Screenshot itself must download nothing.
2. Create a local test image containing clear printed text such as `Screenshot OCR 123` and `Zażółć gęślą jaźń`, plus a second line. Do not use passwords, personal messages, or confidential content.
3. Press **Ctrl+Alt+T**, drag around the text, and release. Paste into Notepad/Word with Ctrl+V. Expected feedback is `Text copied`; the clipboard contains Unicode text, not an image.
   Then take a picture of a price list or a timetable the same way, but hold **Shift** when you release. Paste into Excel or LibreOffice Calc: each value should land in its own cell. Cells: ______.
4. Test no-text input (a blank solid image), an unsupported/uninstalled recognition language if available, very large 4K text, and text containing newlines/non-ASCII characters.
5. Hold the clipboard lock and run OCR. After bounded retries, confirm a clear error and unchanged previous clipboard.
6. Disconnect network or use a firewall-permitted offline test environment and repeat one recognition. OCR must continue to use the installed local recognizer.

Expected: installed-language local OCR, correct Unicode/newlines, large-image scaling, no cloud/Python/model download, no-text/no-language/error leaves the clipboard unchanged, and locked clipboard retries then fails clearly. Recognition accuracy is not guaranteed and must be recorded honestly. Actual languages, samples, errors, and accuracy: ______.

## 8. Optional screenshot-then-annotate step

1. With `screenshot.annotate` false, press Print Screen, drag, and release without Ctrl. Confirm there is no editor and an immediate paste works.
2. Repeat but hold Ctrl while releasing. Confirm the small editor opens. Use **A** and drag an arrow, **B** and drag a box, **L** and drag a blur-out region, and **P** to draw a freehand pen stroke. Use Ctrl+Z once and confirm only the last operation is removed.
3. Press Enter. Confirm the editor closes and an immediate paste into Paint contains the arrow, box, blur-out, and remaining pen pixels. There must be no second confirmation dialog.
4. Open the editor again and press Escape. Confirm the previous clipboard is unchanged. Enable `screenshot.annotate`, restart, and confirm every capture now opens the editor; disable it again for instant capture.
5. Repeat pen and box input at 100% and 150%/200% DPI. Check that marks land under the pointer and the exported image keeps its original dimensions.

Expected: annotation is opt-in, all four requested tools render before copy, undo/cancel are safe, and mixed-DPI input is aligned. Actual: ______.

## 9. Send to Notepad vault

1. Create a disposable vault folder with a note at its root. Set an absolute path with `screenshot.exe config set screenshot.notepad_vault "C:\path\to\disposable-vault"` and restart Screenshot. Also verify relative, UNC, and traversal paths are rejected without creating files.
2. Press **Ctrl+Alt+N**, drag a region, and release. Confirm exactly one timestamped PNG appears in the vault's `Attachments/` folder and the clipboard contains `![](/Attachments/…)`, not an image. Paste the link into the root note and confirm it resolves in Notepad or the permitted Markdown viewer.
3. Repeat the same export. Confirm a numeric suffix creates a second file and the first file's hash/content is unchanged. Confirm no `.md` note is created and Notepad is not launched by Screenshot.
4. Hold the clipboard lock and export again. After bounded retries, confirm a clear error includes the saved attachment path, the PNG still exists, and the previous clipboard is unchanged. Release the lock and verify a later export succeeds.
5. Clear `screenshot.notepad_vault` to empty and, only if safe, repeat once to confirm the default `%USERPROFILE%\Documents\LyfeOS Notes\Attachments` location. Remove only the disposable attachments afterward.

Expected: save-then-copy order, vault-absolute Markdown, create-new collision handling, custom/default roots, no note/process/network, and no deletion on clipboard failure. Actual: ______.

## 10. Protected content, game, and idle behavior

1. Open a DRM/protected video or window. Capture it and confirm protected content remains black as Windows presents it. Do not attempt any bypass.
2. With permission, open a fullscreen game with anti-cheat. Leave anti-cheat untouched; do not inject, hook, or change its files/settings. Test only if the game's rules explicitly allow external capture.
3. Leave Screenshot idle for 30 minutes and record CPU, private working set, handle count, and disk activity with Task Manager/Resource Monitor.
4. Test Windows reduced-motion settings and confirm toast/selection animation is suppressed. Navigate the overlay using keyboard only.

Expected: no protection bypass, no anti-cheat interference, near-zero idle CPU and bounded memory, reduced-motion respected. Actual: ______. If any game/anti-cheat warning occurs, stop testing and report it; do not try to evade it.

## 11. Settings, startup, and rollback

1. Change hotkey, default mode, save folder, auto-save, sound, notification, annotate, and notepad_vault settings through the existing Settings UI/CLI. Restart and verify each value persists per user.
2. Try dangerous/conflicting hotkeys and Ctrl+Alt+R/T/N/P/K as the configurable capture hotkey; confirm validation rejects them.
3. Enable autostart only through Setup's opt-in feature. Sign out/in and confirm one host starts under HKCU without admin.
4. Disable startup and uninstall through Setup. Remove local Settings, auto-save files, and explicitly exported vault attachments separately if desired. Confirm capture/hotkeys stop and no history files remain.

Expected: reversible per-user behavior and no direct HKCU write by Screenshot. Actual: ______.

## Result

Pass / fail / blocked: ______. Windows build and Screenshot commit: ______. Attach only sanitised notes and user-approved test images; never commit binaries, media, secrets, or personal screenshots. Any unrun step remains **not verified**, not a pass.
