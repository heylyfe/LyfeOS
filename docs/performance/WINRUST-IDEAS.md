# What we took from WinRust, and what we left

Source: [HuhDept/WinRust](https://github.com/HuhDept/WinRust), MIT OR Apache-2.0, README and issue list read on 2026-12-23. Ideas only; its source was not read. Its speed numbers are its own and were not checked.

## Taken, with our own measurements

All numbers are from a 4-core Linux container. Nothing here was measured on Windows or on the target PC.

| Idea | What we did | Before | After |
|---|---|---|---|
| Faster zips | Archive uses the `zlib-rs` backend of `flate2` | 285 MB in 3 text files: 7.2 s | 3.3 s, zip 1% larger |
| | | 5,000 source files: 1.8 s | 1.1 to 1.6 s |
| Nothing runs while nothing happens | Dictation waits for its hotkey instead of looking every 15 ms | 130 wake-ups a second in Wine | 0 |
| Small programs | `build-pack.ps1` builds every app with thin LTO and one codegen unit | Launcher 9.5 MB, Clock 4.8, Notepad 4.4, Calculator 4.6, Weather 1.5 | 5.6, 2.8, 3.2, 0.7, 0.7 |
| Try before installing | `setup try`, see docs/setup/DESIGN.md | | |

The program sizes are from the MinGW toolchain with symbols stripped. The pack is built with MSVC, whose linker already removes more unused code, so expect a smaller gain there. The first pack build takes longer.

## Checked, no change needed

- Media's timers already stop when nothing plays or it is minimised.
- Control Centre and Workspaces already skip their work while minimised.
- Zips on several cores: `zlib-rs` alone gets most of the gain. Worth another look if zips of many files still feel slow.

## Left out

- Turning off Windows Search, clearing the standby cache, NTFS and service tweaks: against our rules, or no gain that can be shown.
- Its copier and its folder window: Explorer is not part of this work.

## Its bugs, and what we avoid

Read from its issue list; not reproduced.

| Report | What it means for us |
|---|---|
| [#1296](https://github.com/HuhDept/WinRust/issues/1296): it stops explorer.exe after 8 quiet seconds, so some startup apps never start | We never stop the Windows shell, and never take "quiet for a while" to mean "finished". The trial watches the programs themselves. |
| [#1232](https://github.com/HuhDept/WinRust/issues/1232): flickers and restarts next to Wallpaper Engine | Matters for a later desktop beside explorer.exe (stage 6). |
| [#1285](https://github.com/HuhDept/WinRust/issues/1285): installing as administrator fails for some apps | Setup never asks for administrator rights. |
| [#819](https://github.com/HuhDept/WinRust/issues/819): the Windows key stops responding now and then | No LyfeOS app uses the Windows key by itself; keep it so. |
| [#1223](https://github.com/HuhDept/WinRust/issues/1223): a copy cannot be cancelled | Archive and Setup can be cancelled; keep it so when making them faster. |
