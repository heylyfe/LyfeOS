# Calculator owner test (Windows 11 PC)

**STATUS: NOT RUN. Nothing here has been tried on Windows.** Linux CLI/core tests and MSVC compile checks do not prove the keypad, keyboard focus, fonts, DPI, icons, or light/dark/high-contrast rendering.

Run manually as a normal user on your PC or an isolated test session. No administrator rights are needed. Do not use GUI automation on the active desktop without separate permission.

## Build and launch

```powershell
cargo build --locked --release --manifest-path apps/calculator/Cargo.toml
& (Resolve-Path "apps/calculator/target/release/calculator.exe")
```

Expected: one Calculator window and its original generated icon, no admin/network prompt, no glass/blur/animation, and no other Daily tool in the window.

## Functional steps

1. Select `1`, `+`, `2`, `x`, `3`, `=`. Expected: `7` and one history row `1+2*3 = 7`.
2. Select `C`, then `0`, `.`, `1`, `+`, `0`, `.`, `2`, `=`. Expected: `0.3`.
3. Test `(`, `)`, `+/-`, Back, and `%`. Expected: parentheses group correctly, sign toggles, Back removes one character, `50%` gives `0.5`, and `200+10%` gives `200.1`.
4. Evaluate `7`, choose M+, clear, evaluate `2`, choose M-, then MR. Expected: memory is `5` and MR inserts `5`. Restart Calculator; expected: memory and history are empty because they are session-only.
5. Type `sqrt(9)` with the keyboard and press F2 to select Scientific mode, then Enter. Expected: `3`. Type `200+10%`: `220`. `sin(30)` is `0.5` with **Deg** showing; press it for **Rad**. Test the sin/cos/tan/sqrt/^/pi/e/ln/exp/abs keys and direct keyboard function entry.
6. Use only the keyboard: digits, operators, decimal, parentheses, Enter/`=`, Backspace, Esc/Delete, and F2. Expected: every input reaches the same expression as the buttons.
7. Type `convert length 12 in ft` and press Enter. Expected: `1` and a conversion history row. Confirm `convert currency 1 USD EUR` shows an error and performs no network request.
8. Tab to History and move with arrow keys. Expected: selection recalls that expression without losing keyboard navigation. Tab through every key; expected: a visible 2 px focus ring and no keyboard trap.
9. Cycle to Programmer. Enter `0xF0 & 0b10110000` and press Enter. Expected: `0xB0`. Use the base button to select Dec, Oct, and Bin; expected: `176`, `0o260`, and `0b10110000`, with the original history row unchanged. Test A–F, AND/OR/XOR/NOT and shifts; confirm overflow, negative values, division by zero, and shifts ≥64 show errors.
10. Evaluate a result, then press `Ctrl+Alt+C` while another app is focused and paste into a disposable text file. Expected: the result in the selected base. Also test **Copy** and window-local `Ctrl+C`. If the global hotkey conflicts, expected: a visible warning and no change to the other app's shortcut.
11. Select **Mini**. Expected: a compact always-on-top Standard keypad with history hidden and keys still at least 48 px. Switch to another app and verify Calculator remains above normal windows. Select **Full**; expected: normal stacking and the previous mode return. Restart Calculator; expected: mini is off.
12. Select **Page**. Type `rent = 850`, `Food: 320 + 45`, `total` and `5 km in mi` on their own lines. Expected: `850`, `365`, `1215` and `3.1068…` beside them, each level with its line, also while scrolling. Click an answer: it is copied. Close and reopen: the page is still there.

## Appearance and cleanup

1. At 100% and 200% DPI, resize to the minimum and a large window in every mode, including mini. Expected: every key is at least 48 px after scaling, the display remains readable, history remains visible outside mini, and nothing clips.
2. Switch Windows app mode between light and dark, then enable and disable high contrast. Expected: solid themed surfaces, readable text, visible borders/focus, accent `=` button, a rose shiori on the mode button that never covers its label, and no white system boxes on dark surfaces or blur.
3. Record any Narrator control names or keyboard issues; no accessibility result is pre-claimed.
4. Close Calculator. The only app data is the sums page, `%APPDATA%\LyfeOS\Daily\sums.txt`; delete it if you do not want it. Remove the owner-built executable using the normal per-user module cleanup.

Record commit, Windows build, PC hardware, steps run/not run, exact failures, DPI/theme findings, and cleanup confirmation. Unrun steps remain **not verified**.
