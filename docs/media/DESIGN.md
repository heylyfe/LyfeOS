# Media design

Status: music library, non-destructive quick edit/Sketch handoff, SRT/VTT subtitles, saved volume/speed, topmost mini player, and SMTC integration are implemented on `vibe/media-followups-99a57b`, starting from `vibe/main` at `a05f327`. **Forty-three portable tests and Linux/MSVC strict Clippy plus MSVC compile-checks pass. Nothing ran on Windows.** Real tags/codecs, SMTC/system overlay, mini-player, subtitle rendering, Sketch/clipboard interoperability, Narrator, DPI, cleanup, responsiveness, and resource use remain owner acceptance tests.

## Goal and non-goals

Media combines image viewing/quick edit and media playback in one local app. It opens common images with zoom, pan, playlist previous/next, quarter-turn rotation, DIB clipboard copy, EXIF details, crop/resize, and save-as PNG. Audio and video use Windows Media Foundation rather than bundled codecs. A session playlist supports a FIFO queue, queue-next, shuffle, and repeat; videos remember their last position; images have a simple slideshow. An opt-in music library reads local tags and cover art. Videos can use same-name or manually selected SRT/VTT subtitles.

Non-goals: cloud sync, telemetry, accounts, updates, Python, network media, recursive library indexing, overwriting source images or existing save destinations, format conversion beyond PNG save-as, persistent playlist editing, default-app registration, autostart, admin operations, DRM bypass, low-level keyboard hooks, codecs, or a bundled media framework. Media does not set itself as the default app. It has no service or worker process.

## Framework and visual defaults

