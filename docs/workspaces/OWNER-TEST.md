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
