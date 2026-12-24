# Setup owner test (Windows PC)

**Status: NOT RUN.** Nothing below has been tried on Windows. Run it on the Ryzen 5 9600X PC, signed in as your normal user (not admin). Part A about 20 minutes, part B about 30, part C about 15.

## Part A: the library

Nothing here needs admin rights except Part H, and everything it writes is under your user profile and HKCU.

1. In Git Bash at the repo root: `git fetch origin && git checkout claude/project-thread-e19p8x` (or `vibe/main` once this is merged)
2. `cargo test --manifest-path apps/setup/Cargo.toml` . Expected: 33 passed (plus 1 unit test). Then `cargo test --manifest-path apps/setup/launcher/Cargo.toml` . Expected: 2 passed (the third test is Linux-only). Then `cargo test --manifest-path apps/setup/cli/Cargo.toml` (6 passed) and `cargo test --manifest-path apps/setup/pack/Cargo.toml` (1 passed).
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

## Part C: welcome rose and updates (about 15 minutes)

1. Uninstall everything first (Part B step 8), and delete `%LOCALAPPDATA%\Programs\LyfeOS\setup\data\preferences.json` if it is there.
2. Double-click `setup.exe` in the pack. Expected (about 12 seconds): a dot grows into a pink ASCII rose on a stem that opens and turns, blows away to the right with a small golden seed, then big gold "LyfeOS" letters arrive one by one with a light running across them, and the title slides to the top with the language question under it. Try it once maximised (finer rose). Pressing a key during it jumps to the title. Compare with `startup-bloom/preview-140x40.mp4` (or `preview-200x55.mp4` for a maximised window) in the project files and note anything that differs on your screen (colours, flicker, speed).
3. Answer `2` (Français), then Enter, Enter. Expected: the theme and code-colour questions are in French. The last question draws eleven pixel pets; pick `4`. Expected: the pet hops and `%LOCALAPPDATA%\LyfeOS\Settings\config.json` holds `"jarvis.pill.companion"` with `frog` after the install (unless Settings had one already). Install Character Map as in Part B.
4. Expected: `%LOCALAPPDATA%\Programs\LyfeOS\setup\data\preferences.json` holds `"language": "fr"`.
5. Turn off Settings > Accessibility > Visual effects > Animation effects, delete that preferences file, uninstall, run the pack again. Expected: the open rose only, no animation. Turn animation effects back on.
6. Build a second pack in a new folder (PACK.md step 3: Setup `1.0.0` again, Character Map as `1.0.1`), then double-click its `setup.exe`. Expected: "Updates", `Character Map 1.0.0 -> 1.0.1`, one question. Enter. Expected: "Character Map is now 1.0.1." and it still opens from the Start menu.
7. Run the same pack's `setup.exe update` again. Expected: "nothing newer here" and "Everything is up to date with this pack."

## Part D: updating apps that are open (about 10 minutes)

Needs two packs from `scripts\build-pack.ps1`, the second with a higher `-Version`. Install the first one with Session, Notepad, Calculator and Updates, and start Session.

1. Open Notepad, type a line and do not save it. Open Calculator.
2. Open Updates and press **Update all**. Expect a question that names the open apps. Press **Yes**.
3. Expect Calculator and Notepad to close and open again, your line to be back in Notepad, and "Updated ..." at the top of Updates.
4. Choose Notepad and press **Go back**, then **Yes**. Expect the older version in the list, and your line still there.
5. Press **Game mode** in Control Centre, then **Update all**. Expect "Updates wait while a game runs or Game mode is on." and no version to change. Turn Game mode off.
6. Press **Update all** again and end `updates.exe` in Task Manager while it works. Expect every app to open from the Start menu.
7. Open Control Centre and Settings side by side and change the theme in one and the corner or motion setting in the other, a few times quickly. Close both and open them again. Expect every change to be kept.

## Part E: try without installing (about 5 minutes)

1. Open a terminal in the pack folder and run `.\setup.exe try notes calculator --minutes 3`. Press Enter at "Start?".
2. Expect both apps to open, and neither in the Start menu. Write a short note.
3. After a minute, expect a box: "The trial ends in 2 minutes."
4. When it ends, expect both apps to close and your note to be in `Documents\LyfeOS trial`. Answer `n` to "Install what you tried?". `%TEMP%\LyfeOS-try` must be gone.
5. Run it again and close the terminal window with its X while the apps are open. Expect the apps to close. If the folder is still there, run `.\setup.exe list` and expect it to be removed.

