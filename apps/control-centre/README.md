# Control Centre

One small window for the settings you change often. It keeps nothing running after you close it (Esc).

**Nothing has run on Windows.** Use the [owner test](../../docs/control-centre/OWNER-TEST.md).

- **Main volume:** one big slider and a mute button. Press anywhere on a slider to jump there, and drag from the same press. Buttons shade and sit a little deeper under the pointer and when pressed, at once, with no animation.
- **Brightness:** the slider with the sun changes the monitor itself, through its own controls (DDC/CI, `SetMonitorBrightness`), and all monitors together. It shows only when a monitor answers. Many monitors have a DDC/CI switch in their own menu; TVs and laptop panels do not answer. The idea comes from Twinkle Tray and Monitorian (both MIT); no code from them is used.
- **Round buttons:**

  | Button | What it does | How |
  |---|---|---|
  | Mic | Mutes and unmutes the default microphones, also the one for calls | `IAudioEndpointVolume` |
  | Wi-Fi, Bluetooth | On and off. Opens the Windows page if there is no radio or Windows says no | `Windows.Devices.Radios` |
  | Screenshot | Closes this window, then starts LyfeOS Screenshot if it is installed, or else the Windows one | `capture`, or `ms-screenclip:` |
  | Do not disturb | Opens its Windows page (small arrow): Windows has no supported way for an app to switch it | `ms-settings:` |

  A blue button is on. Its name says so too.
- **Connection** (near the bottom): what Windows says about your adapters and internet access. The dot is filled when you are online, hollow when not. It sends no network traffic.
- **Sound:** the app's own icon, a slider, its level and Mute for each app that is playing, up to six. An app without an icon in its program file, such as some Store apps, shows its first letter.
- **Mode:** Normal, Gaming, Saver, Minimal or AI, with a line that says what the chosen one does. Saved in the shared settings file; [Session](../../docs/session/DESIGN.md#performance-modes) does the work, and is started when it is installed and not running. The round **Game mode** button switches between Gaming and Normal.
- **Theme:** Windows, Light, Dark or Contrast, each shown as a small window in its real colours. Saved in the shared settings file. Open Calculator, Clock, Notes and Calendar windows change at once, Notepad the next time it starts. Launcher and Clipboard have their own theme setting. Windows' own high contrast always wins.
- **Window layouts:** each saved layout is a small map of its screens and windows. Click one to put its windows back, right-click one to delete it; **Undo** reverses that. Type a name and press **Save** (or Enter) to keep each open app's place on each screen. Three show at a time; **Show more** turns the page. Layouts are TOML files in `%APPDATA%\LyfeOS\Workspaces`, in the Workspaces format. Closed apps are not started. Minimised windows, games, anti-cheat and administrator windows are never touched, and nothing moves while a full-screen game runs.
- On a screen too short for one column, everything moves into two.
- **Sound settings**, **Network settings** and **Windows settings** open the matching Windows page. If an app with the Setup id `settings` is installed, the last one becomes **All settings** and opens that instead.

It uses `audio-core`, `network-diagnostics`, `workspaces-core`, `settings` and `design-tokens`. Dependencies are in [SBOM.md](SBOM.md).

```powershell
cargo build --locked --release --manifest-path apps/control-centre/Cargo.toml
```

`src/render_test.rs` paints the window on a separate, never-shown desktop and saves BMP pictures of each theme, hover and press, and checks dragging. It does not change your settings, volume or screens:

```powershell
$env:RENDER_DIR = "$env:TEMP"
cargo test --locked --manifest-path apps/control-centre/Cargo.toml render -- --ignored
```
