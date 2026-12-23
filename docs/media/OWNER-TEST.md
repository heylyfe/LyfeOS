# Media owner test — Windows 11 PC

**Nothing in this Media change ran on Windows.** The agent's 43 tests ran on Linux; MSVC check and Clippy only cross-compiled the Windows code. They do not establish tags, playback, codecs, SMTC/system overlay, mini-player, subtitles, clipboard, Sketch, Narrator, DPI, accessibility, cleanup, or performance behavior. Every step below is an acceptance test, not a reported result. `cargo-deny` and `cargo-audit` were not installed in the agent sandbox; no advisory scan is claimed.

Use a physical Windows 11 x64 PC and a standard user account. Use only non-sensitive, owner-approved local test files. Do not commit test media, binaries, personal photos, tags, cover art, or videos. Record the Media commit, Windows build, GPU/driver, monitor/DPI layout, and installed codec relevant to any failure. Mark any step you cannot perform **blocked**, not passed.

## 1. Build and first launch

```powershell
cd LyfeOS\apps\media
cargo test --locked --all-targets
cargo build --locked --release
& .\target\release\media.exe
```

1. Confirm the Open dialog appears without an admin prompt, browser, download, account, or telemetry prompt.
2. Cancel the dialog. Confirm the original generated icon and solid empty-state surface appear. Confirm no music folder is scanned and the library is empty.
3. Start with a local image path, then with no argument and File > Open. Drop a local file and a local folder onto the window.
4. On a non-Windows build only, confirm the binary prints the headless-only message; do not treat that as a Windows test.

Expected: one per-user window, clear errors, no elevation or network prompt, no default-app change, no default library scan. Actual: ______.

## 2. Music library, tags, cover art, search, and queue next

Prepare two owner-approved local folders with MP3, FLAC, M4A, OGG, or Opus files. Include title/artist/album tags, two tracks sharing an album, two artists, one file without tags, one unreadable/unsupported-tag file, and embedded PNG/JPEG cover art on at least one track. Put another audio file in a nested subfolder. Keep a hash or backup of the files.

1. Choose **Library > Add folder** and select the first folder. Expected: one-level scanning only; the nested file is absent; readable title/artist/album values appear; missing values use filename/`Unknown artist`/`Unknown album`; the unreadable file produces a warning without stopping other tracks.
2. Add the second folder. Expected: tracks accumulate. Add the same canonical folder again. Expected: no duplicates.
3. Select a track with cover art. Expected: the cover appears without changing the source file. Select a track without cover art. Expected: `No cover art`, not a stale previous cover.
4. Choose **Browse by artist**, then open a group by double-click or **Open selected**. Expected: only that artist's tracks appear and the group count was correct. Choose **Back to groups**, then repeat with **Browse by album**.
5. Type in the search field. Expected: case-insensitive filtering of the current view across title, artist, album, and path. Clear it and choose **All tracks**. Include mixed-case variants of one artist/album if available; opening that group must show every variant counted by the group.
6. Open a library track. Expected: normal Open behavior replaces the session playlist with supported items from its folder and leaves playback paused.
7. Open a normal playlist, add one item with **Playlist > Add to queue**, then select a different library track and choose **Queue next**. Expected: the current item does not change; Next plays the queue-next track first, then the older FIFO item. A failed queued load preserves the current item and queue.
8. Close and restart Media. Expected: the music library is empty again and no folder is scanned until you explicitly add it. Source hashes are unchanged.
9. Disconnect the network and repeat a scan/cover read. Expected: the same local result and no network prompt or fetch.

Actual folders/formats/tags, groups, search, cover behavior, queue order, warnings, offline result, and hashes: ______.

## 3. Images, quick edit, clipboard, EXIF, and Sketch

Create a local folder containing owner-approved PNG, JPEG, WebP, GIF, and BMP files, plus audio/video and an unsupported `.txt` file. Include an animated GIF and an image with EXIF orientation if available. Record the original hashes.

