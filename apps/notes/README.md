# Notes

Plain-Markdown sticky notes with a small manager window and independent note windows. Each note window has its own editor, Save button, and default-off **Always on top** toggle. Shared storage and validation live in `daily-core`.

**Nothing has run on Windows.** Multi-window behavior, focus, always-on-top, font rendering, DPI, and high contrast need the [owner test](../../docs/notes/OWNER-TEST.md).

## Run

```powershell
cargo build --locked --release --manifest-path apps/notes/Cargo.toml
.\apps\notes\target\release\notes.exe
```

`setup-component.json` installs `notes.exe` as the independent per-user `notes` component with no optional shell features.

Create a title in the manager and choose **New note**, or select an existing file and choose **Open**. Multiple different notes can be open together; the same file cannot be opened twice in one process. Always-on-top is per window, off by default, and is not persisted.

While the manager is open, `Ctrl+Alt+N` creates and opens a UTC-timestamped quick-capture note immediately. A registration conflict is reported and never overridden; **New note** remains available. The hotkey is not an autostart or a background service.

**Colour** cycles through Theme, Sakura, Mint, Butter, Sky, and Lilac. These are fixed design-token roles, not arbitrary colours. Pastel choices use token ink text with at least 4.5:1 contrast; high contrast always uses the shared high-contrast surface/text roles. Colour is session-only and is not written into the Markdown.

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