## Part F: the startup picture at the first sign-in (about 8 minutes)

Before the pack is built, the photos must be in `D:\LyfeOS\pictures`, with `startup-cat.txt` from `startup-dream-cat` in the project files beside them.

1. Do Part C steps 1 and 2 with a pack from `scripts\build-pack.ps1`, and install Settings with the rest. At the question about your first sign-in pick 3, Cat. Expect the line "Your startup picture plays once at your next sign-in. Any key skips it."
2. Sign out and sign in again. After the normal Windows sign-in, expect light over grass, the kitten, LyfeOS in tall letters and the stars, on the whole main screen (two green eyes and a ginger cat mean `startup-cat.txt` was not in the pack) for about 12 seconds, then the desktop, then the Settings window at Wallpaper and look. Note how long it takes to appear and whether it stutters.
3. Sign out and in once more. Expect no picture.
4. Run `& "$env:LOCALAPPDATA\Programs\LyfeOS\settings\launch.exe" --flower` and press a key at once. Expect the window right away.
   Then in Settings, Wallpaper and look, **Startup**, pick each of Bloom, Dream and Cat and press **Play**. Compare Dream and Cat with `startup-dream-cat` in the project files, press Space during one and click during another: both must end at once and not start again.
5. In Settings, open **Wallpaper and look**, pick a picture and press **Use on desktop** and **Use on lock screen**, then Win+L to look. Press **Put mine back** and look again. Expect your own pictures. If your lock screen was Windows Spotlight, expect its last picture, and turn Spotlight on again in Settings > Personalisation > Lock screen.
6. With two monitors that have different pictures, repeat step 5. Expect each to get its own picture back.

## Part G: the new Settings (about 15 minutes)

1. Press the tab on the side of the list. Expect the list to slide shut to the icons, without flicker, and each icon to show its name when you point at it. Close Settings and open it: it must still be folded. Press the tab again.
2. In **Desktop and taskbar**, change each setting once and press **Undo** at the bottom each time. Expect Windows to follow both ways. Write down any that need a new sign-in, or do nothing.
3. Do the same in **Mouse and keyboard**, **Screen and sound**, **Games**, **Privacy** and **Ease of use**. If Settings says that Windows kept something as it was, write down which.
4. In **Apps**, switch off one app under **Open when I sign in** and look in Task Manager > Startup apps. Expect "Disabled". Switch it on again.
5. In **Wallpaper and look**, press **Light**, **Dark** and **Dark at sunset**. Expect the taskbar, Settings and an open Notepad to follow at once. For sunset, choose a city in Weather first, and expect the hours at the bottom to be right for today.
6. Set **Turn dark** to **At set hours** with a start two minutes from now, close Settings and wait. Expect Windows to turn dark by itself. This needs Session to run.
7. Press Tab through one page and use the arrow keys on a slider. Expect a ring on each control, and the page to follow.
8. Turn on Narrator (Win+Ctrl+Enter) and go through one page. Expect each control to say its name and whether it is on.

## Part H: tracking and extras (about 15 minutes)

First make a restore point (Start, "Create a restore point"), and copy anything you want to keep out of Clipchamp and Sticky Notes. From here on, one step needs admin rights.

1. Do a first install as in Part C. Say yes to "Turn off Windows tracking and adverts?". Expect one Windows permission prompt, then "Off."
2. Say yes to "Remove them?". Expect "Removed." and Copilot, Widgets and the others gone from Start. Store, Xbox, Edge, Outlook and Weather must still be there.
3. Open `services.msc`. Expect "Connected User Experiences and Telemetry" to be Disabled and not running.
4. Type a word in Start that is no app. Expect no web results, maybe only after signing in again.
5. Check that Windows Security shows no new warning and Windows Update still finds updates. Note whether Smart App Control was on before and is on now.
6. Start a Game Pass game and one with anti-cheat. Expect both to work, and an Xbox achievement to still count.
7. In Settings, **Privacy**, turn **Usage data** on, and look at step 3 again. Expect Automatic and running. Turn it off again. Press No in the permission prompt once: nothing may change.
8. In Settings, **Apps**, press **Get it** at Solitaire. Expect its page in the Store. Install it, open Settings again and press **Remove**. Do the same with **Widgets**: write down if the Store has no page for it.
9. With Brave installed, press **Remove** at Microsoft Edge. Expect Windows' list of apps. Press the three dots at Microsoft Edge, then **Uninstall**. Write down if that is grey. Then open the Weather widget, an app with a sign-in window and a link in Mail: all must still work.
10. Compare **Open when I sign in** with Task Manager > Startup apps. Expect the same apps, each on or off alike. Switch off one that is for everyone (expect a permission prompt), one from the Store and one other, then sign out and in. Expect all three to stay closed.
11. Turn off **Store apps run in the background**, sign out and in, and look in Task Manager after ten minutes. Write down which Store apps still run, and whether WhatsApp or Phone Link still show messages.
12. After the next big Windows update, open **Privacy**. Write down what Windows turned back on.

