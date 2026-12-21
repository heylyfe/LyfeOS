# Media owner test — Windows 11 PC

**Nothing in this Media change ran on Windows.** The agent's 30 tests ran on Linux; MSVC check and Clippy only cross-compiled the Windows code. They do not establish playback, codec, clipboard, Narrator, DPI, accessibility, cleanup, or performance behavior. Every step below is an acceptance test, not a reported result.

Use a physical Windows 11 x64 PC and a standard user account. Use only non-sensitive, owner-approved local test files. Do not commit test media, binaries, personal photos, or videos. Record the Media commit, Windows build, GPU/driver, monitor/DPI layout, and installed codec relevant to any failure.

## 1. Build and first launch

```powershell
cd LyfeOS\apps\media
cargo test --locked --all-targets
cargo build --locked --release
& .\target\release\media.exe
```

1. Confirm the Open dialog appears without an admin prompt, browser, download, account, or telemetry prompt.
2. Cancel the dialog. Confirm the original generated icon and solid empty-state surface appear.
3. Start with a local image path, then with no argument and File > Open. Drop a local file and a local folder onto the window.
4. On a non-Windows build only, confirm the binary prints the headless-only message; do not treat that as a Windows test.

Expected: one per-user window, clear errors, no elevation or network prompt, no default-app change. Actual: ______.

## 2. Images, navigation, transforms, and EXIF

Create a local folder containing owner-approved PNG, JPEG, WebP, GIF, and BMP files, plus audio/video and an unsupported `.txt` file. Include identically named files with different capitalization if the filesystem permits, and one animated GIF.

1. Open each image. Confirm the correct pixels, fit-without-upscaling behavior, and readable status.
2. Use Right/Left repeatedly. Expected: case-insensitive playlist ordering across images, audio, and video, with wrap at both ends under the default repeat-all mode. Slideshow's image-only filtering is tested separately below.
3. Zoom with the wheel, `+`, and `-`; drag to pan; press `0`, `1`, and double-click. Expected: 5%–6400% clamp, deterministic pan, fit, and actual size. Resize the window in fit mode and after manual zoom.
4. Press R and Shift+R four times each. Expected: exact quarter turns, correct fit after rotation, original file hash unchanged.
5. Open a GIF with multiple frames. Expected: first frame only, no perpetual animation.
6. Press I on JPEG/PNG/WebP items with and without EXIF. Expected: bounded readable fields, orientation applied to pixels, original orientation still shown, and a clear no-metadata message rather than a crash.
7. Try an invalid/truncated image and an unsupported extension. Expected: a clear error and preservation of the previously open item where replacement was attempted.

Record format, dimensions, orientation, navigation, and failures: ______. If no suitable EXIF or animated sample is available, mark that case **blocked**, not passed.

## 3. Clipboard interoperability

1. Open a small image with transparency, rotate it once, and press Ctrl+C.
2. Paste into Paint and another owner-approved application that accepts bitmap clipboard data.
3. Confirm the pasted dimensions match the rotated image, orientation is correct, colors are acceptable, and transparency does not produce corrupt pixels.
4. Hold the clipboard open in another application if a safe test method is available, then copy. Expected: at most five attempts, a clear error, no false success, and no hang or crash.
5. Copy a large owner-approved image and monitor memory. Record any UI pause; synchronous DIB conversion is a known limitation.

Expected: valid packed DIB and honest errors. Actual applications, dimensions, errors, and timings: ______.

## 4. Audio/video and installed codecs

Use short local audio and video files with codecs already installed on the PC. Disconnect the network for one pass. Do not install a codec pack during the test.

1. Open each item. Expected: it loads paused at 100% volume; it does not play automatically.
2. Press Space to play/pause. For video, confirm the picture stays inside the child playback area with correct aspect ratio while resizing and moving between monitors.
3. Use Shift+Left/Right to seek 10 seconds, including clamping at start/end. Press Space after natural end; expected: rewind and replay.
4. Use Down/Up and M. Expected: 10-point volume steps, 0%–100% clamp, correct mute state, and readable status text.
5. Start playback and minimize. Expected: playback pauses and the 250 ms UI timer stops. Restore and explicitly resume.
6. Navigate among a mixture of images, audio, and video. Expected: normal Next/Previous follows the cross-format playlist and wraps under repeat all; the old engine is cleaned up without overlapping audio or video.
7. Rename a text file to `broken.mp4` in the local test folder and open it. Expected: a local Media Foundation error, no download, no bundled fallback, and no crash.
8. Repeat with an owner-approved file whose codec is not installed, if available. Record the exact error and codec/container rather than assuming all listed extensions must play.

