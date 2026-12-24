# Notes

Plain-Markdown sticky notes with a small manager window and independent note windows. Each note window has its own editor, Save button, and default-off **Always on top** toggle. Shared storage and validation live in `daily-core`.

**Nothing has run on Windows.** Multi-window behavior, focus, always-on-top, font rendering, DPI, and high contrast need the [owner test](../../docs/notes/OWNER-TEST.md).

## Run

```powershell
cargo build --locked --release --manifest-path apps/notes/Cargo.toml
.\apps\notes\target\release\notes.exe
```

`setup-component.json` installs `notes.exe` as the independent per-user `notes` component with no optional shell features.

Create a title in the manager and choose **New note**, or select an existing file and choose **Open**. Multiple different notes can be open together. Opening one that is already open brings its window to the front, and starting Notes again shows the Notes that is already running.

**Remembered per note:** colour, position, size, and **Always on top** (off by default). The notes that were open when Notes or Windows stopped come back when Notes starts. **Put all away** closes every note but keeps the set; **Bring all back** reopens it. Closing one note takes it out of the set. This is kept in `%APPDATA%\LyfeOS\Daily\note-windows.json`, never in the Markdown. Windows moves a note back on screen when its monitor is gone.

Closing a note, putting it away, or signing out saves what you typed.

While the manager is open, `Ctrl+Alt+M` (change it in Settings, Shortcuts) creates and opens a UTC-timestamped quick-capture note immediately. A registration conflict is reported and never overridden; **New note** remains available. The hotkey is not an autostart or a background service.

**Colour** cycles through Theme, Sakura, Mint, Butter, Sky, and Lilac. These are fixed design-token roles, not arbitrary colours. Pastel choices use token ink text with at least 4.5:1 contrast; high contrast always uses the shared high-contrast surface/text roles. Colour is not written into the Markdown.

**Send to Inbox** saves the current editor, then creates a new Markdown file in the Notepad vault's `Inbox` using Notepad's create-new unique-name writer. It never overwrites an existing Inbox file and keeps the original sticky note unchanged. Notepad refreshes its rebuildable index when it next refreshes or rebuilds the vault.

Files remain UTF-8 Markdown in `%USERPROFILE%\Documents\LyfeOS Notes\Sticky Notes`, compatible with the Notepad vault. Saves are atomic. **Move to trash** uses the existing hidden `.trash` folder for manual recovery rather than permanent deletion.

CLI examples:

```powershell
.\notes.exe note list
.\notes.exe note new Idea
.\notes.exe note capture
.\notes.exe note open Idea.md
.\notes.exe note save Idea.md   # reads Markdown from stdin
.\notes.exe note inbox Idea.md
.\notes.exe note delete Idea.md
```

No cloud, telemetry, admin features, autostart, glass, blur, or animation is used. Dependencies and licenses are in [SBOM.md](SBOM.md).
