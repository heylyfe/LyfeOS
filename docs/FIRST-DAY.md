# First day back at the Windows PC

One pass over every app that has a window. Normal user, no admin. **Nothing on this page has run on Windows yet**; the same pack was installed under Wine on Linux, which is not Windows.

It replaces reading the separate `OWNER-TEST.md` files on day one. Use those later, for an app you want to test in depth.

## Install (steps 1 to 3)

1. Open PowerShell in your LyfeOS folder and make a separate copy, so your own Explorer, Search and Storage work is not touched:

   ```powershell
   git fetch origin
   git worktree add D:\LyfeOS\vibe-main origin/vibe/main
   cd D:\LyfeOS\vibe-main
   ```

2. Build everything into one pack. Leave it running; the first build is long. Needs Rust with the Visual Studio C++ tools (you had these for Explorer) and about 15 GB free on D:.

   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts\build-pack.ps1
   ```

   If it stops, copy the last 20 lines into the chat and stop here.

3. Double-click `D:\LyfeOS\build\LyfeOS-pack-0.1.0\setup.exe`. If SmartScreen appears: **More info**, **Run anyway**. Watch the rose, answer the questions, choose all apps.

   Expect: no admin prompt, and a **LyfeOS** folder in the Start menu.

## Try the apps (steps 4 to 7)

4. Open each app from the Start menu and do its one check. No black console window should appear behind any app.

   | App | Do this | Expect |
   |---|---|---|
   | Explorer | Open Documents | Your files, no freeze |
   | Search | Alt+Space, type an app name | It is listed; Enter opens it |
   | Storage | Scan one folder | A treemap |
   | Launcher | Ctrl+Space, type `calc 0.1+0.2` | `0.3` |
   | Notepad | Drag a text file onto it, type a word, Ctrl+S | The file is saved with the word in it |
   | Media | Open one photo, one song, one video | All three play or show |
   | Sketch | Draw a line, undo, save | Line goes and the file opens again |
   | Calculator | `1 + 2 x 3 =` | `7` |
   | Clock | In Launcher type `timer 1m test`, Enter, then close Clock | A Windows notification after a minute |
   | Notes | Ctrl+Alt+M | A new sticky note |
   | Calendar | Add an event today | It shows in Launcher too |
   | Clipboard | Copy text, then Ctrl+Alt+V | The text is in the list |
   | Clipboard | Tick Collect what I copy, copy three things, click in Notepad, press Ctrl+Alt+B three times | They appear in the order you copied them |
   | Packages | Open it, press Save this PC, then Open a saved file and pick that file | Every WinGet app says On this PC |
   | Browser setup | Install Brave, then press Clean up Brave, and open `brave://policy` in Brave | One Windows question; the two switches under "Keeps Brave light" are on, the other seven are off, and Brave lists the settings with status OK |
   | Control Centre | Play a sound, move that app's slider | Only that app gets quieter |
   | Automation | Record two clicks and a word in Notepad, name it, press Play | It repeats them, and Esc stops it |
   | Mail | Add one Gmail address with the steps on screen | Your newest mail shows, in tabs |
   | Weather | Type your city, Enter. Close it and open it again | The forecast, and the second time without typing |
   | Widgets | Switch on Clock and Weather, then press Win+D | Both stay on the desktop, behind your windows |
   | Game Library | Open it, click a game, press Play. Longer list: [docs/game-library/OWNER-TEST.md](game-library/OWNER-TEST.md) | Every installed game from every launcher is there, and it starts |
   | Settings | Fold the list with the tab on its side and open it again. In Wallpaper and look, pick a photo, press Use on desktop. Pick Bloom, press Use on lock screen, then Win+L. Sign in, press Put mine back | The list closes to icons and opens. Both pictures change, and both of your old ones return |
   | Screenshot | Leave it running, press Print Screen, drag, then paste | The cropped picture |

5. Check the apps do not break each other. Leave Notes, Calculator, Clipboard, Search, Launcher and Screenshot open together. Expect: no "hotkey is unavailable" message. Close them, open Helper, and press Ctrl+Alt+A and Print Screen. Expect: Control Centre, then a screenshot.
6. In Notepad, change the font size in its settings. Then close and reopen Screenshot and Sketch. Expect: both still start.
7. Start a game you own with anti-cheat, with the apps open. Expect: it starts as usual.

## Finish (steps 8 and 9)

8. Send this in the chat, filled in:

   ```text
   Failed: <app, what happened>
   Windows edition: Home or Pro (Settings > System > About)
   Integrated graphics on in BIOS: yes / no / not sure
   Monitor app still starts: yes / no
   ```

9. To undo everything: Settings > Apps > Installed apps > LyfeOS > Uninstall. Your files and notes stay.

## Another day

One at a time, in this order: [notes vault for Claude and Mistral](vault-mcp/OWNER-TEST.md), [JARVIS voice](jarvis/HOST.md), [Echo](desktop-agent/OWNER-TEST.md), [Workspaces](workspaces/OWNER-TEST.md), [Terminal](terminal/OWNER-TEST.md), [Sandbox part A](sandbox/OWNER-TESTS.md). JARVIS and Echo need model files that are not in the pack.
