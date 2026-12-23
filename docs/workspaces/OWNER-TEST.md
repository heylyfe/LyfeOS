# Workspaces: owner test on Windows

Run on the Ryzen PC with all monitors connected. Nothing here needs admin. Run commands from `apps/workspaces`. `ws` below means `cargo run --example workspaces --`.

## Round 1: apply
1. `cargo test` (expect all pass).
2. `ws list` and save the output. Check: one `monitor` line per screen, `dpi` matches Settings > Display scaling (100 % = 96, 125 % = 120, 150 % = 144), `primary true` on the main screen, `offscreen=false` for normal windows.
3. Copy `examples/sample.toml` to `my.toml`. Put each monitor's `device_path` from step 2 in a `[[monitors]]` slot. Add rules for 2-3 open apps (exe names from step 2).
4. `ws check my.toml` prints `ok`.
5. `ws plan my.toml`: windows listed, nothing moves.
6. Maximise one of those apps, minimise another, then `ws apply my.toml`. Expect each window in its zone and `all placed: true`. Note any `Elsewhere` lines.
7. Put one rule's window on the other monitor (different scaling if you have it) and apply again. Expect `Placed`.
8. Disconnect one monitor (or disable it in Settings > Display), apply: expect a `remaps` entry and its windows on the remaining screen. Reconnect, apply: windows go back.
9. Run an app as administrator that matches a rule, apply: expect `Skipped(Elevated)`.
10. Start a game in fullscreen and apply from a second screen: expect `blocked_by_fullscreen_game: true` or `Skipped(Fullscreen)` / `Skipped(DenyList)`. The game must not move or minimise.

## Round 2: undo, capture, rescue, auto-switch
11. **Undo:** maximise an app that has a rule, `ws apply my.toml`, then press Enter. Expect every window back where it was, and the maximised one maximised again.
12. **Capture:** arrange a few apps by hand, then `ws capture Test test.toml`. Open `test.toml`: one slot per monitor, one rule per app. Move the windows around, then `ws apply test.toml`: they snap back into the halves they were in.
13. **Rescue:** drag a window mostly off the right edge of the last screen (or unplug the monitor it is on, with "Remember window locations" off). `ws list` shows `offscreen=true`. `ws rescue` brings it to the middle of the main screen.
14. **Auto-switch:** make `laptop.toml` (one monitor) and `desk.toml` (all monitors), both with `auto_apply = true`. Run `ws watch laptop.toml desk.toml`, then unplug and replug a monitor. About 2-4 s after the change settles, the matching workspace applies once. Try it with a fullscreen game running too: it must say blocked.
15. Note whether Windows' own "Remember window locations based on monitor connection" setting is on, because it moves windows at the same time as step 14.
16. Paste the outputs of steps 2, 6, 8-14 into the PR.

## Round 3: game-safe, smart zones, preview
17. **Game-safe:** with no game open, `ws game` prints `clear`. Start a game fullscreen (Steam library), Alt+Tab to a terminal on another screen, `ws game`: expect `Paused for game: <game>.exe`. Then `ws apply my.toml` and `ws rescue`: both report `paused` and nothing moves. Also try a borderless-window game and a fullscreen YouTube video in front.
18. **Smart zones:** `ws snap my.toml right`, then click a browser window within 3 s: it lands in the widest zone to its right. Repeat with Windows Terminal (expect the narrow, tall zone) and at the right edge of the last screen (expect no move).
19. **Preview:** `ws preview my.toml` prints about 5 frames ending on the real zones. Nothing moves.
20. Paste the outputs of 17-19 into the PR.

## Window and Setup
21. Build the pack with `scripts/build-pack.ps1`, install only Workspaces through Setup, and confirm that no administrator prompt or background process is needed. Remove it later and confirm that your TOML files and unrelated apps are left alone.
22. Arrange three apps, two of them windows of the same app. Press **Save open windows** and name it **Coding**. The card's map matches your screens, and Workspaces itself is not on it.
23. Move the windows, then click **Coding**. Each window goes back, also the two of one app. **Undo** puts them where they were.
24. Restart the PC and click **Coding**. The apps start and land in place. Note any app that says "no window appeared" or lands in the wrong place, and any app with a splash screen. Click it again: nothing opens twice.
25. In **Edit**, write a line under "Where I left off", press **Open note** (Notepad opens it), add a web page and a folder, and turn on "Minimise all other windows". Press **Done** and open the setup. The pages open in one new Brave window. Undo brings the minimised windows back.
26. Add a folder that does not exist and a `.bat` file. Both say why they did not open; the rest opens. **Try again** repeats only that one.
27. Save a setup with a Store app such as Windows Calculator, close it, and open the setup.
28. Type the setup's name in Launcher and press Enter. Say "open my coding setup" to JARVIS: it asks first. Say no once, then yes.
29. Start a game and open a setup from Launcher: nothing starts or moves.
30. Repeat with Narrator, keyboard only (Tab, arrows, Enter, Esc), high contrast, and 100% and 200% scaling. Note anything cut off or not read out.
31. Open **Agents** and turn on Claude Code. Its other settings are still there. Send it a message: the chat shows under **Working**, and under **Chats** when it is done.
32. Ask it for something that needs your approval and go to another window. A card comes in the corner without taking the focus. Click it: the right window comes forward. Try this in Windows Terminal, in a plain console and in VS Code.
33. Settle a chat, undo it, settle it again, then send it a message: it comes back. Close its terminal, then click it in the window: it opens again in its folder.
34. Turn on Codex, trust the line with `/hooks`, and repeat steps 31 to 33. The card must stay until you answer.
35. Start a fullscreen game or video while a chat waits: no card. Close it: the card comes.
36. End an agent in Task Manager while it works: the chat says "Closed". Note if an agent feels slower with its switch on.
37. Turn both off: their files are as they were before. With Narrator on, note if a new card is read out.
38. With Helper running, press `Ctrl+Alt+Down` in a normal, a maximised and a snapped window. Press `Ctrl+Alt+Up`: all three are cards. Note for each if the card shows a picture or only an icon. Bring each back: it is in its exact place and state.
39. Park a window and end Workspaces in Task Manager: the window is still on the taskbar. Bring it back from there: its card is gone.
40. Try to park a game, Task Manager as administrator, and a fullscreen video: a beep, and nothing happens.
41. Press **Keep in view** for a window with a video, move and size the small one, click it, then close the real window: the small one closes too. Start a game: it hides.
42. Press `Ctrl+Alt+Enter` twice, then once more: the terminal comes, goes and comes back with the same tab. In a game nothing happens. Note if a second tab appears.
43. Give a setup the hotkey `Ctrl+Alt+1` and press it without opening Helper's menu first: the setup opens. Give another one a key that is taken: Helper's menu says so.
44. Install Review too. Press **Review** on a chat's card: Review opens with that chat's folder. Without Review the button is not there.
