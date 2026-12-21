# Notes owner test (Windows 11 PC)

**STATUS: NOT RUN. Nothing here has been tried on Windows.** Linux file/CLI tests and MSVC compile checks do not prove multiple windows, focus, always-on-top, fonts, DPI, or high contrast.

Run manually as a normal user with unique test titles. Back up any real vault data you might touch; the steps below create only new test files.

## Build and create notes

```powershell
cargo build --locked --release --manifest-path apps/notes/Cargo.toml
& (Resolve-Path "apps/notes/target/release/notes.exe")
```

1. Expected: one small Sticky Notes manager with its original icon and no other Daily tool.
2. Enter `Notes owner test A` and choose **New note**. Expected: a separate small editor opens and `%USERPROFILE%\Documents\LyfeOS Notes\Sticky Notes\Notes owner test A.md` exists as plain UTF-8 Markdown.
3. Edit the Markdown and choose **Save**. Close and reopen the file from the manager; expected: the exact saved text returns.
4. Create `Notes owner test B` and open both A and B. Expected: two independent note windows with independent editors and focus.
5. Try to open A a second time in the same process. Expected: the duplicate is refused rather than risking two writers. Closing A and reopening it works.

## Quick capture, colours, and Notepad Inbox

1. With the manager open, press `Ctrl+Alt+M` twice. Expected: two new note windows open immediately with distinct UTC-timestamped titles and plain Markdown files; no dialog is needed. Close Notes completely and confirm the shortcut no longer acts as a background/global service.
2. If `Ctrl+Alt+M` is already assigned by another running app, expected: Notes reports that it is unavailable and leaves the other app's shortcut unchanged. **New note** still works. Do not change the other app's shortcut for this test.
3. In note A, cycle **Colour** through Theme, Sakura, Mint, Butter, Sky, and Lilac. Expected: only solid token colours change, text remains readable, and the file contents do not change. Close/reopen A; expected: Theme returns because colour is session-only.
4. Repeat the colour checks with Windows light, dark, and high contrast. Expected: high contrast uses the shared high-contrast surface/text roles rather than pastel fills; focus remains visible.
5. Edit A without saving, then choose **Send to Inbox**. Expected: the current edit is saved first, a new `%USERPROFILE%\Documents\LyfeOS Notes\Inbox\Notes owner test A.md` file appears, and the original sticky note remains. Choose **Send to Inbox** again; expected: `Notes owner test A-2.md` is created and the first Inbox file is byte-for-byte unchanged.
6. Pre-create an Inbox file with the same target name and sentinel text before another handoff. Expected: Notes chooses a suffix and preserves the sentinel. Open the Inbox files in Notepad and refresh/rebuild its vault index; expected: both are readable as ordinary Markdown.

## Always-on-top, files, and appearance

1. Confirm **Always on top** is initially off. Enable it on note A and not B; expected: only A stays above other normal windows. Disable it; expected: normal stacking returns. Restart Notes; expected: the choice is off again because it is per window and not persisted.
2. Select B and choose **Move to trash**. Expected: the file moves to the vault's hidden `.trash`, not permanent deletion. Restore it manually for the remaining checks.
3. Open the same files with Notepad's existing vault support. Expected: the Markdown remains compatible.
4. Test 100%/200% DPI, light/dark/high contrast, keyboard Tab/Enter/Esc, and Narrator names if available. Expected: readable solid surfaces, visible focus, usable small windows, no clipping, glass, blur, or animation. Record any deficiency rather than claiming a pass.

## Cleanup

Close every note window and the manager. Delete only `Notes owner test A.md`, `Notes owner test B.md`, the exact UTC `Quick capture ...` files created for this test, their exact `Inbox` copies, and their exact `.trash` copies, or restore your backup. Remove the owner-built executable through normal per-user cleanup. Record commit, Windows build, steps run/not run, exact failures, and cleanup confirmation. Unrun steps remain **not verified**.
