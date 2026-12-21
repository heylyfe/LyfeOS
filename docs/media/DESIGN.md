# Media design

Status: implemented portable core plus a thin Win32/Media Foundation front-end on `vibe/media-99a57b`. **Nothing ran on Windows.** MSVC compilation and Clippy are cross-checks only; real playback, codecs, clipboard interoperability, Narrator, DPI, responsiveness, and resource use remain owner acceptance tests.

## Goal and non-goals

Media combines the roadmap's image-viewer and media-player backlog items into one local app. It opens common images with zoom, pan, same-folder previous/next, quarter-turn rotation, DIB clipboard copy, and EXIF details. Audio and video use Windows Media Foundation rather than bundled codecs.

Non-goals: cloud sync, telemetry, accounts, updates, Python, network media, recursive library indexing, editing/save-back, format conversion, animation, playlists, default-app registration, autostart, admin operations, DRM bypass, or a bundled codec pack. Media does not set itself as the default app. It has no persistent state, cache, service, or worker process.

## Framework and visual defaults

[PR 24's framework evaluation](../design/UI-FRAMEWORK-EVALUATION.md) explicitly selects no framework. Media therefore uses documented Win32 controls, GDI DIB drawing, and Media Foundation rather than introducing egui/WinUI/WPF or claiming a shared-framework winner. Standard menus, dialogs, message boxes, and the STATIC status control retain native keyboard/UI Automation behavior; the custom image surface still needs accessibility validation.

The visual direction is Japanese-inspired and restrained: warm solid surfaces, dark ink, a thin sky accent, square corners, generous empty space, and an original programmatic icon. Colors come from `crates/design-tokens`; there is no glass, blur, gradient, stock artwork, external icon, or perpetual animation. Reduced-motion settings therefore have no app animation to trigger.

Defaults chosen for this prototype:

- The read-only per-user `AppsUseLightTheme` preference selects light/dark tokens, with light as fallback. Windows high contrast takes precedence and selects `Theme::high_contrast()`; system color/settings changes refresh the theme. There is no manual theme picker or persisted override, and Media never writes the registry.
- Images start fitted and centered without upscaling. Zoom is clamped to 0.05–64. Fit remains fitted across viewport changes; manual zoom/pan leaves fit mode. Rotation is in 90-degree steps and does not write the source file.
- GIF displays only its first frame. This avoids unexpected perpetual animation; animated GIF playback is a future explicit decision.
- Folder order is Unicode lowercase name then full path as a tie-breaker. Previous/next wraps but stays within Image, Audio, or Video. Scans are one level deep and include supported regular files only.
- Audio/video opens paused, at 100% volume, with a 250 ms status timer only while loading/playing and the window is not minimized. Minimizing during playback pauses it. Volume keys change by 0.1 and mute is explicit.
- Initial window size is 1100×750 logical pixels at 96 DPI, scaled for the creation DPI. PerMonitorV2 awareness is requested and `WM_DPICHANGED` applies the suggested window rectangle.

## Modules and data flow

| Module | Responsibility |
|---|---|
| `library` | Canonical local-path validation, extension classification, non-recursive scan, deterministic ordering, same-kind wrapped navigation |
| `image` | Bounded format detection/decoding, EXIF parsing and display, EXIF orientation, pixel rotation |
| `view` | Fit/actual-size state, zoom clamp, pan, rotation-aware layout |
| `playback` | `MediaBackend` trait, backend errors, playback snapshots/status |
| `session` | Headless open/step/transform/copy/play commands and state-preserving failures |
| `theme`, `icon` | Token-backed light/dark/high-contrast colors and original RGBA icon generation |
| `platform/windows` | HWND, menus, keys, mouse, drag-drop, timers, DIB painting, standard status control |
| `platform/windows/backend` | Media Foundation engine, local byte stream, event callback, play/pause/seek/volume/mute |
| `platform/windows/clipboard` | Bounded clipboard open retry and global-memory ownership |
| `platform/windows/dib` | RGBA to bottom-up BGRA DIB conversion and alpha blending |

`MediaSession` owns the current `MediaLibrary`, loaded image or playback snapshot, and `ImageView`. Portable integration tests drive it with fake backends. The Windows host translates input into session commands and redraws; platform crates do not own navigation or transform policy.

Opening an image decodes and validates the new item before closing the old playback engine. Opening audio/video asks the backend to create and load the replacement engine before shutting down the old one. The `MediaBackend::open` contract requires an error to preserve the previous item; a fake-backend regression test verifies that session state remains on the prior item after an injected failure. `close` is infallible. Clipboard and decode errors are shown in the status bar and are never reported as success.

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

EXIF orientation is applied to pixels while the original orientation tag remains visible in details. Rotation changes the in-memory RGBA image only. Clipboard copy exports the currently rotated image as a packed 32-bit bottom-up BI_RGB DIB, with alpha blended against the token background. Clipboard open is attempted five times; allocation and clipboard ownership are guarded so error paths release resources.

AVIF is not enabled. `image`'s AVIF routes would add `ravif`/`rgb` or `dav1d`/`mp4parse` with additional native, MPL, and BSD review obligations. `zenavif` was rejected for its AGPL/commercial licence. `oxideav-av1` and `av1oxide` were deferred because no pinned source, licence, and conformance audit was completed for this PR; their upstream completeness and performance claims are not relied on. This is a deliberate format exclusion, not a claim that no licence-safe AVIF decoder can ever be adopted.

**Responsiveness limitation:** file reading, folder enumeration, image decode, rotation, and DIB creation are synchronous on the UI thread. A large image can block input. There is no background decode worker, incremental decode, frame cache, or measured performance budget yet. These are follow-up work, not hidden claims.

## Media Foundation pipeline

The Windows backend initializes COM in the UI apartment and calls `MFStartup` with `MFSTARTUP_NOSOCKET`. `MediaLibrary` canonicalizes paths and rejects UNC, verbatim UNC, and device namespaces before opening. `MFCreateFile` opens the local file read-only with fail-if-not-exist semantics. The engine receives that byte stream through `SetSourceFromByteStream`, an empty URL, `MF_MEDIA_ENGINE_CALLBACK`, and `MF_MEDIA_ENGINE_PLAYBACK_HWND` set with `SetUINT64`.

`SetAutoPlay(false)` is called before `Load`. Events arrive through a callback that posts a private message to the main host HWND; `MF_MEDIA_ENGINE_PLAYBACK_HWND` separately names the video child, whose static window procedure must not receive host commands. COM calls remain on the host thread. Position, duration, volume, mute, and ended state are refreshed into a portable snapshot. Ended items rewind when Play is requested. Engine and notification references are shut down/released on replacement and drop; setup errors explicitly shut down a partially created replacement engine.

Microsoft reference: [MF_MEDIA_ENGINE_PLAYBACK_HWND](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-media-engine-playback-hwnd) and the related Media Engine documentation. No ffmpeg, mpv, VLC, DirectShow filter, codec installer, or separate worker is used, so there is no worker licence to record. Filename extensions only choose audio/video handling; installed Windows codecs determine actual support. A codec error must be shown locally and must never trigger a download.

Real Media Foundation behavior is unverified: source-bytestream codec selection, audio-only rendering with a hidden playback HWND, video child-HWND sizing, event ordering, seek accuracy, protected content, and cleanup all require the owner runbook.

## Privacy, safety, and rollback

- Only explicit Open, command-line, or drag-drop paths are read. There is no background scan or hidden collection.
- Paths are canonical local paths; UNC/device paths are rejected. Media Foundation starts without sockets and receives no remote URL.
- No telemetry, crash reporter, analytics, cloud client, updater, or network fetch exists.
- No registry write, file association, default-app change, startup registration, service, schedule, admin request, or source-file write exists.
- Rotation and clipboard copy do not alter the source. EXIF details are read-only.
- The app writes no settings or media cache. Rollback is to close Media and delete the executable; existing Photos/Media Player associations were never changed.

## Verification evidence and limits

On Linux with Rust/Cargo 1.100.1, 22 portable tests pass. They cover all enabled image formats using generated bytes, animated-GIF first-frame behavior, EXIF orientation/metadata, dimension rejection, rotation, deterministic view transforms, case-insensitive same-kind navigation/wrapping, unsupported/missing paths, fake playback and clipboard commands, failed replacement preservation, unsupported-backend errors, token contrast, high-contrast AAA text, and generated icon pixels. Linux `cargo clippy --locked --all-targets -- -D warnings` passes. MSVC `cargo check --locked --all-targets` and strict Clippy pass for `x86_64-pc-windows-msvc`.

These checks do not execute Windows code. No claim is made about real decoding through Win32, clipboard paste targets, Media Foundation codecs, audio/video synchronization, narrative accessibility, mixed DPI, high-contrast refresh, idle resources, startup latency, or large-file responsiveness. Use [OWNER-TEST.md](OWNER-TEST.md); unrun steps remain unverified.

Every direct and transitive resolved package, exact version, declared licence, upstream URL, target, and rationale is in [apps/media/SBOM.md](../../apps/media/SBOM.md), with a summary in [docs/THIRD_PARTY.md](../THIRD_PARTY.md). `Cargo.lock` pins versions and checksums. No GPL/LGPL/AGPL/SSPL package appears in the resolved metadata; this is not a complete source-security or legal audit.
