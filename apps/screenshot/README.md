# Screenshot

Local-only Windows 11 screenshot capture with a tested headless Rust core and a thin Win32 host. Print Screen freezes the virtual desktop, drag/release puts DIB formats on the clipboard immediately, and clipboard PNG is rendered on demand. History keeps a separate compressed copy after the clipboard write. Region, monitor, active-window, and desktop modes are included; there is no recorder, cloud, telemetry, network client, admin requirement, injection, hook, or protection bypass.

**Nothing in this Screenshot change ran on Windows.** The initial capture backend is GDI. DXGI Desktop Duplication and Windows.Graphics.Capture are not implemented. Protected content remains black where Windows returns black. The approximately 100 ms interaction target, real clipboard interoperability, annotation, pinning, colour picking, vault export, OCR accuracy, history behavior, idle resources, accessibility, and anti-cheat compatibility have **not been measured on physical Windows**.

## Use

Build and start from `apps/screenshot` on Windows 11:

```powershell
cargo build --locked --release
Start-Process -FilePath (Resolve-Path .\target\release\screenshot.exe)
```

Default controls:

- **One capture, then exit:** `screenshot.exe capture` or `screenshot.exe capture text`. Helper uses these, and opening Screenshot does the same when Helper already has its hotkeys. Ctrl+Alt+P and Ctrl+Alt+K need the resident host, so they are not available then; the editor's Pin button is.
- **Print Screen:** capture an image. Drag and release to copy immediately. Hold Ctrl on release to annotate once instead.
- **Ctrl+Alt+R:** re-copy the newest retained capture. Repeated presses walk backward through history; a new capture resets to newest. Re-copy adds no history entry and saves no duplicate file.
- **Ctrl+Alt+T:** capture a region for local OCR. Release to copy recognized Unicode text, not an image. Hold **Shift** on release to copy a table: rows and columns that paste into a spreadsheet.
- **Ctrl+Alt+N:** capture a region for Notepad vault export. Release to save a PNG in `Attachments/` and copy its Markdown embed.
- **Ctrl+Alt+P:** pin the newest retained capture on top. Drag the title bar to move it, drag an edge to resize it, or use its Close button.
- **Ctrl+Alt+K:** open the screen colour picker. Move to preview a pixel and its hex value, click to copy `#RRGGBB`, or press Esc to cancel.
- Esc: cancel. Enter: commit the region. F: current monitor. 1–9: specific monitor. A: active window. D or Shift+F: desktop.

History holds at most 20 successful captures in this process. Full PNGs and thumbnails are memory-only, with a 64 MiB combined byte budget; oldest entries are evicted first. History disappears when the host exits. Automatic image files are written only when auto-save is on, including OCR source images after successful text copy. Explicit vault export always writes one attachment. The toast is text-only without auto-save; when auto-save succeeds, its PNG can supply the toast image.

Keep the host running until delayed PNG paste is complete. DIB is already available; delayed PNG can disappear if the clipboard owner exits or loses ownership.

## Annotate before copying

Annotation is **off by default**. Hold Ctrl while releasing the capture drag, or enable `screenshot.annotate`, to open the small editor. The normal hotkey remains instant when annotation is off.

- **A:** arrow. **B:** box. **L:** blur-out. **P:** freehand pen.
- **N** or **Step (N):** numbered step marker. Click once per step; markers are numbered in operation order and undo removes the newest operation.
- Existing **T:** text and **R:** redaction tools remain available. **Ctrl+Z:** undo. **Ctrl+S:** copy and also save a PNG in the save folder. Text takes western letters with accents. Blur-out turns the area into flat blocks, so letters under it cannot be read.
- **Pin:** render the current edit into a topmost window without copying it. The window has native move, resize, and close controls.
- **Enter:** render all operations into the image, then use the normal instant clipboard path. **Esc:** cancel without copying.

A document holds at most 64 operations and each pen stroke at most 4,096 points. Rendering happens before `complete_copy`, so the clipboard receives the annotated pixels, not the original frame.

## Pin and colour picker

Ctrl+Alt+P pins the newest retained capture. The editor's Pin button pins the current rendered edit instead. Pinning does not copy or save the image and does not add another history entry. Each pin is a standard topmost Win32 window: use its title bar to move it, its edges to resize while preserving the image's aspect ratio, and its Close button to dismiss it. Closing the last pin lets a one-shot host exit.

Ctrl+Alt+K freezes the desktop and shows the colour under the cursor with a swatch and uppercase `#RRGGBB` readout. Clicking copies only that hex string as Unicode text; it does not copy an image, save a file, or add history. Escape leaves the clipboard unchanged. A locked clipboard leaves the picker open so the click can be retried.

## Notepad vault export

Ctrl+Alt+N saves a timestamped PNG under the vault's `Attachments/` folder, then copies a vault-absolute Markdown embed such as `![](/Attachments/screenshot-20261221-123000-000Z.png)`. No note is created and Notepad is not launched. Names use create-new collision suffixes; existing files are never overwritten.

The default vault is `%USERPROFILE%\Documents\LyfeOS Notes`. Set `screenshot.notepad_vault` to an absolute local path to use a custom vault; an empty value selects the Notepad default. The export reuses Notepad's attachment writer and does not rebuild the vault index.

Saving happens before clipboard copying. If the clipboard stays locked, the error includes the preserved attachment path; the file is not deleted and no success notification is shown. Successful exports enter the same bounded history. Vault export does not create an additional auto-save copy.

## Local OCR

Text keeps its lines. With Shift, the place of each word decides its row and column, and a tab goes between columns. Cells with several lines become several rows. The idea comes from Text Grab (MIT); no code from it is used.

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
.\target\release\screenshot.exe config set screenshot.notepad_vault "C:\Users\Marie\Documents\LyfeOS Notes"
```

Restart the host after a change. Ctrl+Alt+R, Ctrl+Alt+T, Ctrl+Alt+N, Ctrl+Alt+P, and Ctrl+Alt+K are fixed and reserved, so the configurable capture hotkey cannot reuse them. The fixed pin and colour-picker shortcuts were checked against LyfeOS's existing global defaults. If any host key is already owned by another app, Screenshot takes one capture and exits; it never overrides the other app. Auto-save defaults to the Screenshots folder of Windows (also when Pictures is in OneDrive) when enabled without an explicit folder.

## Setup and rollback

[`setup-component.json`](setup-component.json) is a fragment for the signed Setup catalogue, not an installer and not a standalone catalogue. A release owner must merge it and package the executable before Setup installation or optional HKCU Run startup is available. Screenshot never writes HKCU itself. Disable the Setup startup feature and uninstall through Setup to roll back; remove local Settings, auto-save files, and explicitly exported vault attachments separately if desired. In-memory history needs no deletion.

## Verify and benchmark

```sh
cargo fmt -- --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo check --locked --all-targets --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo run --locked --release --bin screenshot-bench -- 20
```

The benchmark covers core crop/DIB/PNG work only. Actual Linux numbers and all samples are in [`docs/screenshot/BENCHMARK-LINUX.txt`](../../docs/screenshot/BENCHMARK-LINUX.txt); Windows capture, clipboard, overlay, annotation, pinning, colour picking, vault export, OCR, history, and hotkey latency are not measured. See [DESIGN.md](../../docs/screenshot/DESIGN.md) for architecture, memory limits, settings, and failure behavior; [OWNER-TEST.md](../../docs/screenshot/OWNER-TEST.md) for Marie's physical-PC acceptance steps; and [SBOM.md](SBOM.md) for exact dependencies, licenses, upstream URLs, and rationale.
