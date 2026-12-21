# Screenshot design

Status: implemented headless core plus GDI Win32 front-end. The initial capture shipped in merged PR #85; this change is its history/local-OCR follow-up on branch `vibe/screenshot-history-ocr-baad06`. No Windows execution or latency claim is made. There is no recorder.

## Goals and non-goals

Print Screen should freeze a stable desktop image, let the user drag a region, and put standard image formats on the clipboard on release without an editor or confirmation dialog. The interaction target is approximately 100 ms, but that target is **not measured on Windows**. DIB is offered immediately; clipboard PNG encoding is deferred until a PNG format is requested. History separately compresses a retention copy only after the clipboard write, and that extra cost is also unmeasured on Windows. Region, monitor, active-window, and full-desktop modes are supported.

Follow-ups add a bounded in-memory capture history and offline OCR text copy. Ctrl+Alt+R re-copies retained images; Ctrl+Alt+T captures a region and copies recognized Unicode text. These are fixed shortcuts and are reserved by `screenshot-config`.

Non-goals: screen recording, cloud, telemetry, runtime network access, Python, admin, injection, cross-process hooks, DRM/protected-content bypass, or anti-cheat evasion. Protected windows remain black where Windows returns black. Autostart is opt-in through Setup's HKCU Run conventions; Screenshot does not write the Run key itself.

## Workspace layout and dependencies

`apps/screenshot` follows `apps/clipboard`: library modules, `src/main.rs`, `src/windows*`, integration tests under `tests/`, a component README, SBOM, and Setup fragment. Shared hotkey validation lives in `crates/screenshot-config`. `crates/design-tokens` supplies colors, spacing, radii, and typography. The existing `apps/settings` crate supplies validated per-user settings and change notifications. `apps/notifications` supplies the toast abstraction and the current Windows toast backend; no new UI framework is introduced.

The design is Japanese-inspired: solid warm surfaces, dark ink, a restrained vermilion selection accent, square-ish corners, original programmatic crosshair/icon drawing, and no glass, blur, gradients, or stock media. Capture surfaces have no app-drawn animation loop or transitions; toast animation is OS-controlled, and reduced-motion/Narrator behavior remains a physical Windows acceptance test.

All upstream crates, exact versions, licenses, URLs, and rationale are recorded in `apps/screenshot/SBOM.md` and `docs/THIRD_PARTY.md`. The main binary has no GPL dependency. No binaries, models, language packs, media, or secrets are committed.

## Modules

| Module | Responsibility |
|---|---|
| `geometry`, `monitor` | Virtual-desktop coordinates, negative origins, mixed-DPI monitor rectangles, crop intersection and scaling |
| `image` | BGRA stride/alpha handling, DIB construction, packed BGRA conversion, bounded PNG encode/decode and thumbnail generation |
| `capture` | Headless capture trait, frame metadata, failure injection |
| `clipboard` | Image/text clipboard traits, DIB/PNG payload builder, bounded lock retry and backoff |
| `selection` | Start, drag, adjust, commit, and Escape-cancel state machine, including zero-size rejection |
| `session` | Coordinates capture, crop, image/OCR commit outcomes, clipboard, and auto-save |
| `history` | Last-20 capture entries, full PNG plus thumbnail, 64 MiB budget, oldest-first eviction, newest-to-oldest iteration |
| `ocr` | Local OCR trait/fake, source-image preparation, text validation, text-copy orchestration |
| `save` | Validated file names, traversal-safe paths, unique auto-save names, atomic PNG writes |
| `feedback` | Copied/text-copied notifications and non-fatal history/save warnings |
| `config` / `screenshot-config` | Hotkey parsing, dangerous/conflicting combination rejection, reserved history/OCR shortcuts, settings defaults |
| `windows` | Thin Win32 host, hotkeys, layered overlays, GDI capture, clipboard owner, OCR worker, and history re-copy wiring |
| `windows/ocr` | Windows.Media.Ocr adapter using the existing `windows` crate |

## Capture and clipboard sequence

1. `RegisterHotKey` receives Print Screen or the configured validated shortcut. The host captures the virtual desktop once and stores a BGRA frame with bounded memory. No screen recorder or continuous capture loop exists.
2. A topmost layered window covers every monitor in virtual-screen coordinates, including negative origins. It draws a crosshair, solid dimming, selection rectangle, and dimensions. It does not intentionally activate or steal focus from the captured application. Escape cancels; monitor/window/desktop keys select alternate modes.
3. Release commits the selection. The session crops the frozen frame and the clipboard owner offers `CF_DIB`/`CF_DIBV5` immediately. The host stays alive to serve delayed formats.
4. Clipboard PNG is encoded lazily only when a paste target requests it. DIB paste therefore does not wait for PNG compression. The clipboard owner also supports on-demand delayed rendering; exiting or losing clipboard ownership can make a delayed PNG unavailable.
5. A successful image capture enters history and optionally auto-saves. Feedback says `Copied`; a small thumbnail is used only when an auto-saved PNG exists. Without auto-save, history thumbnails remain in memory and the toast is text-only.

GDI is the implemented capture backend. DXGI Desktop Duplication and Windows.Graphics.Capture are explicit future backend work, not claimed features. A monitor disappearing during selection fails the commit without replacing the clipboard. Zero-size selections are cancelled. Clipboard locks use bounded retry with backoff, then a clear error and no false success notification.