1. Open each image. Confirm correct pixels, fit-without-upscaling, and readable status. Use Right/Left for case-insensitive cross-format playlist order.
2. Zoom with the wheel, `+`, and `-`; drag to pan; press `0`, `1`, and double-click. Expected: 5%–6400% clamp, deterministic pan, fit, and actual size.
3. Press R and Shift+R four times each. Expected: exact quarter turns, correct fit after rotation, original hash unchanged.
4. Zoom or pan so only part of the image is visible, then choose **Image > Crop to visible view**. Expected: the visible rectangle is cropped in memory and the original hash is unchanged. Try the command with the whole image visible; expected: an instruction to zoom/pan rather than a false crop.
5. Try 50%, 200%, and 1920 px wide resize presets. Repeat at least one preset after a quarter-turn. Expected: proportional displayed dimensions and pixels, bounded errors for impossible sizes, and no source write.
6. Choose **Save as new PNG** and first select the original path, then an existing different file. Expected: both are rejected and their hashes are unchanged. Select a new filename. Expected: a valid PNG with the edited orientation/dimensions; the original is unchanged.
7. Open a GIF with multiple frames. Expected: it plays without flicker, Space pauses, Ctrl+Left/Right steps, and L, L repeats a section. On a video, Ctrl+Right shows the next frame; Ctrl+Left may move 1/30 s instead, depending on the codec. Press I on JPEG/PNG/WebP items with and without EXIF. Expected: bounded readable fields, orientation applied to pixels, original orientation still shown, and a clear no-metadata message.
8. Rotate an image with transparency and press Ctrl+C. Paste into Paint and another owner-approved bitmap target. Expected: correct rotated dimensions, orientation, and acceptable colors.
9. Choose **Save a new PNG and open in Sketch** with Sketch installed through the owner-approved Setup launcher. Expected: a new PNG is created and the fixed `%LOCALAPPDATA%\Programs\LyfeOS\sketch\launch.exe` receives that path; the edited image opens in Sketch.
10. Repeat with the Sketch launcher absent or renamed only in a disposable test installation. Expected: a clear missing-launcher error and no fallback to Photos, Paint, a browser, or another default app. Do not rename an arbitrary executable to make the test pass.
11. Try an invalid/truncated image and an unsupported extension. Expected: a clear error and preservation of the previously open item.

Record formats, crop/resize dimensions, original/new hashes, clipboard targets, Sketch result, EXIF/GIF cases, and failures: ______. If no suitable EXIF, animated, alpha, or tagged sample is available, mark that case **blocked**, not passed.

## 4. Audio/video, volume, speed, and installed codecs

Use short local audio and video files with codecs already installed on the PC. Disconnect the network for one pass. Do not install a codec pack during the test.

1. Open each item. Expected: it loads paused at the saved volume/speed and does not play automatically.
2. Press Space to play/pause. For video, confirm the picture stays inside the child playback area with correct aspect ratio while resizing and moving between monitors.
3. Use Shift+Left/Right to seek 10 seconds, including clamping at start/end. Press Space after natural end; expected: rewind and replay.
4. Use Down/Up and M. Expected: 10-point volume steps, 0%–100% clamp, correct mute state, and readable status text.
5. Use `,` and `.` or the Navigate menu. Expected: 0.25x steps, correct audio/video rate where the installed codec supports it, and clamping at 0.5x and 2x. Record any codec that rejects a rate instead of assuming support.
6. Set a non-default volume and speed, close Media, and reopen the same item. Expected: `settings.json` contains the values and the next open uses them while remaining paused.
7. Play a video and minimize. Expected: playback pauses and the 250 ms UI timer stops. Restore and explicitly resume. Play music and minimize. Expected: the music plays on, and when the track ends the next one starts.
8. Navigate among images, audio, and video. Expected: the old engine is cleaned up without overlapping audio or video.
9. Rename a text file to `broken.mp4` and open it. Expected: a local Media Foundation error, no download, no bundled fallback, and no crash. Repeat with an unsupported installed-codec case if available and record the exact error.

Expected: local Media Foundation playback using installed codecs only. Actual formats/codecs, rates, saved values, event behavior, seek accuracy, failures, and offline result: ______.

## 5. SRT/VTT subtitles

Beside an owner-approved `movie.mp4`, create `movie.srt` and `movie.vtt` with different, easily recognized text and cues at known times (for example 1–3 seconds and 5–7 seconds). Also create a manually named subtitle file and a malformed file.

1. Open the video. Expected: same-name SRT is preferred over VTT and the status reports the cue count. Subtitles are off by default.
2. Play to the first cue and toggle subtitles on. Expected: the SRT text appears in a solid centered readable control above the video, not a blurred/transparent overlay.
3. Change text size smaller/larger through the menu. Expected: 12–48 logical-pixel clamping, no clipped text, and the new size survives restart.
4. Set positive delay. Expected: text appears later by the selected amount. Set negative delay. Expected: text appears earlier. Verify the ±10-second clamp and 500 ms steps.
5. Choose **Subtitles > Open SRT/VTT** and select the manual VTT. Expected: its text replaces the SRT track. Open the malformed file. Expected: an honest error and the previous valid track remains active.
6. Navigate to another video with no same-name subtitle. Expected: the old track is cleared and no stale text appears. Return to the first video and verify same-name loading again.
7. Test CRLF, UTF-8 BOM, multiline cues, VTT cue identifiers/settings, and a malformed block if you can create them safely. Expected: valid cues remain usable and a file with no valid cues fails clearly.

Actual file preference, cue times, delay direction, size, persistence, malformed-file behavior, rendering, and failures: ______.