Expected: local Media Foundation playback using installed codecs only. Actual formats/codecs, event behavior, seek accuracy, failures, and offline result: ______.

## 5. Playlist, queue, shuffle, and repeat

1. Open a mixed folder with at least two images, one audio file, and one video. Use Right/Left. Expected: case-insensitive cross-format playlist order, correct title position, and wrap under repeat all.
2. Choose **Playlist > Add to playlist** and select an item from a second local folder. Expected: the current item does not change and the playlist count increases. Choose **Add to queue** twice for different items. Expected: the status queue count increases and the current item still does not change.
3. Press Right. Expected: queued items play in FIFO order and the queue count decreases only after each successful load. Queue an invalid/truncated item and attempt to open it. Expected: a clear error while the current item and queue remain unchanged; after fixing/replacing the item, Next succeeds.
4. Press S. Expected: shuffle changes order without changing the current item, and the title uses the shuffled position. Press S again to restore folder/append order. Press T to cycle repeat all → one → off. Expected: repeat one reopens the current item; repeat off stops at either boundary. Clear the queue and confirm its count reaches zero.
5. Open another folder. Expected: the new folder replaces the session playlist and queue, repeat returns to all, and shuffle returns to off. Video resume entries are independent of this reset.

Actual order, queue counts, failures, and repeat/shuffle behavior: ______.

## 6. Video resume positions

1. Close Media. Back up `%LOCALAPPDATA%\LyfeOS\Media\positions.json` if it already exists, then remove only that test file so this run starts clean. Do not remove any other app data.
2. Open a short owner-approved video, play to about 00:42, pause, and close Media. Expected: `positions.json` exists with version 1 and a canonical path/millisecond position for that video. Reopen the same video. Expected: it remains paused and seeks to approximately 00:42 only after duration/metadata arrives; it does not autoplay.
3. Seek to about 00:50, open a second video and set a different position, then return to the first. Expected: each canonical video path retains its own position. Close and reopen both to verify the values survive restart.
4. Let a video reach its natural end, then reopen it. Expected: it starts from zero and its resume entry is removed. Open an audio file with a manually crafted matching entry only in a disposable test store; expected: audio never seeks using the video resume mechanism.
5. Back up the test JSON, write `not json` into it, and launch Media. Expected: a readable warning that positions are not being saved, no crash, and no overwrite of the corrupt file. Close Media and compare the file hash with the corrupt backup; then restore the valid backup.
6. If testing two instances, record that resume updates are last-writer-wins and not coordinated. Do not treat concurrent instances as a supported way to merge positions.

Actual positions, restart behavior, file contents/hashes, warnings, and failures: ______.

## 7. Slideshow and global media keys

1. Open a folder containing images mixed with audio/video. Press F5. Expected: one image every five seconds, with audio/video skipped and no perpetual GIF animation. Minimize for longer than five seconds and restore; expected: the timer is stopped while minimized and slideshow resumes without a burst of cached advances. Press F5 to stop.
2. Enable slideshow, select repeat off, and reach the last image. Expected: slideshow stops with a clear boundary message rather than repeated errors. Start slideshow on audio; expected: a clear `slideshow needs a current image` error.
3. With no conflicting application, focus another app and press the keyboard's media play/pause and next keys. Expected: Media receives play/pause and next through `RegisterHotKey` and performs the same actions as Space/Right. Close Media and confirm the keys are released for other applications.
4. Start one Media instance and leave it running. Start a second instance. Expected: the second shows an accessible warning that global media keys are unavailable and does not override either key; the first continues to receive them. Close both, restart the second alone, and confirm registration succeeds after the conflict is gone.
5. Repeat the conflict check with another owner-approved app that registers media hotkeys if available. Media must not install a low-level hook or steal the registration. Record any application-specific behavior honestly; Media cannot control private hooks in other apps.

