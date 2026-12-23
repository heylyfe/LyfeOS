# Sketch

Sketch is a local-only Rust painting app for Windows 11, written as a clean-room replacement for Microsoft Paint. It runs at user level and does not change Windows. The core is headless and tested on Linux; the Win32 host is behind `cfg(windows)`.

## Verification status — read first

**NOTHING RAN ON WINDOWS.** Pen pressure, tilt, speed, latency, and idle CPU were **not tested on a physical PC**. No Windows performance numbers are claimed. Linux unit tests and an `x86_64-pc-windows-msvc` compile/clippy check do not prove Windows behavior, OpenRaster interoperability, pen input, accessibility, or idle power use.

The custom-drawn panels have keyboard alternatives, but Narrator/UI Automation behavior and 100%/200% DPI layout still require owner testing. Do not treat this draft as accessibility-certified.

## Phase A included

- Sparse 64×64 premultiplied RGBA8 tiles, canvases up to 8192×8192, and dirty-tile repaint regions.
- Raster layers and isolated one-level groups; add, delete, duplicate, rename, reorder, hide, opacity, lock, alpha lock, clipping, merge down, and flatten.
- Normal, Multiply, Screen, Overlay, Darken, Lighten, Color Dodge, Color Burn, Add, Soft Light, Hard Light, Difference, Hue, Saturation, Color, and Luminosity blending.
- Dab brushes with round, soft, and pixel tips; size, hardness, opacity, flow, spacing, jitter, wet-edge approximation, pressure/tilt/speed curves, weighted stabilisation, and lazy-mouse string mode.
- Built-in Pencil, Ink pen, Marker, Airbrush, Soft round, Watercolour-ish, Pixel, and Eraser presets. Watercolour is a dab/wet-edge approximation, not a fluid simulation.
- Line, rectangle, ellipse, and polyline shapes with fill/outline; vertical, horizontal, quad, and 2–16-spoke radial symmetry with a movable centre.
- Rectangle, ellipse, lasso, and magic-wand selections; all/none/invert, feather, clipped painting, and move/scale/rotate/flip with nearest or bilinear sampling.
- Fill bucket with tolerance, current-layer/all-layer sampling, contiguous mode, and 0–5 px bounded horizontal/vertical gap closing; eyedropper.
- HSV wheel and square, HEX input, 16 recent colours, foreground/background swap, and GIMP `.gpl` palette import/export.
- Per-action tile-snapshot undo/redo with oldest-history eviction and a retained-memory cap.
- OpenRaster `.ora` save/load, one-layer PNG open, flattened PNG export, and two-minute changed-document recovery snapshots.
- Zoom 1–3200%, nearest sampling above 200%, pan, rotated/flipped view, and a high-zoom pixel grid.
- Win32 pointer input with pen pressure/tilt/eraser and coalesced history, mouse pressure fallback, GDI `SetDIBitsToDevice`, custom original icons, solid design-token themes, and a blocking message loop with no idle render timer.

Wintab is deliberately deferred to Phase B. The app has no network code, cloud service, telemetry, admin operation, hook, or injection.

## Build and test

Use Rust **1.89 or newer**. The manifest retains the requested `rust-version = "1.85"`, but every zip 9.x release currently declares a newer minimum; zip 9.10.0 requires Rust 1.89. Claiming a Rust 1.85 build would therefore be false.

```powershell
cd apps\sketch
cargo build --locked --release
.\target\release\sketch.exe
```

