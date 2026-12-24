# Session owner test (Windows 11)

**Status: not run on Windows.** Normal user, no admin. Install with [FIRST-DAY.md](../FIRST-DAY.md) first. About 20 minutes.

1. In Setup, install **Session**, **Helper**, **Launcher** and **Settings**. Start Session, Helper and Launcher from the Start menu. Expect no window from Session.
2. Open PowerShell and run `cd (Get-ChildItem "$env:LOCALAPPDATA\Programs\LyfeOS\session\releases\*\payload\session" | Select-Object -Last 1)`, then `.\session.exe status | Out-Host`. Expect `running  helper` and `running  launcher`.
3. In Settings, change the Screenshot shortcut. Expect the new keys to work at once, and the old ones to do nothing.
4. Open Clock and Weather, then change the LyfeOS theme in Settings. Expect both to change colours by themselves. Do it again from Control Centre.
5. In Task Manager, end `helper.exe`. Expect its tray icon back within a few seconds.
6. Right-click the tray icon and choose **Exit Helper**. Expect it to stay closed.
7. Run `.\session.exe watch | Out-Host`, lock the PC with `Win+L`, then unlock it. Expect `locked` and `unlocked`. Press `Ctrl+C`.
8. In Task Manager, look at `session.exe` while you do nothing. Write down its memory. Expect 0% CPU.
9. Tick **Start Session with Windows** in Setup, sign out and in again. Expect no error window at sign-out, and `status` to work again.
10. Play a game with anti-cheat with Session running. Expect it to start as usual.

## Games

Also start Control Centre and JARVIS. Keep the PowerShell window from step 2.

11. Play that game full screen for 10 seconds, press `Alt+Tab` and run `.\session.exe status | Out-Host` at once. Expect `gaming   yes`.
12. Set a Clock timer for 1 minute and go on playing. Expect no pop-up, and the timer in the notification list afterwards. Do it again with an alarm. Expect a pop-up.
13. Leave the game for 20 seconds. Expect `gaming   no`.
14. Do steps 11 and 13 again with the game in borderless mode, then with a game outside the Steam, Epic, GOG, Xbox and Riot folders. Write down which ones were found.
15. Without a game, press **Game mode** in Control Centre. Expect it to light up and say `Game on`. Press again. Expect `Game mode`.
16. During a game, end `session.exe` in Task Manager. Expect the button in Control Centre to go dark, and nothing else to break.

## Performance modes

17. Start JARVIS with its model, switch on two widgets, and open **Control Centre**. In PowerShell run `powercfg /getactivescheme` and write the plan down.
18. Press **Minimal**. Expect the widgets to go, Windows' menus to open without moving, and JARVIS's model (`llama-server.exe`) to leave Task Manager within half a minute. Write down the memory in use before and after.
19. Press **Saver**. Expect the widgets back, and `powercfg /getactivescheme` to say Power saver.
20. End `session.exe` in Task Manager, start Session again and press **Normal**. Expect the plan of step 17 and the animations back.
21. Press **AI** and start a full-screen game. Expect `llama-server.exe` to stay. Run `powercfg /requests` in an administrator PowerShell. Expect `session.exe` under SYSTEM.
22. Press **Saver**, then sign out and in without Session starting. Expect the plan of step 17.

To undo: run `.\session.exe stop`, then remove Session in Setup. The other apps keep working.
