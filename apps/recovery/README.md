# Recovery (P4)

`recovery.exe` is a small window with one main button, **Take snapshot**: a copy of the notes, events, clipboard and settings of every LyfeOS app, for before a big change. **Restore** goes back to the selected one, after saving a snapshot of how things are now. **Not run on Windows yet, only under Wine.**

- Included: `%APPDATA%\LyfeOS`, `%LOCALAPPDATA%\LyfeOS`, `%LOCALAPPDATA%\Clipboard` and `Documents\LyfeOS Notes`. Left out: Storage's scan and Notepad's vault index, which rebuild themselves, and a notes vault you moved elsewhere.
- Snapshots are plain folders in `%LOCALAPPDATA%\LyfeOS Snapshots`, not in Documents, so clipboard history does not sync to a cloud. Before a Windows reinstall, copy that folder to another drive (**Open folder**).
- Every copied file is read back and compared. An unfinished snapshot is never listed.
- A restore copies everything first, then swaps the folders, all or none. Close the other LyfeOS apps before it, because an open app can write its own state back.
- Nothing is deleted for you: remove old snapshots in that folder.

## Move to a new Windows

The button **Move to a new Windows** (or `recovery.exe move`) is for before Windows or LyfeOS is installed again.

- **Copy to a drive** makes one folder, `LyfeOS things <date>`, on another drive: a snapshot as above, the list of your apps from Packages, and Desktop, Documents, Pictures, Music and Videos. Each has a switch, Downloads starts off, and **Add a folder** takes any other. It refuses the drive Windows is on, and a drive without room.
- Plain files, so any PC can read them, and anyone who has the drive. Each copy is read back and compared. A file that cannot be copied does not stop the rest: it is named in `Not copied.txt` and in the window.
- Not in it: the apps themselves, what other apps keep (passwords, game saves outside those folders), and files that only OneDrive has. Those come back when you sign in.
- **Put back** never overwrites a file in your folders: a different one goes beside it as `name (old PC)`. LyfeOS's own notes and settings are swapped, after a snapshot. Folders you added go to `Documents\From my old PC`. Then Packages opens with the list of apps.
- After a first installation from the LyfeOS stick, Setup starts `recovery.exe offer`. It looks for such a folder on the other drives, and opens only when there is one.

The rest of this page is about the repair and rollback library, which has no window yet.


## Library

Rust library for verified repair and rollback in LyfeOS. Design: [docs/recovery/DESIGN.md](../../docs/recovery/DESIGN.md).

- `Recovery::scan` checks integrity (invalid or drifted settings, settings changes the system did not take, active releases that fail verification, retained releases with bad signatures, interrupted or corrupt journal entries). Read-only.
- `Recovery::plan` turns requests (revert a change, re-apply a recorded value, reset to default, roll back a release, repair a broken release) into an immutable plan with a SHA-256 fingerprint. Read-only.
- `Recovery::execute` needs a `Confirmation` for that exact plan (plus privilege consent where a step needs it), re-checks every precondition, then acts step by step and judges each step only by a fresh read of the real state.
- `Recovery::verify_interrupted` re-reads steps that a crash left unfinished.

It integrates with `apps/settings` and `apps/updater` through the adapters in `src/adapters/` (cargo features `settings` and `updater`, on by default), using only their public APIs. It never deletes anything; only the window is Windows-only.

## Verification

```text
cargo test --manifest-path apps/recovery/Cargo.toml
cargo clippy --manifest-path apps/recovery/Cargo.toml --all-targets -- -D warnings
cargo check --manifest-path apps/recovery/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
cargo test --manifest-path apps/recovery/Cargo.toml --no-default-features
```

Tests run on Linux with fakes and against the real Settings and Updater crates. The MSVC command is a compile-check only. Dependencies and licences: [DEPENDENCIES.md](DEPENDENCIES.md).
