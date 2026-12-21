# Setup owner test (Windows PC)

**Status: NOT RUN.** Nothing below has been tried on Windows. Run it on the Ryzen 5 9600X PC, signed in as your normal user (not admin). Part A about 20 minutes, part B about 30.

## Part A: the library

Nothing here needs admin rights, and everything it writes is under your user profile and HKCU.

1. In Git Bash at the repo root: `git fetch origin && git checkout claude/project-thread-2hnfe9`
2. `cargo test --manifest-path apps/setup/Cargo.toml` . Expected: 31 passed. Then `cargo test --manifest-path apps/setup/launcher/Cargo.toml` . Expected: 2 passed (the third test is Linux-only). Then `cargo test --manifest-path apps/setup/cli/Cargo.toml` (3 passed) and `cargo test --manifest-path apps/setup/pack/Cargo.toml` (1 passed).
3. `cargo clippy --manifest-path apps/setup/Cargo.toml --all-targets -- -D warnings` . Expected: no warnings.
4. Before anything else, export HKCU as a backup: `reg export HKCU "%USERPROFILE%\Desktop\hkcu-before-setup.reg"` (PowerShell: `reg export HKCU "$env:USERPROFILE\Desktop\hkcu-before-setup.reg"`).
5. `cargo test --manifest-path apps/setup/Cargo.toml -- --ignored --nocapture windows_smoke` . It installs three test components into a temp folder, adds a "LyfeOS test" Start menu folder, turns all three shell features on, then pauses.
6. While it waits: open Start and look for the "LyfeOS test" folder with Explorer, Setup and Storage shortcuts. Right-click any folder, choose "Show more options". Expected: "Open in Explorer" is in the menu. Open Settings > Apps > Installed apps. Expected: "LyfeOS" is listed. Do not click the shortcuts (the test exes are text files).
7. Press Enter in the terminal. Expected: `1 passed`. The verb, the Start menu folder and the Installed apps entry are gone.
8. Check nothing was left: `reg query HKCU\Software\Classes /f LyfeOS /s` . Expected: no matches. `dir "%LOCALAPPDATA%\Programs\LyfeOS"` . Expected: not found.
9. Confirm Defender, SmartScreen and Windows Update settings are unchanged (Windows Security > App & browser control).

## Part B: setup.exe and a pack

Uses a demo app (a copy of Windows' Character Map) so no LyfeOS app build is needed.

1. Build a pack with the steps in [PACK.md](PACK.md), using this `catalogue.json` and a demo payload folder `D:\LyfeOS\build\payload-charmap\bin\charmap.exe` (copy it from `C:\Windows\System32\charmap.exe`):
   ```json
   {"format":"lyfeos-catalogue-v1","components":[
    {"id":"setup","name":"Setup","exe":"bin/setup.exe"},
    {"id":"charmap","name":"Character Map","exe":"bin/charmap.exe","features":[
      {"id":"context-menu","label":"Open Character Map here","kind":{"context_menu":{"targets":["Directory"]}}}]}]}
   ```
2. Export HKCU again (Part A step 4), then double-click `setup.exe` in the pack. Expected: no admin prompt, no SmartScreen block other than "More info, Run anyway" (unsigned build), a list with "1. Character Map".
3. Press Enter, then Enter at "Go ahead?". Expected: a progress bar, "Done.", then "Open Character Map now?". Press Enter. Expected: Character Map opens.
4. Start menu: a "LyfeOS" folder with Setup and Character Map. Settings > Apps > Installed apps: "LyfeOS".
5. In a terminal: `& "$env:LOCALAPPDATA\Programs\LyfeOS\setup\launch.exe" features charmap --on context-menu`, confirm. Right-click a folder, Show more options. Expected: "Open Character Map here".
6. Put a file in the app folder: `"mine" > "$env:LOCALAPPDATA\Programs\LyfeOS\charmap\notes.txt"`.
7. Run `& "$env:LOCALAPPDATA\Programs\LyfeOS\setup\launch.exe" check`. Expected: "Your files, kept: ...notes.txt" and nothing else.
8. Settings > Apps > Installed apps > LyfeOS > Uninstall. Expected: a console window listing the plan and "These stay: ...notes.txt"; Enter. "Done." and "Press Enter to close."
9. Expected after: no LyfeOS Start menu folder, no Installed apps entry, no context-menu verb, `%LOCALAPPDATA%\Programs\LyfeOS\charmap\notes.txt` still there and nothing else in that folder tree, and no `LyfeOS-Setup-*.exe` left in `%TEMP%` after a few seconds. `reg query HKCU\Software\Classes /f LyfeOS /s` finds nothing.
10. Delete the leftover notes folder by hand, or reinstall and uninstall with `setup uninstall --remove-folder` to see it go.

Report back: the step number and the first error line for anything that failed.
