# Screenshot design

## Status and scope

Screenshot is a local-only Windows 11 screenshot host with a headless, tested Rust core and a thin Win32 front-end. It is a draft replacement for the Snipping Tool capture flow, not a screen recorder, cloud service, always-on editor, or protection bypass. The UI framework evaluation in PR #24 selected no framework, so this increment keeps capture, geometry, image conversion, clipboard policy, selection, saving, and annotation behind Rust traits/types and uses documented Win32 windows only at the edge.

**No physical Windows run has occurred.** The Windows front-end has been cross-compile-checked and linted for `x86_64-pc-windows-msvc`; hotkey latency, focus behavior, clipboard interoperability, protected content, anti-cheat compatibility, accessibility, and idle resources remain owner-test items. The approximately 100 ms freeze target is a budget, not a measured result.

## Defaults and capture flow

| Choice | Default |
| --- | --- |
| Hotkey | Print Screen |
| Initial mode | Drag a region |
| Clipboard | CF_DIB and CF_DIBV5 immediately; registered PNG format delayed |
| Auto-save | Off; when enabled without a folder, `%USERPROFILE%\Pictures\Screenshots` |
| Annotation | Off; hold Ctrl while releasing the mouse to open it once |
| “Copied” notification | On, with a local thumbnail |
| Sound | On; can be made silent independently |
| Autostart | Off and available only through Setup after its signed catalogue merges the supplied fragment |

For the default region mode, the hotkey captures the virtual desktop before showing the overlay. The frozen frames appear on every monitor with a crosshair and physical-pixel dimensions. Drag and release to copy; there is no confirmation click or editor in the normal path. The selection keys are:

- **Esc:** cancel without changing the clipboard.
- **F:** copy the monitor under the cursor.
- **1–9:** copy that enumerated monitor.
- **A:** copy the foreground window's bounded rectangle.
- **D** or **Shift+F:** copy the full virtual desktop.
- **Enter:** commit the current region.
- **Ctrl + mouse release:** open the optional annotation editor instead of copying immediately.

The mode keys commit immediately. Setting `screenshot.default_mode` to `monitor`, `active-window`, or `desktop` therefore captures immediately on the hotkey without a selection overlay. A zero-size region reports an error and leaves the selection active so it can be adjusted. Monitor topology is checked again at commit; a changed topology cancels with a clear error.

Active-window mode uses the foreground window's DWM extended frame bounds, with `GetWindowRect` as fallback. It crops the already captured desktop; it does not inject into, hook, or capture through another process.

## Architecture

```text
Win32 host (RegisterHotKey, blocking GetMessageW)
  ├─ WindowsCapture: monitors/DPI, foreground bounds, GDI virtual-desktop frame
  ├─ OverlayGroup: per-monitor layered, topmost, no-activate frozen surfaces
  ├─ ScreenshotSession<C: CaptureBackend, B: ClipboardBackend>
  │    ├─ SelectionMachine and physical-pixel Rect/Monitor geometry
  │    ├─ Frame crop and BGRA conversion
  │    ├─ ClipboardPayload (DIB, DIBV5, source frame)
  │    └─ optional annotation / auto-save
  ├─ WindowsClipboard: clipboard ownership, retry, delayed PNG rendering
  ├─ AnnotationEditor: explicit opt-in focus-owning window
  └─ Feedback -> notifications-core -> local Windows toast

Settings CLI/store -> settings + screenshot-config + notifications-core
Design colors/icon -> design-tokens
FakeCapture / FakeClipboard -> failure-injection integration tests
```

The initial capture backend is **GDI only** (`GetDC`, `BitBlt` with `SRCCOPY | CAPTUREBLT`, and `GetDIBits`). DXGI Desktop Duplication and Windows.Graphics.Capture are not implemented and are not claimed. GDI is the permitted fallback in this increment. Protected/DRM content is left exactly as Windows presents it to this API, normally black; there is no bypass, driver change, injection, hook, or anti-cheat interaction.

The overlay uses `WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`, `SW_SHOWNOACTIVATE`, and `MA_NOACTIVATE`. It never intentionally takes focus from the captured application. After settings, hotkey, clipboard-listener, and host initialization succeed, the host detaches its console so autostart does not leave a console window; initialization errors still have the console available. Only the explicitly requested annotation/text windows take focus. Surfaces and the original Rust-drawn icon use `design-tokens`; there is no glass, acrylic, UI blur, animation loop, or downloaded asset. The annotation **Blur** tool is an explicit image operation, not a window-effect style. There are no transitions to disable, so reduced-motion mode does not change capture behavior. Custom overlay accessibility and Narrator behavior are not yet verified; keyboard mode keys provide a non-drag path.

