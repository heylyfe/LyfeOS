# Screenshot

Local-only Windows 11 screenshot capture with a tested headless Rust core and a thin Win32 host. Print Screen freezes the virtual desktop, drag/release puts DIB formats on the clipboard immediately, and clipboard PNG is rendered on demand. History keeps a separate compressed copy after the clipboard write. Region, monitor, active-window, and desktop modes are included; there is no recorder, cloud, telemetry, network client, admin requirement, injection, hook, or protection bypass.

**Nothing in the history/OCR follow-up ran on Windows.** The initial capture backend is GDI. DXGI Desktop Duplication and Windows.Graphics.Capture are not implemented. Protected content remains black where Windows returns black. The approximately 100 ms interaction target, real clipboard interoperability, OCR accuracy, history behavior, idle resources, accessibility, and anti-cheat compatibility have **not been measured on physical Windows**.

## Use

Build and start from `apps/screenshot` on Windows 11:

```powershell
cargo build --locked --release
Start-Process -FilePath (Resolve-Path .\target\release\screenshot.exe)
```

Default controls:

- **Print Screen:** capture an image. Drag and release to copy a region. Hold Ctrl on release to annotate once.
- **Ctrl+Alt+R:** re-copy the newest retained capture. Repeated presses walk backward through history; a new capture resets to newest. Re-copy adds no history entry and saves no duplicate file.
- **Ctrl+Alt+T:** capture a region for local OCR. Release to copy recognized Unicode text, not an image.
- Esc: cancel. Enter: commit the region. F: current monitor. 1–9: specific monitor. A: active window. D or Shift+F: desktop.

History holds at most 20 successful captures in this process. Full PNGs and thumbnails are memory-only, with a 64 MiB combined byte budget; oldest entries are evicted first. History disappears when the host exits. Image files are written only when auto-save is on, including OCR source images after successful text copy. The toast is text-only without auto-save; when auto-save succeeds, its PNG can supply the toast image.

Keep the host running until delayed PNG paste is complete. DIB is already available; delayed PNG can disappear if the clipboard owner exits or loses ownership.

## Local OCR

OCR uses **Windows.Media.Ocr.OcrEngine through the `windows` 0.101.0 crate** (MIT OR Apache-2.0), already recorded in the SBOM. It uses recognizer languages installed in the Windows user profile; no model, language pack, or other content is downloaded by Screenshot. No native OCR library, Python, cloud service, or new OCR package is required. Large images are reduced to the engine's reported maximum dimension. Recognition runs on a worker thread; Unicode text is copied on the host thread.

If no installed language matches, recognition fails, or no text is found, the clipboard is left unchanged. OCR text is limited to 1,000,000 bytes and rejects null/unsupported control characters. Accuracy and installed-language behavior require physical Windows testing.

## Settings

The no-argument command starts the host. These commands only inspect or change the shared per-user Settings store:

```powershell
.\target\release\screenshot.exe config path
.\target\release\screenshot.exe config show
.\target\release\screenshot.exe config set screenshot.hotkey Ctrl+Alt+S
.\target\release\screenshot.exe config set screenshot.default_mode region
.\target\release\screenshot.exe config set screenshot.save_folder "C:\Users\Marie\Pictures\Screenshots"
.\target\release\screenshot.exe config set screenshot.auto_save true
.\target\release\screenshot.exe config set screenshot.sound false
.\target\release\screenshot.exe config set screenshot.notification true
.\target\release\screenshot.exe config set screenshot.annotate false
```

Restart the host after a change. Ctrl+Alt+R and Ctrl+Alt+T are fixed and reserved, so the configurable capture hotkey cannot reuse them. If Print Screen is already owned by another app, the host reports the registration conflict; choose another validated shortcut such as Ctrl+Alt+S. Auto-save defaults to `%USERPROFILE%\Pictures\Screenshots` when enabled without an explicit folder.

## Setup and rollback

[`setup-component.json`](setup-component.json) is a fragment for the signed Setup catalogue, not an installer and not a standalone catalogue. A release owner must merge it and package the executable before Setup installation or optional HKCU Run startup is available. Screenshot never writes HKCU itself. Disable the Setup startup feature and uninstall through Setup to roll back; remove local Settings and auto-save files separately if desired. In-memory history needs no deletion.

## Verify and benchmark

```sh
cargo fmt -- --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo check --locked --all-targets --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo run --locked --release --bin screenshot-bench -- 20
```

The benchmark covers core crop/DIB/PNG work only. Actual Linux numbers and all samples are in [`docs/screenshot/BENCHMARK-LINUX.txt`](../../docs/screenshot/BENCHMARK-LINUX.txt); Windows capture, clipboard, overlay, OCR, history, and hotkey latency are not measured. See [DESIGN.md](../../docs/screenshot/DESIGN.md) for architecture, memory limits, settings, and failure behavior; [OWNER-TEST.md](../../docs/screenshot/OWNER-TEST.md) for Marie's physical-PC acceptance steps; and [SBOM.md](SBOM.md) for exact dependencies, licenses, upstream URLs, and rationale.