## Capture history

`CaptureHistory` stores at most **20 successful image or OCR source captures**. Each entry contains the compressed full PNG, an in-memory thumbnail, and the source dimensions. The full PNG is necessary to reconstruct DIB/PNG clipboard payloads for re-copy; storing only thumbnails would make re-copy lossy.

The combined full-PNG and thumbnail byte budget is **64 MiB**. Retention PNG compression runs after the DIB clipboard write; it is separate from lazy clipboard PNG rendering and may occupy the host thread. Insertion evicts oldest entries first until both count and byte limits hold. An individual image larger than the budget is not retained, and the user receives a non-fatal history warning. History is process-local and disappears on exit. Re-copy adds no entry and writes no auto-save file; a successful re-copy advances the cursor toward older entries.

Ctrl+Alt+R copies the newest retained capture. Repeated presses walk backward through retained entries and stop at the oldest. A new capture resets the cursor to newest. The cursor lives in the headless history core; newest-to-oldest iteration, backward walking, oldest stopping, and reset are covered by portable tests. If decoding or clipboard writing fails, the host reports the error rather than claiming success.

No thumbnail or history files are written. Image files exist only when auto-save is enabled. This replaces the earlier thumbnail-file-cache idea; there is no cache directory to roll back.

## Offline OCR

Ctrl+Alt+T starts the same frozen-frame region selection in OCR mode. On commit, the source region is cropped and prepared before recognition. Recognition runs on a dedicated worker thread with an explicitly initialized COM multithreaded apartment. The current host waits for that worker before opening the clipboard; the selection overlay is already closed, and fully asynchronous OCR remains future work. The host thread performs the actual Unicode clipboard write.

OCR uses **Windows.Media.Ocr.OcrEngine**, accessed through the existing `windows = 0.101.0` crate with `Media_Ocr`, `Graphics_Imaging`, `Storage_Streams`, `Security_Cryptography`, and `Win32_System_Com` features. The crate is MIT OR Apache-2.0 and was already in the workspace dependency graph; Screenshot now declares it directly. No new native OCR library, Python, model file, network service, or downloaded language pack is introduced. `TryCreateFromUserProfileLanguages` uses recognizer languages installed for the Windows user. `MaxImageDimension` is respected by scaling large source images before recognition.

The OCR adapter converts the cropped frame to a `SoftwareBitmap`, creates an in-memory buffer with `CryptographicBuffer`, calls `RecognizeAsync`, and waits on the worker thread. The engine's recognized text retains its line breaks. This is an OS-provided local recognizer, not a bundled OCR model; recognition availability and accuracy depend on installed Windows languages and are not verified here. API references: [OcrEngine](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine?view=winrt-26100), [MaxImageDimension](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine.maximagedimension?view=winrt-26100), and [TryCreateFromUserProfileLanguages](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine.trycreatefromuserprofilelanguages?view=winrt-26100).

Validation happens **before opening the clipboard**. No installed recognizer language, recognition failure, empty recognized text, or invalid text leaves existing clipboard contents unchanged. Text is limited to **1,000,000 UTF-8 bytes**; null and unsupported control characters are rejected. Valid text is written as null-terminated UTF-16LE `CF_UNICODETEXT`, using the same bounded clipboard-lock retry as image copy.

After successful text copy, an OCR source image is auto-saved only if auto-save is enabled, then enters the same bounded history. Save/history warnings do not turn a successful text copy into failure. Feedback says `Text copied`. Re-copying an OCR history entry copies its source **image**, not recognized text; recognized text is not retained in history.

## Settings and safety

Settings providers expose `screenshot.hotkey`, `default_mode`, `save_folder`, `auto_save`, `sound`, `notification`, and `annotate`. Defaults: Print Screen, region, auto-save off, sound on, notifications on, annotate off. Auto-save defaults to `%USERPROFILE%\Pictures\Screenshots` if enabled without an explicit folder. Setup alone controls optional startup. Annotate is a deliberate modifier/settings action, not an automatic editor.

Hotkey validation rejects unparsable shortcuts, dangerous combinations, conflicts, and the reserved Ctrl+Alt+R/Ctrl+Alt+T shortcuts. File saving rejects traversal and invalid names, creates the chosen directory only when needed, avoids overwriting existing files, and writes via a temporary file plus rename. All state is per-user; no admin or service is required.

## Verification boundaries

Linux formatting, strict Clippy, headless tests, fake-backend failure injection, and benchmark harnesses exercise portable logic. Compile-only MSVC check/Clippy exercises Windows code paths when that target is installed. Fake capture/clipboard/OCR tests cover capture failure, locked clipboard retry/exhaustion, monitor removal, zero-size selection, history eviction/re-copy payloads, OCR no-text/error behavior, Unicode validation, and large-image scaling.

They do **not** prove real Windows capture, hotkey latency, overlay focus behavior, clipboard interoperability, OCR recognition accuracy, installed-language behavior, protected-content handling, idle resource use, accessibility, or anti-cheat compatibility. See `OWNER-TEST.md` for the required physical-PC checks and `BENCHMARK-LINUX.txt` for honestly labelled Linux core numbers.