**Sleep timer:** play a song and press Z. Expected: the status line says "Pauses in 30 min". Press Z again for 60, once more for off. Leave it at 30 once and check that the song pauses. Actual: ______.

**Word to flashcard:** play a film with subtitles and press W just after a line. Expected: the film pauses, a list of the words opens above the line, and after a choice the film goes on. Open Notepad, press Ctrl+Shift+P, choose **Practise flashcards**. Expected: the line with a gap, and the word as its answer. Press W and then Esc. Expected: nothing saved. Actual: ______.

**Song words:** put `song.lrc` beside `song.mp3`, with lines such as `[00:12.50]First line`. Play the song. Expected: each line shows at its time and the menu can switch the words off without changing subtitles for films. Actual: ______.

## 6. Playlist, queue, shuffle, repeat, and slideshow

1. Open a mixed folder with at least two images, one audio file, and one video. Use Right/Left. Expected: case-insensitive cross-format order and wrap under repeat all.
2. Choose **Playlist > Add to playlist** and select an item from a second folder. Expected: current item unchanged and count increases. Add two queue items. Expected: FIFO count increases without changing current media.
3. Press Right. Expected: queued items play in FIFO order and count decreases only after successful load. Queue an invalid item. Expected: current item and queue remain unchanged after the error.
4. Press S and T. Expected: shuffle preserves current media and restores order when disabled; repeat cycles all → one → off with the documented boundary behavior. Clear the queue.
5. Press F5 on a mixed folder. Expected: one image every five seconds, audio/video skipped, GIFs play while shown. Minimize and restore; expected: no burst of cached advances. Start on audio; expected: a clear `slideshow needs a current image` error.
6. Enable slideshow with repeat off and reach the last image. Expected: slideshow stops at the boundary rather than repeating errors.

Actual order, queue counts, failures, repeat/shuffle, and slideshow behavior: ______.

## 7. Video resume and settings stores

1. Close Media. Back up `%LOCALAPPDATA%\LyfeOS\Media\positions.json` and `settings.json` if present, then remove only those test files for a clean run. Do not remove other app data.
2. Open a short video, play to about 00:42, pause, and close. Expected: `positions.json` contains version 1 and a canonical path/millisecond position. Reopen. Expected: paused resume near 00:42 only after duration/metadata arrives.
3. Set a different position in a second video and return to the first. Expected: each canonical path retains its own position across restart. Let one reach its natural end; expected: its entry is removed. Audio never uses this resume mechanism.
4. Change volume, speed, subtitle enabled/size/delay, close, and restart. Expected: `settings.json` round-trips those values; mini-player mode and music folders do not persist.
5. Back up each JSON, write `not json`, and launch Media. Expected: a readable warning, no crash, and no overwrite of the corrupt file. Compare hashes, then restore the valid backups. Repeat with an out-of-range speed/subtitle value.
6. If testing two instances, record that both stores are last-writer-wins and not coordinated. Do not treat concurrent instances as a supported merge.

Actual positions, settings, restart behavior, file contents/hashes, warnings, and failures: ______.

## 8. SMTC, media keys, fallback, and mini player

1. With no conflicting application, start local audio and focus another app. Use the keyboard's media play/pause, next, and previous keys. Expected: Windows SMTC routes them to Media and the same session commands run. Inspect the Windows system media overlay: expected title and artist/album for tagged audio, title for video, and correct playing/paused state. Cover thumbnail is not implemented; do not mark it as a failure or a pass.
2. Start a second Media instance and repeat. Expected: Windows arbitrates sessions without Media installing a low-level hook or stealing another app's registration. Record the actual session behavior honestly.
3. Repeat with another owner-approved app that uses SMTC or registers media hotkeys. Expected: no Media hook or forced takeover. Record application-specific behavior and any conflict.
4. If you have a safe way to make SMTC initialization fail in an isolated test build, exercise the fallback. Expected: partial SMTC is disabled and play/pause/next registration is all-or-nothing; a conflict leaves both unregistered with a warning. Otherwise mark fallback **blocked**, not passed.
5. Close Media and confirm its SMTC session/hotkeys are released.
6. Press F2 during playback. Expected: the existing window becomes approximately 480×220 logical pixels and stays topmost over other windows. Use Space/Left/Right and menus. Press F2 again. Expected: the previous rectangle and non-topmost state return. Repeat after moving between monitors and at different DPI.
7. Minimize while a video plays in normal and mini modes. Expected: playback pauses; restore does not autoplay.

Actual SMTC metadata/keys, other-app behavior, fallback coverage, topmost/restore behavior, and failures: ______.

## 9. Local-path and privacy checks

