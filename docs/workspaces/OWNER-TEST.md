# Workspaces: owner test on Windows

Run on the Ryzen PC with all monitors connected. Nothing here needs admin.

1. `cd apps/workspaces` then `cargo test` (expect all pass).
2. `cargo run --example workspaces -- list` and save the output. Check: one `monitor` line per screen, `dpi` matches Settings > Display scaling (100 % = 96, 125 % = 120, 150 % = 144), `primary true` on the main screen.
3. Copy `examples/sample.toml` to `my.toml`. Put each monitor's `device_path` from step 2 in a `[[monitors]]` slot. Add rules for 2-3 apps you have open (exe names from step 2).
4. `cargo run --example workspaces -- check my.toml` should print `ok`.
5. Maximise one of those apps, minimise another, then `cargo run --example workspaces -- apply my.toml`. Expect every rule's window in its zone and `all placed: true`. Note any `Elsewhere` lines.
6. Put one rule's window on the other monitor (different scaling if you have it) and apply again. Expect `Placed`.
7. Unplug (or disable in Settings > Display) one monitor, apply: expect a `remaps` entry and its windows on the remaining screen. Reconnect, apply: windows go back.
8. Run an app as administrator that matches a rule, apply: expect `Skipped(Elevated)`.
9. Open Steam and a game in fullscreen, apply from a second screen or Alt+Tab: expect `blocked_by_fullscreen_game: true` (exclusive fullscreen) or `Skipped(Fullscreen)` / `Skipped(DenyList)`. The game must not move or minimise.
10. Paste the outputs of steps 2, 5, 7, 8 and 9 into the PR.
