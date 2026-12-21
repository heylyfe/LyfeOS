# Media

One local Windows 11 app for images, audio, and video. The portable Rust core handles folder navigation, image decoding and transforms, view state, and playback commands behind `MediaBackend`; the Windows front-end uses Win32, GDI, and Media Foundation. It does not bundle codecs or a media framework.

**Windows verification status: nothing ran on Windows.** Linux tests and MSVC cross-checks do not prove Win32, Media Foundation, clipboard, accessibility, DPI, or codec behavior. Follow [docs/media/OWNER-TEST.md](../../docs/media/OWNER-TEST.md) on a physical Windows 11 PC.

## Run

```powershell
cd apps/media
cargo run --locked --release
cargo run --locked --release -- "C:\path\to\picture.png"
```

With no argument, a standard Open dialog appears. A file or folder can also be dropped onto the window. On non-Windows systems the binary only reports that the interactive front-end requires Windows; the headless tests remain portable.

Media never installs itself, registers file associations, changes default apps, adds autostart, elevates, writes settings, or accesses the network. Close the window and delete the executable to remove it; there is no app state or cache to clean up.

## Defaults and controls

- Images open fitted without upscaling. GIF shows its first frame only. Playback opens paused at volume 100%, and minimizing a playing item pauses it.
- Previous/Next sorts names case-insensitively, stays within the current media kind, and wraps. Folder scans are non-recursive.
- Windows' per-user app preference selects light or dark tokens, with light as the fallback. High-contrast mode takes precedence and selects the `high-contrast` theme; system color/settings changes refresh the theme. There is no manual theme UI or persisted override.
- The status bar is a standard STATIC control for UI Automation. Menus, Open, and EXIF details use standard Windows controls. The image surface itself is custom-drawn and still needs a Narrator acceptance pass.
- Per-monitor DPI awareness is requested. There are no animations, glass, blur, stock icons, or external image assets; the icon is generated in code from design tokens.

| Action | Control |
|---|---|
| Open | Ctrl+O or File > Open |
| Previous / next item of the same kind | Left / Right |
| Play / pause | Space |
| Seek backward / forward 10 seconds | Shift+Left / Shift+Right |
| Volume down / up by 10 percentage points | Down / Up |
| Mute | M |
| Zoom | Mouse wheel, +, or - |
| Pan | Drag the image |
| Fit / actual size | 0 / 1; double-click also fits |
| Rotate left / right | Shift+R / R |
| Copy the rotated image as a DIB | Ctrl+C |
| Image details and EXIF | I |

## Formats and limits

Images: PNG, JPEG, WebP, GIF (first frame), and BMP. AVIF is deliberately not enabled; the candidate decoders did not pass this prototype's provenance, completeness, and licence review. See [SBOM.md](SBOM.md).

Audio filename extensions: MP3, WAV, M4A, AAC, WMA, FLAC, OGG, and Opus. Video filename extensions: MP4, M4V, MOV, WMV, AVI, MKV, WebM, MPEG, and MPG. An extension only selects the Media Foundation path; actual playback depends entirely on codecs already installed on Windows. Unsupported codecs produce an error rather than a download or bundled fallback.

| Limit | Default |
|---|---:|
| Encoded image input | 128 MiB |
| Image width / height | 16,384 pixels per axis |
| Decoded image count | 40,000,000 pixels |
| Decoder allocation limit | 256 MiB |
| EXIF fields / characters per value | 64 / 256 |
| Zoom | 5%–6400% |
| Clipboard open attempts | 5 |
| Playback UI timer | 250 ms, only while loading/playing and not minimized |

Image decoding, folder enumeration, rotation, and DIB conversion currently run synchronously on the UI thread. Large files can therefore briefly block interaction. No startup, decode, playback, memory, CPU, or power measurement has been made; “fast” is a goal, not a verified result.

## Architecture and verification

`src/library.rs`, `image.rs`, `view.rs`, `playback.rs`, and `session.rs` are headless. Integration tests generate PNG/JPEG/WebP/GIF/BMP fixtures in memory, including a two-frame GIF and EXIF orientation; no media or binaries are committed. Fake backends cover playback, clipboard, and failure preservation. `src/platform/windows*` contains the thin Win32/Media Foundation adapter.

Media Foundation starts with `MFSTARTUP_NOSOCKET`, reads a canonical local file through `MFCreateFile`, and uses `MF_MEDIA_ENGINE_PLAYBACK_HWND`. UNC and device paths are rejected. A replacement engine is created before the old one is shut down; backend `open` errors must preserve the previous item. There is no ffmpeg/mpv worker.

```sh
cd apps/media
cargo fmt --package media -- --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo check --locked --all-targets --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

The agent ran these on Linux with Rust/Cargo 1.100.1: 22 portable tests passed, Linux strict Clippy passed, and both MSVC commands passed as cross-checks. **Nothing ran on Windows.** See [DESIGN.md](../../docs/media/DESIGN.md) for architecture and risks, [OWNER-TEST.md](../../docs/media/OWNER-TEST.md) for acceptance steps, and [SBOM.md](SBOM.md) for every resolved package's exact version, licence, URL, and rationale.
