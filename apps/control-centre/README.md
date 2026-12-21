# Control Centre

One small window for the settings you change often. It keeps nothing running after you close it (Esc).

**Nothing has run on Windows.** Use the [owner test](../../docs/control-centre/OWNER-TEST.md).

- **Volume:** a slider and Mute for each app that is playing, up to six.
- **Theme:** Windows, Light, Dark or Contrast. Saved in the shared settings file. Open Calculator, Clock, Notes and Calendar windows change at once, Notepad the next time it starts. Launcher and Clipboard have their own theme setting. Windows' own high contrast always wins.
- **Connection:** what Windows says about your adapters and internet access. It sends no network traffic.
- **Window layouts:** type a name and press **Save current** to keep each open app's place on each screen. **Apply** puts the apps back, **Undo** reverses that. Layouts are TOML files in `%APPDATA%\LyfeOS\Workspaces`, in the Workspaces format. Closed apps are not started. Minimised windows, games, anti-cheat and administrator windows are never touched, and nothing moves while a full-screen game runs.
- **Sound**, **Network** and **Settings** open the matching Windows page. If an app with the Setup id `settings` is installed, the last one opens that instead.

It uses `audio-core`, `network-diagnostics`, `workspaces-core`, `settings` and `design-tokens`. Dependencies are in [SBOM.md](SBOM.md).

```powershell
cargo build --locked --release --manifest-path apps/control-centre/Cargo.toml
```
