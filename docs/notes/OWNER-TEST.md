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

## Always-on-top, files, and appearance

1. Confirm **Always on top** is initially off. Enable it on note A and not B; expected: only A stays above other normal windows. Disable it; expected: normal stacking returns. Restart Notes; expected: the choice is off again because it is per window and not persisted.
2. Select B and choose **Move to trash**. Expected: the file moves to the vault's hidden `.trash`, not permanent deletion. Restore it manually for the remaining checks.
3. Open the same files with Notepad's existing vault support. Expected: the Markdown remains compatible.
4. Test 100%/200% DPI, light/dark/high contrast, keyboard Tab/Enter/Esc, and Narrator names if available. Expected: readable solid surfaces, visible focus, usable small windows, no clipping, glass, blur, or animation. Record any deficiency rather than claiming a pass.

## Cleanup

Close every note window and the manager. Delete only `Notes owner test A.md`, `Notes owner test B.md`, and their exact `.trash` copies created for this test, or restore your backup. Remove the owner-built executable through normal per-user cleanup. Record commit, Windows build, steps run/not run, exact failures, and cleanup confirmation. Unrun steps remain **not verified**.