[PR 24's framework evaluation](../design/UI-FRAMEWORK-EVALUATION.md) explicitly selects no framework. Media therefore uses documented Win32 controls, GDI DIB drawing, Media Foundation, and SMTC rather than introducing egui/WinUI/WPF or claiming a shared-framework winner. Standard menus, dialogs, message boxes, Edit, ListBox, and STATIC controls retain native keyboard/UI Automation behavior; custom image pixels and owner-drawn rows still need accessibility validation.

Colors, fonts, and metrics come directly from `design_tokens::ui::UiTheme`, `Metrics`, and `fonts`. Windows high contrast takes precedence, then the per-user app light/dark preference, with light as fallback. There is no manual theme picker or persisted override. Surfaces are solid; there is no glass, blur, gradient, stock artwork, external icon, or perpetual animation.

The music list is a standard ListBox with owner-drawn rows. The selected row uses `shiori_layout`: a rose 4×12 px bookmark at 96 DPI, accent text, and an accent hairline. The ribbon moves the label or is omitted when space is insufficient; it never covers text. Focus uses the shared 2 px `focus_ring`, scaled with DPI. Row height, fonts, and focus metrics refresh on DPI changes.

Defaults chosen for this follow-up:

- Music folders are explicit, session-only, and non-recursive; nothing is scanned at startup. Missing tag values use filename/`Unknown artist`/`Unknown album`.
- Subtitles default off, 20 logical pixels, zero delay. SRT is preferred over VTT for the same basename. Positive delay makes text later.
- Volume defaults to 100%, speed to 1x, and speed steps to 0.25x within 0.5x–2x. Volume, speed, and subtitle preferences persist; mini player does not.
- Mini player starts off and uses the existing HWND at 480×220 logical pixels, topmost only while enabled.
- Quick resize offers 50%, 200%, and 1920 px wide with proportional height. Crop uses the visible zoom/pan rectangle. Save-as and Sketch handoff always create a new PNG.

## Modules and data flow

| Module | Responsibility |
|---|---|
| `library` | Canonical local paths, extension classification, folder scan, playlist order, FIFO/queue-next, shuffle/repeat, failure-atomic candidate selection |
| `music` | `TagReader` trait, `lofty` adapter, opt-in folder scans, track model, artist/album groups, search, on-demand cover reads |
| `edit` | `ImageOps` trait, pure-Rust crop/rotate/resize/PNG save, create-new destination checks, `AppLauncher` and fixed Sketch path |
| `subtitles` | Bounded SRT/VTT parser, `SubtitleBackend` trait, same-name discovery, cues, signed-delay lookup, subtitle preferences |
| `settings` | Versioned bounded JSON for volume, rate, and subtitle preferences; corrupt-store rejection |
| `positions` | Versioned bounded video-resume store, temporary-file JSON replacement, corrupt-store rejection |
| `image` | Bounded format detection/decoding, EXIF parsing/display, EXIF orientation, pixel rotation |
| `view` | Fit/actual-size state, zoom clamp, pan, rotation-aware layout, visible-crop geometry |
| `playback` | `MediaBackend` trait, atomic open-with-volume/rate contract, backend errors, playback snapshots/status |
| `session` | Headless open/step/add/queue/edit/subtitle/play commands, resume coordination, slideshow clock, state-preserving failures |
| `icon` | Original RGBA icon generation using `UiTheme` and the shared rose palette |
| `platform/windows` | HWND, menus, dialogs, owner-drawn library, mini player, subtitle control, mouse, drag-drop, timers, DIB painting |
| `platform/windows/system_media` | HWND SMTC interop, text metadata/status, button events, cleanup and fallback decision |
| `platform/windows/backend` | Media Foundation engine, local byte stream, event callback, play/pause/seek/volume/mute/rate |
| `platform/windows/clipboard` | Bounded clipboard open retry and global-memory ownership |
| `platform/windows/dib` | RGBA to bottom-up BGRA DIB conversion and alpha blending |

`MediaSession` owns the current `MediaLibrary`, `MusicLibrary`, loaded image or playback snapshot, `ImageView`, `PositionStore`, `MediaSettings`, optional `SubtitleTrack`, pending resume, and slideshow clock. Portable integration tests drive it with fake backends. The Windows host translates input into session commands and redraws; platform crates do not own navigation, library filtering, editing, subtitle timing, or persistence policy.

Opening an image decodes and validates the new item before closing the old playback engine. Opening audio/video asks the backend to create, load, and configure the replacement engine before shutting down the old one. Saved volume/rate are part of `open_with_settings`, so a configuration error follows the same failure-atomic contract as `open`: the previous session item remains current. Clipboard, decode, tag, subtitle, edit, launch, and store errors are shown in the status bar and are never reported as success.

## Music library

`MusicLibrary::add_folder` canonicalizes the selected local folder, rejects non-folders and duplicate canonical folders, and enumerates one level only. Supported audio paths are sorted case-insensitively. The library is capped at 16,384 paths and each input file at 512 MiB. Tag errors are collected as warnings and skipped; if no readable track remains, the folder is not added.

`TagReader` separates `read_tags` from `read_cover`. The `lofty` 0.24.0 adapter uses `ParseOptions::read_properties(false)`, so title/artist/album parsing does not scan audio streams. Default features are disabled. Cover art is read only for the selected row, with at most 8 MiB retained and decoded through the existing image limits. **`lofty` can temporarily parse a larger embedded picture before the retention check; the 8 MiB value is not a hard parser-allocation cap.**

`LibraryBrowse::{All, Artists, Albums}` and an optional group filter produce owned `LibraryRow` values. Groups show track counts. Search is case-insensitive across title, artist, album, and path. Track rows sort by title, artist, album, then path. The host owns only the current browse/filter/search selection and a single decoded cover DIB.

Opening a library track follows normal Open behavior: it replaces the session playlist with supported items from that track's folder and starts playing the track. Queue-next canonicalizes the selected track, requires an existing playlist and an audio item, deduplicates the playlist path, and pushes its index at the front of the FIFO `VecDeque`. Current media does not change. Queue consumption still occurs only after a successful load; when nothing opens, the queue stays as it was.

The folder picker uses `SHBrowseForFolderW` with local-filesystem-only flags and a 260-unit path buffer. Longer selections fail visibly rather than being truncated. Scanning, tag parsing, and cover decoding are synchronous on the UI thread and can block interaction.

## Image pipeline and quick edit

`image` uses `image = 0.25.9` with default features disabled and only BMP/GIF/JPEG/PNG/WebP enabled. `kamadak-exif = 0.6.1` reads EXIF from JPEG/PNG/WebP containers. Existing encoded/pixel/dimension/allocation limits remain unchanged.

`ImageOps` defines crop, rotate, resize, and PNG save. `PureRustImageOps` implements them with the existing `image` crate. Crop rectangles must be nonempty and inside the source. Resize validates the same axis/pixel limits as decoding. `MediaSession::crop_to_view` rotates the in-memory image into view orientation, intersects the current layout with the viewport, and rejects a full-image no-op with instructions to zoom or pan.

Save-as requires a `.png` destination. It canonicalizes the source and existing destination/parent, rejects the original and every existing file, encodes in memory within the 128 MiB limit, then uses `OpenOptions::create_new(true)` to close race conditions. Write/sync failure attempts to remove the partial new file. This is create-new protection, not a claim of atomic replacement.

`AppLauncher` abstracts the Sketch handoff. The session first saves the edited image as a new PNG, then calls only `sketch_launcher_path(install_root)`, normally `%LOCALAPPDATA%\Programs\LyfeOS\sketch\launch.exe`, with the saved path as one argument. `ProcessAppLauncher` requires a regular file and starts it directly with no shell/default-app lookup. A missing launcher fails visibly and leaves the successfully saved PNG in place. Clipboard copy remains a separate DIB operation.

AVIF is not enabled. Optional `image` AVIF routes would add separate native/MPL/BSD review obligations; `zenavif` is AGPL/commercial, and other candidates lack a completed pinned provenance/conformance audit.

## Subtitles

`SubtitleBackend` separates same-name discovery from manual file loading. `FileSubtitles` tries `.srt`, `.vtt`, `.SRT`, and `.VTT` beside the video, in that order. Files are UTF-8, UTF-16 with a byte-order mark, or else Windows-1252, at most 4 MiB, with at most 10,000 cues, eight lines and 512 characters per cue. SRT comma and VTT dot timestamps are supported, including `MM:SS.mmm` and `HH:MM:SS.mmm`; VTT cue settings after the end timestamp are ignored. Malformed blocks and non-ending cues are skipped. A file with no valid cues is an error.

`SubtitleTrack::text_at` subtracts signed delay from the playback position. Positive delay therefore displays text later; negative delay displays it earlier. Delay is clamped to ±10 seconds and text size to 12–48 logical pixels. Subtitles default off. Manual load replaces the track only after a successful parse, so a failure preserves the previous track. Navigation clears the old track before same-name autoload; a subtitle error does not prevent video playback.

The host displays active text in a centered STATIC child above the video with a solid `UiTheme::surface` brush and shared UI font. It is not transparent, glass, or blurred. Actual Media Foundation position/event ordering and subtitle readability remain Windows owner tests.

## Playback settings, mini player, and Windows media integration

`MediaSettings` is a version-1 JSON document capped at 64 KiB. It stores volume (0–1), rate (0.5–2), and subtitle enabled/size/delay. Invalid, corrupt, wrong-version, or out-of-range data is set aside as `settings.damaged.json` and the defaults are used. The default path is `%LOCALAPPDATA%\LyfeOS\Media\settings.json`, with `%APPDATA%` fallback. `flush_state` writes positions then settings; an error remains visible and close stays open. Multiple instances are last-writer-wins.

`PlaybackSnapshot` now includes rate. The Media Foundation adapter calls `SetPlaybackRate`/`GetPlaybackRate`; session commands clamp to 0.5x–2x and the host changes rate by 0.25x. Saved volume/rate are applied while the replacement engine is being configured, before the old engine is shut down.

Mini player is host-local session state. F2 saves the current window rectangle and calls `SetWindowPos` with `HWND_TOPMOST` at 480×220 logical pixels. The second press restores the rectangle with `HWND_NOTOPMOST`. A failed restore retains the saved rectangle for retry. There is no second window process, injection, or low-level hook.

`SystemMedia` uses `RoGetActivationFactory` and `ISystemMediaTransportControlsInterop::GetForWindow` for the main HWND. It publishes music title/artist/album or video title text, playback status, and Play/Pause/Next/Previous handlers. Button events post a private window message and follow the same session commands as the UI. Thumbnail/cover publication is not implemented. SMTC setup errors disable any partially initialized control before the host tries the older all-or-nothing `RegisterHotKey` fallback. If either fallback registration conflicts, both stay unregistered and a warning is shown. Actual Windows routing, overlay content, focus behavior, and conflicts with other apps are unverified.

## Playlist, resume, and slideshow

Existing playlist behavior is retained. Playlist order and a `VecDeque` FIFO queue store item indices rather than duplicate path strings. Next consumes the queue front before ordinary playlist order; queue-next inserts at that front. Repeat all wraps, repeat one reopens the current item, and repeat off stops at boundaries. Shuffle uses deterministic seeded Fisher–Yates order in the headless core. Playlist, queue, repeat, shuffle, and music folders are session-only.

The video resume store remains a bounded version-1 JSON file of at most 256 entries and 1 MiB. A saved position is sought only after a finite duration arrives. Ended/zero positions are removed. Audio never uses video resume entries.

Slideshow still advances one image every five seconds through Image items only, stops at repeat-off boundaries and while minimized, and uses the existing 250 ms timer only for active playback/slideshow. An animated GIF is decoded one frame at a time (`src/animation.rs`), so memory does not grow with its length; going back decodes again from the start. Loops check the position every 30 ms, so a section can overrun its end by about that much. Stepping uses Media Engine `FrameStep`, or moves 1/30 s when a decoder refuses.

## Media Foundation pipeline

The Windows backend initializes COM in the UI apartment and calls `MFStartup` with `MFSTARTUP_NOSOCKET`. `MediaLibrary` canonicalizes paths and rejects UNC, verbatim UNC, and device namespaces before opening. `MFCreateFile` opens the local file read-only with fail-if-not-exist semantics. The engine receives that byte stream through `SetSourceFromByteStream`, an empty URL, `MF_MEDIA_ENGINE_CALLBACK`, and `MF_MEDIA_ENGINE_PLAYBACK_HWND` set with `SetUINT64`.

`SetAutoPlay(false)` is called before `Load`. Saved volume/rate are applied to the replacement engine before the old engine is shut down. Events arrive through a callback that posts a private message to the main host HWND. Position, duration, volume, mute, rate, and ended state are refreshed into a portable snapshot. Engine and notification references are shut down/released on replacement and drop; setup errors explicitly shut down a partially created replacement engine.

Microsoft references: [MF_MEDIA_ENGINE_PLAYBACK_HWND](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-media-engine-playback-hwnd), [IMFMediaEngine::SetPlaybackRate](https://learn.microsoft.com/en-us/windows/win32/api/mfmediaengine/nf-mfmediaengine-imfmediaengine-setplaybackrate), and [ISystemMediaTransportControlsInterop](https://learn.microsoft.com/en-us/windows/win32/api/systemmediatransportcontrolsinterop/nn-systemmediatransportcontrolsinterop-isystemmediatransportcontrolsinterop). No ffmpeg, mpv, VLC, DirectShow filter, codec installer, or separate worker is used. Real source-bytestream codec selection, rate support by codec, event ordering, seek accuracy, resume-after-metadata, protected content, SMTC, and cleanup all require the owner runbook.

## Privacy, safety, and rollback

- Only explicit Open, playlist-add, library-folder, subtitle, save, command-line, or drag-drop paths are read. There is no background scan, hidden collection, or default music folder.
- Paths are canonical local paths; UNC/device paths are rejected. Media Foundation starts without sockets and receives no remote URL. Tag/subtitle parsers have no network client.
- No telemetry, crash reporter, analytics, cloud client, updater, or network fetch exists. `lofty`'s `log` facade has no installed logger or telemetry sink.
- No registry write, file association, default-app change, startup registration, service, schedule, admin request, or source-file overwrite exists.
- Quick edit changes memory only until a new PNG is explicitly created. Existing destinations and originals are rejected. Sketch receives only the fixed per-user launcher and new PNG path.
- Persistent writes are limited to bounded video-resume and settings JSON files. Rollback is to close Media, delete the executable, and optionally delete `%LOCALAPPDATA%\LyfeOS\Media\positions.json` and `settings.json`; existing Photos/Media Player associations were never changed.

## Verification evidence and limits

On Linux with Rust/Cargo 1.100.1, **43 portable tests** pass. They cover generated image formats and ID3/cover fixtures, real `lofty` tag/cover reading, fake tag failures, opt-in/non-recursive scans, artist/album groups and search, queue-next ordering, fake image operations, crop/resize/rotate, create-new save protection, fixed Sketch arguments and failed-save behavior, SRT/VTT parsing, signed delay, same-name discovery, fake subtitle success/failure, settings round trips and corrupt-store rejection, saved volume/rate, existing playlist/queue/resume/slideshow behavior, token contrast, and generated icons. Formatting and strict Linux/MSVC Clippy pass. MSVC `cargo check --locked --all-targets` passes for `x86_64-pc-windows-msvc`.

**`cargo-deny` and `cargo-audit` are not installed; those licence/advisory scans were not run.** `cargo metadata` was used for the exact package/declared-licence inventory, and no GPL/LGPL/AGPL/SSPL expression appears. This is not a complete source-security or legal audit.

These checks do not execute Windows code. No claim is made about real tag containers, cover artwork, Win32 owner-draw/Narrator behavior, clipboard paste targets, Sketch launching, Media Foundation codecs/rate, subtitle timing/rendering, SMTC/system overlay, global-hotkey fallback conflicts, mini-player topmost behavior, JSON rename replacement, mixed DPI, high-contrast refresh, idle resources, startup latency, or large-file responsiveness. Use [OWNER-TEST.md](OWNER-TEST.md); unrun steps remain unverified.

Every direct and transitive resolved package, exact version, declared licence, upstream URL, target, and rationale is in [apps/media/SBOM.md](../../apps/media/SBOM.md), with a summary in [docs/THIRD_PARTY.md](../THIRD_PARTY.md). `Cargo.lock` pins versions and checksums.
