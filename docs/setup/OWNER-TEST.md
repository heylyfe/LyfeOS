# Setup owner test (Windows PC)

**Status: NOT RUN.** Nothing below has been tried on Windows. Run it on the Ryzen 5 9600X PC, signed in as your normal user (not admin). About 20 minutes.

The library has no `setup.exe` yet, so the steps use the crate's own Windows build and tests. Nothing here needs admin rights, and everything it writes is under your user profile and HKCU.

1. In Git Bash at the repo root: `git fetch origin && git checkout claude/project-thread-2hnfe9`
2. `cargo test --manifest-path apps/setup/Cargo.toml` . Expected: 22 passed. Then `cargo test --manifest-path apps/setup/launcher/Cargo.toml` . Expected: 2 passed (the third test is Linux-only).
3. `cargo clippy --manifest-path apps/setup/Cargo.toml --all-targets -- -D warnings` . Expected: no warnings.
4. Before anything else, export HKCU as a backup: `reg export HKCU "%USERPROFILE%\Desktop\hkcu-before-setup.reg"` (PowerShell: `reg export HKCU "$env:USERPROFILE\Desktop\hkcu-before-setup.reg"`).
5. `cargo test --manifest-path apps/setup/Cargo.toml -- --ignored --nocapture windows_smoke` . It installs three test components into a temp folder, adds a "LyfeOS test" Start menu folder, turns all three shell features on, then pauses.
6. While it waits: open Start and look for the "LyfeOS test" folder with Explorer, Setup and Storage shortcuts. Right-click any folder, choose "Show more options". Expected: "Open in Explorer" is in the menu. Open Settings > Apps > Installed apps. Expected: "LyfeOS" is listed. Do not click the shortcuts (the test exes are text files).
7. Press Enter in the terminal. Expected: `1 passed`. The verb, the Start menu folder and the Installed apps entry are gone.
8. Check nothing was left: `reg query HKCU\Software\Classes /f LyfeOS /s` . Expected: no matches. `dir "%LOCALAPPDATA%\Programs\LyfeOS"` . Expected: not found.
9. Confirm Defender, SmartScreen and Windows Update settings are unchanged (Windows Security > App & browser control).

Report back: the step number and the first error line for anything that failed.
