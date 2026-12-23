# Helper

One tray icon that opens the other apps from the keyboard, so none of them has to stay running for its hotkey. It does nothing until you start it, and it starts with Windows only if you tick that in Setup.

**Nothing has run on Windows.** Use the [owner test](../../docs/helper/OWNER-TEST.md).

| Menu item | Hotkey | Runs |
|---|---|---|
| Control Centre (also a left click) | `Ctrl+Alt+A` | `control-centre.exe` |
| Take a screenshot | your Screenshot hotkey, `Print Screen` by default | `screenshot.exe capture` |
| Copy text from the screen | `Ctrl+Alt+T` | `screenshot.exe capture text` |
| Clipboard history | your Clipboard hotkey, `Ctrl+Alt+V` by default | `clipboard.exe popup --show` |
| Launcher | your Launcher hotkey, `Ctrl+Space` by default | `launcher.exe --show` |
| Park this window | `Ctrl+Alt+Down` | `workspaces.exe --park` |
| Parked windows | `Ctrl+Alt+Up` | `workspaces.exe --parked` |
| Drop-down terminal | `Ctrl+Alt+Enter`, again to hide it | `wt.exe -w _quake`, Windows Terminal's own |
| Open a setup | the hotkey you gave it in Workspaces | `workspaces.exe --open "name"` |

- A hotkey another program already has is left alone. The menu says so. Hotkeys are read again each time the menu opens, and at once when a setting changes while [Session](../session/README.md) runs.
- **Pause hotkeys and recording** gives every key back until you untick it or restart Helper.
- **Save everything I copy** is off by default and asks first. When on, each copy starts `clipboard.exe capture --background`, which applies Clipboard's own rules (password managers, private copies, secrets, sizes, the 100-item and 30-day limits) and exits. Helper never reads what you copied. An encrypted history needs its passphrase each time, so recording turns itself off.
- Apps are found in the Setup folder (`%LOCALAPPDATA%\Programs\LyfeOS`), then beside `helper.exe`.

No keyboard hook, network, admin rights or telemetry: only `RegisterHotKey` and `AddClipboardFormatListener`. Dependencies are in [SBOM.md](SBOM.md).

```powershell
cargo build --locked --release --manifest-path apps/helper/Cargo.toml
```
