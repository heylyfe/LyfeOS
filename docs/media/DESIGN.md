# Media design

Status: playlist/queue, video resume, slideshow, and fail-soft global media keys implemented on `vibe/media-queue-99a57b`, starting from `vibe/main` at `9dab71a`. **Nothing ran on Windows.** MSVC compilation and Clippy are cross-checks only; real playback, codecs, clipboard interoperability, hotkeys, Narrator, DPI, resume-file behavior, responsiveness, and resource use remain owner acceptance tests.

## Goal and non-goals

Media combines image viewing and media playback in one local app. It opens common images with zoom, pan, playlist previous/next, quarter-turn rotation, DIB clipboard copy, and EXIF details. Audio and video use Windows Media Foundation rather than bundled codecs. A session playlist supports a FIFO queue, shuffle, and repeat; videos remember their last position; images have a simple slideshow.

Non-goals: cloud sync, telemetry, accounts, updates, Python, network media, recursive library indexing, editing/save-back, format conversion, animated GIF playback, persistent playlist editing, default-app registration, autostart, admin operations, DRM bypass, low-level keyboard hooks, or a bundled codec pack. Media does not set itself as the default app. It has no service or worker process. Its only persistent app data is the bounded video-resume JSON file.

## Framework and visual defaults

[PR 24's framework evaluation](../design/UI-FRAMEWORK-EVALUATION.md) explicitly selects no framework. Media therefore uses documented Win32 controls, GDI DIB drawing, and Media Foundation rather than introducing egui/WinUI/WPF or claiming a shared-framework winner. Standard menus, dialogs, message boxes, and the STATIC status control retain native keyboard/UI Automation behavior; the custom image surface still needs accessibility validation.

The visual direction is Japanese-inspired and restrained: warm solid surfaces, dark ink, a thin accent, square corners, generous empty space, and an original programmatic icon. Colors come directly from `design_tokens::ui::UiTheme`; the icon reads the shared rose palette, and Windows light/dark/high-contrast detection is unchanged. There is no glass, blur, gradient, stock artwork, external icon, or perpetual animation. Reduced-motion settings therefore have no app animation to trigger; slideshow advancement is explicit and can be stopped with F5.

Defaults chosen for this prototype:

- The read-only per-user `AppsUseLightTheme` preference selects light/dark tokens, with light as fallback. Windows high contrast takes precedence and selects `Theme::high_contrast()`; system color/settings changes refresh the theme. There is no manual theme picker or persisted override, and Media never writes the registry.
- Images start fitted and centered without upscaling. Zoom is clamped to 0.05–64. Fit remains fitted across viewport changes; manual zoom/pan leaves fit mode. Rotation is in 90-degree steps and does not write the source file.
- GIF displays only its first frame. This avoids unexpected perpetual animation; animated GIF playback is a future explicit decision.
- Opening a file/folder creates a session playlist from every supported item in that folder, sorted by Unicode lowercase name then full path. Previous/next crosses media kinds. **Repeat all** is the default and wraps; shuffle starts off. Scans are one level deep and include supported regular files only. Opening another folder replaces the playlist and resets queue/repeat/shuffle.
- Audio/video opens paused at 100% volume. Minimizing during playback pauses it. Volume keys change by 0.1 and mute is explicit.
- Slideshow advances one image every five seconds and filters to Image items only. It stops at a repeat-off boundary and when non-image navigation occurs.
- Initial window size is 1100×750 logical pixels at 96 DPI, scaled for the creation DPI. PerMonitorV2 awareness is requested and `WM_DPICHANGED` applies the suggested window rectangle.

## Modules and data flow

| Module | Responsibility |
|---|---|
| `library` | Canonical local paths, extension classification, folder scan, playlist order, FIFO queue, shuffle/repeat, failure-atomic candidate selection |
| `positions` | Versioned bounded video-resume store, temporary-file JSON replacement, corrupt-store rejection |
| `image` | Bounded format detection/decoding, EXIF parsing and display, EXIF orientation, pixel rotation |
| `view` | Fit/actual-size state, zoom clamp, pan, rotation-aware layout |
| `playback` | `MediaBackend` trait, backend errors, playback snapshots/status |
| `session` | Headless open/step/add/queue/transform/copy/play commands, resume coordination, slideshow clock, state-preserving failures |
| `icon` | Original RGBA icon generation using `design_tokens::ui::UiTheme` and the shared rose palette |
| `platform/windows` | HWND, menus, global hotkeys, mouse, drag-drop, timers, DIB painting, standard status control |
| `platform/windows/backend` | Media Foundation engine, local byte stream, event callback, play/pause/seek/volume/mute |
| `platform/windows/clipboard` | Bounded clipboard open retry and global-memory ownership |
| `platform/windows/dib` | RGBA to bottom-up BGRA DIB conversion and alpha blending |

`MediaSession` owns the current `MediaLibrary`, loaded image or playback snapshot, `ImageView`, `PositionStore`, pending resume, and slideshow clock. Portable integration tests drive it with fake backends. The Windows host translates input into session commands and redraws; platform crates do not own navigation, resume, or slideshow policy.

Opening an image decodes and validates the new item before closing the old playback engine. Opening audio/video asks the backend to create and load the replacement engine before shutting down the old one. The `MediaBackend::open` contract requires an error to preserve the previous item; fake-backend regression tests verify that session and queue state remain on the prior item after injected failures. `close` is infallible. Clipboard, decode, and resume-store errors are shown in the status bar and are never reported as success.

## Playlist, queue, shuffle, and repeat

`MediaLibrary` stores item indices in playlist `order` and a `VecDeque` FIFO `queue`; it does not duplicate path strings for queued entries. Candidate selection is read-only. The current index and queue front are committed only after the new image/backend load succeeds, so a broken queued item does not consume or reorder the queue.

- **Add to playlist** appends a newly selected local item without changing the current item. Existing paths are reused rather than duplicated.
- **Add to queue** appends to the FIFO. Next consumes the queue front before ordinary playlist order. Previous does not consume the queue. Clear queue empties it without changing the current item.
- **Repeat all** wraps at both boundaries. **Repeat one** reopens the current item when Next/Previous is requested. **Repeat off** returns no candidate at a boundary. A nonempty queue takes precedence over repeat-one.
- **Shuffle** performs an in-place Fisher–Yates shuffle of playlist indices with a small seeded xorshift generator; it is not a cryptographic RNG. The current item stays current, and the title uses its shuffled position. Disabling shuffle restores the original folder/append order. Identical seeds produce identical orders in portable tests.
- Playlist, queue, repeat, and shuffle are session-only. Video resume entries are the only persisted playlist-related data.

## Video resume store

The default file is `%LOCALAPPDATA%\LyfeOS\Media\positions.json`, with `%APPDATA%` as fallback. It is a version-1 JSON document containing at most **256** canonical video paths and millisecond positions, with a **1 MiB** read limit. New entries beyond 256 evict the oldest insertion (FIFO); updating an entry does not change its eviction order. Audio never reads or writes these entries.

A saved position is pending when a video opens. Media does not seek until the backend reports a finite duration, avoiding premature seeks and accidental erasure of the saved value. A valid position smaller than the duration is sought once while still paused. A position at/past duration or zero is forgotten. Explicit seek cancels a pending resume. Ended videos are removed rather than resumed at the end.

The session records fresh backend snapshots on navigation, refresh, pause, and seek. The host flushes on open/step/seek/play-pause/close and approximately every **20 × 250 ms** while playing. Writes use a same-directory process-specific temporary file, `write_all`, `sync_all`, and `std::fs::rename` replacement; Windows replacement/fallback behavior remains an owner test rather than an atomicity claim. Errors leave the previous file in place and produce a status warning; a close that cannot flush remains open so the error is visible.

A corrupt, duplicate-path, wrong-version, oversized, or over-capacity store is rejected and never overwritten. Persistence then remains memory-only with a persistent status warning. If no per-user folder is available, the same nonfatal warning is shown. Multiple simultaneous Media instances are not coordinated; the last writer can overwrite another instance's resume updates.

## Slideshow and global media keys

Slideshow uses the existing 250 ms window timer only while enabled, displaying an image, and not minimized. Five seconds of accumulated ticks requests `step_images`, which filters playlist order to Image items and skips audio/video. Manual navigation resets the accumulated interval. A repeat-off boundary disables slideshow rather than producing repeated errors. Minimizing kills the timer and preserves partial elapsed time for restore.

Global play/pause and next use `RegisterHotKey` on the main HWND with `MOD_NOREPEAT` and the standard media virtual-key codes. Registration is all-or-nothing: if play/pause fails, next is not registered; if next fails after play/pause succeeded, play/pause is immediately unregistered. Both are unregistered before window destruction and on drop. `WM_HOTKEY` calls the same session commands as Space/Next.

This prevents Media from successfully duplicating another application's Win32 hotkey registration; it does not claim control over other applications' private low-level hooks. Media installs no hook, does not override a conflicting registration, and leaves both keys unused with an accessible warning. Physical conflict testing remains required.

## Image pipeline and limits

`image` uses `image = 0.25.9` with default features disabled and only BMP/GIF/JPEG/PNG/WebP enabled. `kamadak-exif = 0.6.1` reads EXIF from JPEG/PNG/WebP containers. Limits are applied before and during decoding:

| Limit | Value |
|---|---:|
| Encoded input | 128 MiB |
| Width and height | 16,384 each |
| Total pixels | 40,000,000 |
| Decoder allocation | 256 MiB |
| EXIF fields | 64 |
| Characters per displayed EXIF value | 256 |

EXIF orientation is applied to pixels while the original orientation tag remains visible in details. Rotation changes the in-memory RGBA image only. Clipboard copy exports the currently rotated image as a packed 32-bit bottom-up BI_RGB DIB, with alpha blended against the active token background. Clipboard open is attempted five times; allocation and clipboard ownership are guarded so error paths release resources.

AVIF is not enabled. `image`'s AVIF routes would add `ravif`/`rgb` or `dav1d`/`mp4parse` with additional native, MPL, and BSD review obligations. `zenavif` was rejected for its AGPL/commercial licence. `oxideav-av1` and `av1oxide` were deferred because no pinned source, licence, and conformance audit was completed for this PR; their upstream completeness and performance claims are not relied on. This is a deliberate format exclusion, not a claim that no licence-safe AVIF decoder can ever be adopted.

**Responsiveness limitation:** file reading, folder enumeration, image decode, rotation, and DIB creation are synchronous on the UI thread. A large image can block input. Resume JSON is small and bounded but its periodic synchronous flush can also cause a short UI pause. There is no background decode worker, incremental decode, frame cache, or measured performance budget yet.

## Media Foundation pipeline

The Windows backend initializes COM in the UI apartment and calls `MFStartup` with `MFSTARTUP_NOSOCKET`. `MediaLibrary` canonicalizes paths and rejects UNC, verbatim UNC, and device namespaces before opening. `MFCreateFile` opens the local file read-only with fail-if-not-exist semantics. The engine receives that byte stream through `SetSourceFromByteStream`, an empty URL, `MF_MEDIA_ENGINE_CALLBACK`, and `MF_MEDIA_ENGINE_PLAYBACK_HWND` set with `SetUINT64`.

`SetAutoPlay(false)` is called before `Load`. Events arrive through a callback that posts a private message to the main host HWND; `MF_MEDIA_ENGINE_PLAYBACK_HWND` separately names the video child, whose static window procedure must not receive host commands. COM calls remain on the host thread. Position, duration, volume, mute, and ended state are refreshed into a portable snapshot. Ended items rewind when Play is requested. Engine and notification references are shut down/released on replacement and drop; setup errors explicitly shut down a partially created replacement engine.

Microsoft reference: [MF_MEDIA_ENGINE_PLAYBACK_HWND](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-media-engine-playback-hwnd) and the related Media Engine documentation. No ffmpeg, mpv, VLC, DirectShow filter, codec installer, or separate worker is used, so there is no worker licence to record. Filename extensions only choose audio/video handling; installed Windows codecs determine actual support. A codec error must be shown locally and must never trigger a download.

Real Media Foundation behavior is unverified: source-bytestream codec selection, audio-only rendering with a hidden playback HWND, video child-HWND sizing, event ordering, seek accuracy, resume-after-metadata, protected content, and cleanup all require the owner runbook.

## Privacy, safety, and rollback

- Only explicit Open, playlist-add, command-line, or drag-drop paths are read. There is no background scan or hidden collection.
- Paths are canonical local paths; UNC/device paths are rejected. Media Foundation starts without sockets and receives no remote URL.
- No telemetry, crash reporter, analytics, cloud client, updater, or network fetch exists.
- No registry write, file association, default-app change, startup registration, service, schedule, admin request, or source-file write exists.
- Rotation and clipboard copy do not alter the source. EXIF details are read-only.
- The only app-data write is the bounded video-resume JSON file. Rollback is to close Media, delete the executable, and optionally delete `%LOCALAPPDATA%\LyfeOS\Media\positions.json`; existing Photos/Media Player associations were never changed.

## Verification evidence and limits

On Linux with Rust/Cargo 1.100.1, **30 portable tests** pass. They cover all enabled image formats using generated bytes, animated-GIF first-frame behavior, EXIF orientation/metadata, dimension rejection, rotation, deterministic view transforms, playlist ordering/wrapping, FIFO queue consumption and failed-load atomicity, deterministic shuffle, repeat off/all/one, unsupported/missing paths, fake playback and clipboard commands, failed replacement preservation, image-only slideshow timing, resume-after-metadata, resume JSON round trips, ended clearing, corrupt-store rejection, FIFO capacity, unsupported-backend errors, token contrast, high-contrast AAA text, and generated icon pixels. Linux `cargo clippy --locked --all-targets -- -D warnings` passes. MSVC `cargo check --locked --all-targets` and strict Clippy pass for `x86_64-pc-windows-msvc`.

These checks do not execute Windows code. No claim is made about real decoding through Win32, clipboard paste targets, Media Foundation codecs, audio/video synchronization, global-hotkey conflict behavior, resume-after-metadata on a real engine, JSON rename replacement, Narrator, mixed DPI, high-contrast refresh, idle resources, startup latency, or large-file responsiveness. Use [OWNER-TEST.md](OWNER-TEST.md); unrun steps remain unverified.

Every direct and transitive resolved package, exact version, declared licence, upstream URL, target, and rationale is in [apps/media/SBOM.md](../../apps/media/SBOM.md), with a summary in [docs/THIRD_PARTY.md](../THIRD_PARTY.md). `Cargo.lock` pins versions and checksums. No GPL/LGPL/AGPL/SSPL package appears in the resolved metadata; this is not a complete source-security or legal audit.
