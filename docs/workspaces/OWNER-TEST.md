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
22. Choose **New setup**, name it **Coding**, arrange two apps, then choose **Save current windows**. Create **Study** too. Both names appear as cards; the Workspaces window itself is not captured.
23. Click **Coding** once: its rules apply and the Results area lists each outcome. Choose **Undo** and check the previous frames and minimised/maximised states return. Arrow through the cards without applying, then press Enter on **Study** to apply it.
24. Rename and edit a setup, save invalid TOML to see a clear unchanged-file error, and delete a setup after its confirmation. Try an elevated or fullscreen app to check its skipped/failed message.
25. Repeat the card, editor and Undo checks with Narrator, keyboard only, high contrast, reduced motion, and 100% and 200% DPI. Record anything clipped or unannounced in the PR.
