# Control Centre

One small window for the settings you change often. It keeps nothing running after you close it (Esc).

**Nothing has run on Windows.** Use the [owner test](../../docs/control-centre/OWNER-TEST.md).

- **Connection** (top line): what Windows says about your adapters and internet access. The dot is filled when you are online, hollow when not. It sends no network traffic.
- **Sound:** the app's own icon, a slider, its level and Mute for each app that is playing, up to six. An app without an icon in its program file, such as some Store apps, shows its first letter.
- **Theme:** Windows, Light, Dark or Contrast, each shown as a small window in its real colours. Saved in the shared settings file. Open Calculator, Clock, Notes and Calendar windows change at once, Notepad the next time it starts. Launcher and Clipboard have their own theme setting. Windows' own high contrast always wins.
- **Window layouts:** each saved layout is a small map of its screens and windows. Click one to put its windows back; **Undo** reverses that. Type a name and press **Save** (or Enter) to keep each open app's place on each screen. Three show at a time; **Show more** turns the page. Layouts are TOML files in `%APPDATA%\LyfeOS\Workspaces`, in the Workspaces format. Closed apps are not started. Minimised windows, games, anti-cheat and administrator windows are never touched, and nothing moves while a full-screen game runs.
- **Sound settings**, **Network settings** and **Windows settings** open the matching Windows page. If an app with the Setup id `settings` is installed, the last one becomes **All settings** and opens that instead.

It uses `audio-core`, `network-diagnostics`, `workspaces-core`, `settings` and `design-tokens`. Dependencies are in [SBOM.md](SBOM.md).

```powershell
cargo build --locked --release --manifest-path apps/control-centre/Cargo.toml
```
