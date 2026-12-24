# Automation

Do it once, then let the PC repeat it. A macro recorder in one light window, like a small task recorder, plus routines that open, copy or move files.

**Never run on Windows.** Tried in Wine: recording, saving, renaming, playing, repeating, Esc, an old-style password field, a routine and `--play`. Wine cannot answer the newer question "is this a password field?" (browsers and modern apps), so that part has only been compiled. Owner test: [docs/automation/OWNER-TEST.md](../../../docs/automation/OWNER-TEST.md).

## Macros

- **Record**, do the clicks and the typing, press Ctrl+Alt+F9. Give it a name and save it.
- **Play** repeats it at half, normal, 2x or 4x speed, up to 999 times. Speed and repeat are kept with the macro.
- The map shows where it clicks, in order. The strip below shows when it clicks (dots) and types (lines).
- Ctrl+Alt+F9 starts and stops a recording, Ctrl+Alt+F10 plays the chosen macro. Both work only while Automation is open, and Settings, Shortcuts changes them.
- To JARVIS: `play macro NAME`. It asks first, every time.
- `automation.exe --play NAME` plays one macro and closes again, for a shortcut.

### Accuracy

- Every click is recorded with its exact pixel, time and window. The box counts them while you record.
- When a window has moved, its clicks, scrolling and drags move with it. When it is not open yet, the macro waits up to 5 seconds. When it is covered, Automation asks Windows to bring it to the front. If the click still cannot reach it, the macro stops and says so instead of clicking something else.
- Clicks and double clicks keep their own speed at 0.5x to 4x, and two single clicks never become a double click.
- Measured in Wine with a test window: left, right, middle, double click, wheel and a drag, eight clicks in all. Nine rounds at 1x, 0.5x and 4x, in four places on the screen: every click on the same pixel of the window. At 1x the timing was at most 19 ms off. Not measured on Windows.

## Routines

A list of steps: open, copy or move a file. **Run** first shows every step in full. Nothing happens before **Yes**. Nothing is overwritten. All steps are checked before the first one runs, so a step cannot use a file that an earlier step makes. Each step runs in `automation-worker.exe`. What ran is in `%APPDATA%\LyfeOS\Automation\history.txt`.

## Safety

- A box at the top of the screen shows while it records or plays. A click on it stops. Esc stops playing. Without the box and the Esc key, nothing starts.
- The mouse and keyboard are only listened to between start and stop, through Windows' own hooks in this program. Nothing is loaded into other programs.
- Keys are kept only if no password field had the keyboard just before and just after them. When Windows cannot tell, the keys are left out, and the window says how many.
- It stops when a game launcher, a game, an anti-cheat program, a full-screen game or an administrator window is in front. It never asks for administrator rights.
- If the screens differ from when it was recorded, it asks before it plays. JARVIS and `--play` refuse.

## Limits

- **Macros are plain files.** `%APPDATA%\LyfeOS\Automation\macros` holds what you typed. Do not record secrets. Two kinds of password cannot be recognised: one typed in a terminal, and one in a web field set to "show password".
- A click keeps its distance from the top left corner of its window. If the window has another size, or its contents moved inside it, the click can miss.
- Which app a click belongs to is saved, but not the title of its window.
- Windows in a game library folder that is not a known one are not recognised as games, unless they are full screen.
- At most 30 minutes or 100,000 events.

## Parts

`input.rs` recording and playing, `pill.rs` the box at the top, `windows.rs` + `draw.rs` the window, `lib.rs` routines on top of [automation-core](../../../docs/automation/DESIGN.md). [`../macros`](../macros) is the macro file, shared with JARVIS. Libraries: [SBOM.md](SBOM.md).
