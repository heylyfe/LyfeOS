# Screenshot

Local-only Windows 11 screenshot capture with a tested headless Rust core and a thin Win32 host. Print Screen freezes the virtual desktop, drag/release puts DIB formats on the clipboard immediately, and PNG is rendered on demand. Region, monitor, active-window, and desktop modes are included; there is no recorder, cloud, telemetry, network client, admin requirement, injection, hook, or protection bypass.

The initial Windows capture backend is GDI. DXGI Desktop Duplication and Windows.Graphics.Capture are not implemented. Protected content remains black where Windows returns black. The approximately 100 ms interaction target, real clipboard interoperability, idle resources, accessibility, and anti-cheat compatibility have **not been measured on physical Windows**.

## Use

Build and start from `apps/screenshot` on Windows 11:

```powershell
cargo build --locked --release
Start-Process -FilePath (Resolve-Path .\target\release\screenshot.exe)
```

Default controls:

- Drag and release: copy a region. Hold Ctrl on release to annotate once.
- Esc: cancel. Enter: commit the region.
- F: current monitor. 1–9: specific monitor. A: active window. D or Shift+F: desktop.
- A “Copied” toast with a local thumbnail is on by default. Auto-save, persistent annotation, and autostart are off.

Keep the host running until delayed PNG paste is complete. DIB is already available; delayed PNG can disappear if the clipboard owner exits or loses ownership.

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

Restart the host after a change. If Print Screen is already owned by another app, the host reports the registration conflict; choose another validated shortcut such as Ctrl+Alt+S. Auto-save defaults to `%USERPROFILE%\Pictures\Screenshots` when enabled without an explicit folder.

## Setup and rollback

[`setup-component.json`](setup-component.json) is a fragment for the signed Setup catalogue, not an installer and not a standalone catalogue. A release owner must merge it and package the executable before Setup installation or optional HKCU Run startup is available. Screenshot never writes HKCU itself. Disable the Setup startup feature and uninstall through Setup to roll back; remove local Settings, thumbnails, and auto-save files separately if desired.

## Verify and benchmark

```sh
cargo fmt -- --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo check --locked --all-targets --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo run --locked --release --bin screenshot-bench -- 20
```

The benchmark covers core crop/DIB/PNG work only. Actual Linux numbers and all samples are in [`docs/screenshot/BENCHMARK-LINUX.txt`](../../docs/screenshot/BENCHMARK-LINUX.txt); Windows capture, clipboard, overlay, and hotkey latency are not measured. See [DESIGN.md](../../docs/screenshot/DESIGN.md) for architecture, memory limits, settings, and failure behavior; [OWNER-TEST.md](../../docs/screenshot/OWNER-TEST.md) for Marie's physical-PC acceptance steps; and [SBOM.md](SBOM.md) for exact dependencies, licenses, upstream URLs, and rationale.