## Part J: move to a new Windows, and the check-up (about 10 minutes)

1. In Recovery press **Move to a new Windows**, then **Copy to a drive**, and pick a USB drive. Expect a folder `LyfeOS things` with today's date there, and your files in it.
2. Change one of your documents, press **Put back**, and pick the same drive. Expect the changed document to stay, the old one beside it as `(old PC)`, and Packages to open with your apps.
3. In Settings open **PC check-up**. Compare both numbers with Task Manager, Performance, Memory, and with Windows' **Advanced display**.

## Part K: the new switches and the game test (about 25 minutes)

1. In Settings open **PC check-up**. Compare **Radeon driver** with AMD Software, and the graphics card line with Windows' Graphics page. Expect the crashes to match Reliability Monitor (Start, "reliability").
2. Open **Tweaks**. Press **Measure** at **Before the change** and say yes. Open a game on the whole screen, play from one sound to the next. Expect an FPS near what AMD Software shows. Do it again at **After the change** without changing anything: expect "no real difference". Write down if it says something else.
3. Do step 2 with one anti-cheat game. Nothing touches the game, but this has not been tried.
4. In **Tweaks** set **Power mode of Windows** to Fastest. Expect the same in Windows Settings, Power. Measure again.
5. Switch off **The network cable saves power** and restart. Expect the internet to work and "Energy Efficient Ethernet" to be off in Device Manager, your network card, Advanced. Switch it on again.
6. Switch **Start faster after a shutdown** off, shut down and start. Time it, then switch it on again.
7. In **Tweaks** turn on **Less delay for games in a window**. Expect "Optimizations for windowed games" to be on in Windows' Graphics page.
8. In **Privacy** turn off **AI in Paint**, and open Paint. Expect no Copilot button there, and Paint to work.

## Part L: your own shortcuts (about 10 minutes)

Helper and Search must be installed, and Helper open.

1. In Settings open **Shortcuts**, press the button at **Launcher** and then Ctrl+Alt+L. Expect Ctrl+Alt+L to open Launcher at once, and Ctrl+Space to do nothing.
2. Give **Control Centre** the same keys. Expect a line that Launcher has them, and nothing changed.
3. Under **The Windows key** choose **Search**. Press the Windows key alone ten times, quickly and slowly. Expect Search each time and never Start. Then try Win+E, Win+D, Win+L and Win+Shift+S: all as before.
4. Click Start on the taskbar, and press Ctrl+Esc. Expect Start both times.
5. Start a game, one with anti-cheat too, and press the Windows key. Expect Windows' own Start, and no complaint from the game.
6. Close Helper. Expect the Windows key to open Start again. Open Helper, then press **Put all back** at the end of the page. Expect everything as it came.

## Part I: the LyfeOS stick (about 2 hours, mostly waiting)

**This erases a drive.** Use a spare SSD, with every other drive unplugged. Do not use your everyday Windows drive for this.

1. Run `scripts\build-release.ps1 -Version 0.1.0`, unzip `LyfeOS-0.1.0.zip` somewhere else and follow [USB.md](USB.md). Expect a **Network** line with this PC's card, unless Windows brought its driver itself. Write down how long **Make LyfeOS stick** takes and both sizes it prints.
2. Leave Secure Boot and the TPM on. Expect the PC to start from the stick, and Windows Setup to ask for the drive.
3. After the sign-in expect the rose, the questions, then the installation with no other question and no permission prompt.
4. Restart. Expect Session, Helper and Launcher to run, and Ctrl+Space to open Launcher.
5. Look for Copilot, Widgets, Teams and Solitaire in Start. Expect none, also an hour later with internet.
6. Do Part H steps 3 to 6. In Settings, System, **Activation** must say active, and Windows Security must be green.
7. Settings, System, **Recovery**, **Restart now** must open the blue repair menu.

Report back: the step number and the first error line for anything that failed.
