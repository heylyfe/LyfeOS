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

Files remain UTF-8 Markdown in `%USERPROFILE%\Documents\LyfeOS Notes\Sticky Notes`, compatible with the Notepad vault. Saves are atomic. **Move to trash** uses the existing hidden `.trash` folder for manual recovery rather than permanent deletion.

CLI examples:

```powershell
.\notes.exe note list
.\notes.exe note new Idea
.\notes.exe note open Idea.md
.\notes.exe note save Idea.md   # reads Markdown from stdin
.\notes.exe note delete Idea.md
```

No cloud, telemetry, admin features, autostart, glass, blur, or animation is used. Dependencies and licenses are in [SBOM.md](SBOM.md).
