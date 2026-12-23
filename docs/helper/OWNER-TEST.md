# Helper owner test (Windows 11)

**Status: not run on Windows.** Normal user, no admin. Install with [FIRST-DAY.md](../FIRST-DAY.md) first, and close Clipboard, Screenshot and Launcher so their hotkeys are free.

1. Open **Helper** from the Start menu. Expect a tray icon (perhaps under the `^` arrow) and no window or console.
2. Right-click it. Expect eight actions with their hotkeys, and **Save everything I copy** unticked.
3. Press each hotkey: `Ctrl+Alt+A`, `Print Screen`, `Ctrl+Alt+T`, `Ctrl+Alt+V`, `Ctrl+Space`. Expect the app to come to the front, ready to type or select.
4. Close each app. In Task Manager, expect no `clipboard.exe` or `screenshot.exe` left. `launcher.exe` stays, hidden.
5. Copy a word, then open Clipboard history. Copy another with the popup closed. Expect the second one **not** to be recorded.
6. Tick **Save everything I copy**, answer Yes, close the popup, copy three things. Expect all three in Clipboard history.
7. Copy a password from your password manager. Expect it **not** in the history.
8. Tick **Pause hotkeys and recording**. Expect the hotkeys to do nothing and new copies not to be saved. Untick it.
9. Start Clipboard yourself, then Helper. Expect Helper's menu to say `Ctrl+Alt+V is used by another app`.
10. Play a game with anti-cheat with Helper running. Expect it to start as usual.

To undo: untick **Save everything I copy**, then **Exit Helper**. `clipboard.exe clear` empties the history.