Actual slideshow timing, key focus, conflict warnings, registration cleanup, and failures: ______.

## 8. Local-path and privacy checks

1. From PowerShell, pass a device path such as `\\.\C:\path\to\image.png` and a non-resolving UNC path such as `\\media-invalid.invalid\share\image.png` as the first argument.
2. Expected: immediate `not a local disk path` rejection before file or network access. Do not use a real server or credentials for this test.
3. Monitor network activity while opening local images and playing local media with the network disconnected. Expected: no app network traffic or fetch.
4. Confirm there is no background folder scan when the app is idle, no hidden media collection, and no cache directory. The only expected app-data file is the documented `positions.json` after video playback; playlist/queue state alone must not create it.

Actual paths, errors, and observed activity: ______.

## 9. Keyboard, Narrator, contrast, and reduced motion

1. Disconnect the mouse. Complete Open, playlist/queue add, shuffle, repeat, slideshow, navigation, play/pause, seek, volume, mute, zoom, fit, rotation, copy, EXIF details, and Exit using keyboard and standard menus.
2. Run Narrator. Read the window title, menus, Open dialog, status bar, queue/repeat/shuffle/slideshow state, hotkey/resume warnings, and EXIF message box. Expected: the standard STATIC status text and standard controls are readable and update after commands.
3. Inspect the custom image surface with Narrator. Its pixels and custom empty-state instructions may not be fully exposed; record this honestly as an accessibility gap rather than assuming the STATIC status solves it.
4. Switch Windows Settings > Personalization > Colors between Light and Dark app modes. Expected: Media follows the per-user app preference, remains readable, and defaults to light if the preference is unavailable. No manual override is persisted.
5. Enable Windows high contrast. Expected: high contrast takes precedence over light/dark, with readable status, visible focus/menu text, and no low-contrast custom surface. Change the setting while Media runs and confirm refresh.
6. Enable/disable Windows animation settings. Expected: no Media animation either way; GIF remains first-frame only.
7. Check text and focus at 200% text scaling if supported. Record clipping and unreadable custom-drawn instructions.

Actual Narrator version, navigation, announcements, contrast, and gaps: ______.

## 10. DPI, large inputs, and resource use

1. Test at 100%, 150%, and 200% scale. If possible, use two monitors with different scales and drag Media between them.
2. Expected: correct window/status/layout sizing, no offset mouse pan, no clipped menus/status, and a sensible image redraw after `WM_DPICHANGED`.
3. Record cold start and image-open time with a stopwatch or video. Test small and large owner-approved images and a folder with many files. Record CPU, private working set, handles, disk activity, and UI responsiveness in Task Manager/Resource Monitor.
4. Leave an image open with slideshow off, then a paused audio/video item, for 30 minutes. Expected: no slideshow timer and no playback timer while paused/minimized; bounded memory and near-zero idle CPU. Separately verify that enabled slideshow and active playback are the only timer-driven states.
5. Large-file decode, folder enumeration, rotation, and DIB conversion are currently synchronous. Record any freeze plainly; do not waive it because the app is Rust or because portable tests pass.

Actual timings, resource numbers, DPI layout, and freezes: ______. No numeric target is asserted by this prototype.

## 11. Reversibility and rollback

1. Before testing, record the current default apps for the tested image/audio/video extensions and inspect Startup apps/services.
2. After all tests, confirm Media did not change those defaults, add file associations, add autostart, install a service, or request admin rights.
3. Close Media and delete `media.exe`. Optionally delete `%LOCALAPPDATA%\LyfeOS\Media\positions.json` (or the `%APPDATA%` fallback) to remove saved video positions. Confirm Photos/Media Player or the owner's prior defaults still open the same files and global media keys are released.
4. Delete only the owner-created local test folder and resume-store backup when finished. Do not delete source media, other app data, or change system codec/default-app settings as part of rollback.

Expected: only the executable and optional documented resume file need removal; playlist/queue session state disappears on exit. Actual: ______.

## Result

Pass / fail / blocked: ______. Windows build and Media commit: ______. Attach only sanitized notes approved by the owner; never commit binaries, media, secrets, personal photos, or videos. Any unrun step remains **not verified**, not a pass.