1. From PowerShell, pass a device path such as `\\.\C:\path\to\image.png` and a non-resolving UNC path such as `\\media-invalid.invalid\share\image.png` as the first argument.
2. Expected: immediate `not a local disk path` rejection before file or network access. Do not use a real server or credentials.
3. Monitor network activity while scanning tags, reading covers/subtitles, editing images, and playing local media with the network disconnected. Expected: no app network traffic or fetch.
4. Confirm there is no background folder scan when idle and no hidden media collection. The only expected app-data files are the documented `positions.json` and `settings.json` after the relevant features are used.
5. Try a path longer than the folder picker's 260-unit buffer if you can do so safely. Expected: a visible error, not silent truncation or access to a different path.

Actual paths, errors, and observed activity: ______.

## 10. Keyboard, Narrator, shiori, contrast, and reduced motion

1. Disconnect the mouse. Complete Open, folder add, artist/album group opening, search, queue-next, playlist/queue add, shuffle, repeat, slideshow, navigation, play/pause, seek, volume, speed, mute, mini player, zoom, fit, rotation, crop, resize, save-as, Sketch, subtitle controls, copy, EXIF details, and Exit using keyboard and standard menus.
2. Run Narrator. Read the window title, menus, Open/folder dialogs, search edit, library rows, status bar, subtitle text, warnings, and EXIF message box. Expected: standard controls and row text are readable and update after commands.
3. Inspect the custom image surface and owner-drawn library rows with Narrator. Record any accessibility gap honestly; a STATIC status bar does not prove the pixels or custom rows are accessible.
4. Select library rows with keyboard focus. Expected: one rose shiori per selected row, accent text and hairline in addition to color, and a visible 2 px focus ring at 96 DPI. The ribbon never covers label/detail text; it moves the label or is omitted when space is insufficient.
5. Switch Windows Settings > Personalization > Colors between Light and Dark app modes. Expected: Media follows the per-user preference, remains readable, and defaults to light if unavailable.
6. Enable Windows high contrast. Expected: high contrast takes precedence, with readable status/search/rows/subtitles and visible focus. Change the setting while Media runs and confirm refresh.
7. Enable/disable Windows animation settings. Expected: with animations off a GIF opens paused; slideshow changes only at its explicit interval.
8. Check text and focus at 200% text scaling if supported. Record clipping and unreadable custom-drawn instructions.

Actual Narrator version, navigation, announcements, shiori/focus, contrast, and gaps: ______.

## 11. DPI, large inputs, and resource use

1. Test at 100%, 150%, and 200% scale. If possible, use two monitors with different scales and drag Media between them.
2. Expected: correct window/status/search/list/subtitle layout, refreshed fonts and row heights, no offset mouse pan, no clipped menus/status, and a shiori that never overlaps text.
3. Record cold start, folder scan, tag/cover read, image-open/edit, and save times with a stopwatch or video. Test small and large owner-approved images, tags, subtitle files, and folders. Record CPU, private working set, handles, disk activity, and UI responsiveness in Task Manager/Resource Monitor.
4. Leave an image open with slideshow off, then a paused audio/video item, for 30 minutes. Expected: no slideshow timer and no playback timer while paused/minimized; bounded memory and near-zero idle CPU. Separately verify enabled slideshow and active playback are the only timer-driven states.
5. Large folder enumeration, tag/cover reads, subtitle parsing, image decode/edit, and DIB conversion are synchronous. Record any freeze plainly; do not waive it because the app is Rust or because portable tests pass.
6. If testing a very large embedded cover picture, record parser memory honestly. The 8 MiB retained-cover limit is not a hard `lofty` parser-allocation cap.

Actual timings, resource numbers, DPI layout, and freezes: ______. No numeric target is asserted by this prototype.

## 12. Reversibility and rollback

1. Before testing, record current default apps for tested image/audio/video extensions and inspect Startup apps/services.
2. After all tests, confirm Media did not change defaults, add file associations, add autostart, install a service, or request admin rights.
3. Close Media and delete `media.exe`. Optionally delete only `%LOCALAPPDATA%\LyfeOS\Media\positions.json` and `settings.json` (or the `%APPDATA%` fallback) to remove saved positions/preferences. Confirm prior defaults still open the same files and media keys are released.
4. Delete only owner-created local test folders and JSON backups when finished. Do not delete source media, other app data, or change system codec/default-app settings as part of rollback. New PNGs created by save-as/Sketch tests remain until you explicitly delete them; Media never overwrote the originals.

Expected: only the executable, explicitly created new PNGs, and optional documented JSON files need cleanup; session library/playlist/mini state disappears on exit. Actual: ______.

## Result

Pass / fail / blocked: ______. Windows build and Media commit: ______. Attach only sanitized notes approved by the owner; never commit binaries, media, secrets, personal photos, tags, cover art, or videos. Any unrun step remains **not verified**, not a pass.