## Fast path, lazy PNG, and bounded memory

1. On the hotkey, capture one bounded BGRA virtual-desktop frame and monitor topology.
2. On commit, crop the selected physical-pixel rectangle and build packed bottom-up CF_DIB and CF_DIBV5 payloads, including row-stride and alpha handling.
3. Open the clipboard with bounded retry, empty it, and set CF_DIB/CF_DIBV5 first. Register `PNG` and set a null delayed-render handle. PNG encoding is not required before DIB paste.
4. Optionally auto-save after the clipboard write. A save failure produces a warning but does not roll back a successful copy.
5. Render a small local notification thumbnail and show “Copied” through notifications-core.
6. Drop the session's full desktop and selection buffers. While idle, the host blocks in `GetMessageW`; it has no capture timer or rendering loop.

`ClipboardPayload::render_png` also permits explicit on-demand encoding. For Windows delayed rendering, the host decodes its own clipboard DIB when PNG is requested instead of retaining another full frame while idle. `WM_RENDERFORMAT` renders into the clipboard session opened by Windows. `WM_RENDERALLFORMATS` opens the clipboard itself and rechecks ownership before rendering. Ownership loss clears the pending flag.

Microsoft references:

- [Clipboard operations](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-operations)
- [WM_RENDERFORMAT](https://learn.microsoft.com/en-us/windows/win32/dataxchg/wm-renderformat)
- [WM_RENDERALLFORMATS](https://learn.microsoft.com/en-us/windows/win32/dataxchg/wm-renderallformats)

The host must remain running for a delayed PNG request to be served. DIB formats are already on the clipboard; delayed formats can be lost if the owner exits or another app takes ownership. This is an owner-test interoperability case, not a claim that every paste target requests PNG.

A single frame is capped at **64 MiB** and a payload at approximately **192 MiB plus headers**. The full desktop, crop, DIBs, PNG conversion, and per-monitor overlay can coexist temporarily, so active peak memory is higher than either constant and is unmeasured. A desktop whose initial BGRA frame exceeds 64 MiB is rejected clearly; very large multi-monitor topologies therefore remain a validation item. Idle CPU/RAM and the 100 ms target are **not measured on Windows**.

Clipboard lock retry uses at most four attempts with 5, 10, and 20 ms sleeps between them (35 ms total sleeping), then returns a clear locked-clipboard error. Non-lock errors are not retried. Fake backends inject capture failure, repeated clipboard locks, non-retryable errors, monitor removal, and zero-size selections.

## Settings

Screenshot registers seven typed schemas with the existing Settings crate and registers Notification settings with both the registry and per-user backend. Unknown keys, wrong types, invalid hotkeys, and unsafe paths fail closed. Additional provider schemas are registered explicitly; the backend does not accept arbitrary unknown keys.

| Key | Values | Default |
| --- | --- | --- |
| `screenshot.hotkey` | Canonical hotkey string | `PrintScreen` |
| `screenshot.default_mode` | `region`, `monitor`, `active-window`, `desktop` | `region` |
| `screenshot.save_folder` | Empty or absolute local path | Empty |
| `screenshot.auto_save` | Boolean | `false` |
| `screenshot.sound` | Boolean | `true` |
| `screenshot.notification` | Boolean | `true` |
| `screenshot.annotate` | Boolean | `false` |

The per-user file is `%LOCALAPPDATA%\LyfeOS\Settings\config.json`, with reversible Settings history in its sibling `history.bin`. Changes are read at process start; restart Screenshot after using the CLI. The no-argument command starts the hidden host. Configuration commands work without starting capture:

```text
screenshot.exe config path
screenshot.exe config show
screenshot.exe config set screenshot.hotkey Ctrl+Alt+S
screenshot.exe config set screenshot.default_mode region
screenshot.exe config set screenshot.save_folder "C:\Users\Marie\Pictures\Screenshots"
screenshot.exe config set screenshot.auto_save true
screenshot.exe config set screenshot.sound false
screenshot.exe config set screenshot.notification true
screenshot.exe config set screenshot.annotate false
```

Hotkey validation rejects Windows-logo shortcuts, Esc, Ctrl+Alt+Delete, Ctrl+Shift+Esc, Alt+F4, Alt+Tab, Alt+Space, Alt+PrintScreen, the LyfeOS Clipboard conflict Ctrl+Alt+V, unsupported keys, and unsafe modifier combinations. An unmodified key must be Print Screen or F13–F24; a modified shortcut must include Ctrl or Alt. Validation cannot predict every other application's registration, so `RegisterHotKey` failure is also reported clearly.

## Auto-save and annotation limits

Auto-save uses UTC `screenshot-YYYYMMDD-HHMMSS-mmmZ.png` names, `create_new`, numeric suffixes rather than overwrite, and `sync_all`. It rejects relative paths, UNC/device paths, traversal, drive roots, reserved Windows names, and existing symlink/reparse-point ancestors before and after directory creation. It canonicalizes the destination before creating the file. This is not a claim of race-free handle-based directory traversal; use a per-user folder without untrusted reparse points. Files and the latest local notification thumbnail remain until the user removes them.

Annotation is deliberately minimal: arrow, box, text, blur, redact, and undo. It is bounded to 64 operations and 256 text characters. The core accepts printable ASCII and newlines; the current text-input window is single-line printable ASCII. Unicode text, shapes beyond these tools, layers, cropping after annotation, and a full image editor are non-goals for this increment. Enter copies the annotated image; Esc cancels without replacing the clipboard.

## Setup, reversibility, and dependencies

[`apps/screenshot/setup-component.json`](../../apps/screenshot/setup-component.json) is a **component fragment**, not a standalone signed catalogue. A Setup release owner must merge it into the `components` array of the signed `lyfeos-catalogue-v1` catalogue and package `screenshot/screenshot.exe` at that path. Until then, installation and autostart are unavailable. The fragment declares only the optional `startup` feature (`FeatureKind::Startup`); Setup owns any HKCU Run write, the feature is off until explicitly enabled, and Screenshot itself never writes the Run key. A Setup contract test merges and validates the fragment with a test core component.

Rollback is to disable the Setup startup feature, uninstall the component through Setup when available, and stop the process. User data can be removed separately from Settings, `%LOCALAPPDATA%\LyfeOS\Screenshot\thumbnails`, and the chosen auto-save folder. No admin, service, driver, Defender exclusion, or security-setting change is part of the design.

Every resolved Linux/Windows package, exact version, declared license, upstream URL, target, and rationale is recorded in [`apps/screenshot/SBOM.md`](../../apps/screenshot/SBOM.md), with shared provenance in [`docs/THIRD_PARTY.md`](../THIRD_PARTY.md). No GPL/LGPL/AGPL/SSPL expression appears in the resolved third-party graphs. Undeclared first-party license metadata is not a redistribution grant. No binaries, secrets, media, Python, cloud client, telemetry, or network runtime were added.

## Verification and evidence

Linux tests cover negative coordinates, mixed DPI, selection/cancel/commit, zero-size input, monitor removal, BGRA stride/alpha conversion, DIB/DIBV5 headers and round trips, PNG, delayed payloads, retry/backoff, failure injection, safe names/paths, annotation bounds, original icon pixels, Settings persistence/validation, and notification thumbnails/silent delivery. Windows targets compile the real GDI, hotkey, overlay, annotation, toast, and clipboard code.

Run from the repository root:

```text
cargo fmt --manifest-path apps/screenshot/Cargo.toml -- --check
cargo test --manifest-path apps/screenshot/Cargo.toml --locked --all-targets
cargo clippy --manifest-path apps/screenshot/Cargo.toml --locked --all-targets -- -D warnings
cargo check --manifest-path apps/screenshot/Cargo.toml --locked --all-targets --target x86_64-pc-windows-msvc
cargo clippy --manifest-path apps/screenshot/Cargo.toml --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo test --manifest-path crates/screenshot-config/Cargo.toml --locked
cargo test --manifest-path apps/settings/Cargo.toml --locked
cargo test --manifest-path apps/notifications/Cargo.toml --locked
cargo test --manifest-path apps/setup/Cargo.toml --locked
```

The benchmark harness is `cargo run --manifest-path apps/screenshot/Cargo.toml --locked --release --bin screenshot-bench -- 20`. Actual Linux results on an Intel Xeon Platinum 8581C, 20 iterations of a 1920×1080 fixture cropped to 1000×600: crop median 0.479 ms, DIB+DIBV5 median 0.949 ms, PNG median 5.401 ms. These are core-only Linux numbers, not Windows capture/clipboard/latency results and not measurements on Marie's Ryzen PC. All samples and commands are in [`BENCHMARK-LINUX.txt`](BENCHMARK-LINUX.txt).

Physical acceptance steps, including Discord/Paint/Word paste, mixed DPI, negative coordinates, monitor unplug, locked clipboard, DRM black content, an untouched anti-cheat game, idle resources, autostart, and rollback are in [`OWNER-TEST.md`](OWNER-TEST.md).