```sh
cargo test --locked
cargo fmt --package sketch -- --check
cargo clippy --locked --all-targets -- -D warnings
rustup target add x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

Run the benchmark with `cargo run --locked --release --bin sketch-bench`. It performs 10,000 60 px dabs on a 4096×4096 canvas and reports elapsed time, Linux peak RSS when available, tile count, and estimated canvas bytes. It explicitly prints `windows_runtime_tested=false`.

One release-mode Linux sandbox run recorded **3210.878261 ms**, **69,824,512 bytes peak RSS**, 4096 allocated tiles, and 67,403,832 estimated canvas bytes. This is a single sandbox sample, not a Ryzen 5 9600X/RX 9060 XT result and not a Windows number.

## Shortcuts

| Input | Action |
|---|---|
| B / E / G / I | Brush / Eraser / Fill / Eyedropper |
| M / Shift+M / L / W | Rectangle select / Ellipse select / Lasso / Magic wand |
| V | Move selection contents |
| `[` / `]` | Decrease / increase brush size |
| Ctrl+Z / Ctrl+Shift+Z or Ctrl+Y | Undo / redo |
| Ctrl+N / Ctrl+O / Ctrl+S | New (asks for the size) / open / save |
| Ctrl+Shift+E | Export flattened PNG |
| X | Swap foreground and background colours |
| H | Flip the view horizontally |
| Ctrl+0 | Fit canvas |
| Space+drag or middle-drag | Pan |
| R+drag / Ctrl+R | Rotate view / reset view rotation |
| Mouse wheel | Zoom at pointer; scroll over brush or layer lists |
| Tab | Collapse or restore both panels |
| C then click | Move the symmetry centre |
| Shift+click Symmetry while radial | Edit 2–16 spokes |
| Alt while painting | Eyedropper |
| Ctrl+A / Ctrl+D / Ctrl+Shift+I | Select all / none / invert |
| F | Feather selection |
| Ctrl+Shift+R / Ctrl+Shift+S | Rotate / scale selection contents |
| Ctrl+Shift+F / Alt+Shift+F | Flip selection contents horizontally / vertically |
| Ctrl+Shift+B | Toggle nearest/bilinear selection sampling |
| F2 | Rename active layer |

The toolbar also exposes line, rectangle, ellipse, and polyline tools. The right panel exposes brush options, fill sampling and gap closing, shape fill, colour palettes, layer groups, blend modes, opacity, locks, clipping, merge, and flatten. Select a group before **+Layer** to add a child to that group.

## Files and preferences

- Brush JSON: `%APPDATA%\LyfeOS\Sketch\brushes`. Missing built-ins are created on startup; existing files are not overwritten. Edit the nine `pressure_to_*`, `tilt_to_*`, and `speed_to_*` curves in a copy or in place. Files are validated and limited to 64 KiB.
- Recovery: `%LOCALAPPDATA%\LyfeOS\Sketch\recovery\recovery.ora` and `recovery.json`. A one-shot timer is armed only after a change. The next startup offers recovery; an explicit successful save dismisses it.
- Shared settings: `%LOCALAPPDATA%\LyfeOS\Settings\config.json`, through the existing Settings crate. No HKLM or admin write is used.

```powershell
.\target\release\sketch.exe config show
.\target\release\sketch.exe config set sketch.memory_cap_mb 2048
.\target\release\sketch.exe config set sketch.autosave_seconds 120
.\target\release\sketch.exe config set appearance.theme dark
.\target\release\sketch.exe config set appearance.theme high-contrast
.\target\release\sketch.exe path\to\image.ora
```

The default retained-memory cap is 1 GiB (64–4096 MiB configurable), and the default recovery interval is 120 seconds (30–3600 configurable). The cap covers the retained document, selection, and undo/redo snapshots. Temporary action snapshots, compositing, PNG encoding, and shape buffers can transiently exceed it. History stores sparse tile snapshots before and after each action, not a command journal; oldest entries are evicted first.

## Formats and limits

- `.ora` follows the OpenRaster zip/PNG/`stack.xml` structure and includes `mergedimage.png`. Sketch-specific lock/alpha-lock/clipping attributes use a private XML namespace; other apps may ignore them. Krita/GIMP/MyPaint interoperability is an owner-test item, not a claim.
- PNG input is normalized to 8-bit RGBA and becomes one layer. Export is flattened 8-bit RGBA. There is no 16-bit mode in Phase A.
- `.gpl` import/export implements the open GIMP palette text format.
- Selection masks are not stored in OpenRaster. Groups are isolated and limited to one level in the UI. Gap closing joins bounded horizontal/vertical runs; it is not general line art repair.
- CPU rendering is intentional for v1. Full-canvas composites and large transforms can be expensive. No GPU, CUDA, animation timeline, text tool, layer masks, filters, PSD import, or Wintab support is included yet.
- Setup installs only `sketch/sketch.exe` as an app component. It adds no startup task, shell extension, file association, service, or system-wide setting.

See [ROADMAP-SKETCH.md](ROADMAP-SKETCH.md) for later phases, [SBOM.md](SBOM.md) for the complete dependency inventory, and [NOTICES.md](NOTICES.md) for redistribution notices.
