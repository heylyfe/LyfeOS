# Session: the per-user system layer

Status: built, tested on Linux and in Wine 9 on 2026-12-23. **Not run on Windows.**

## What was missing

Checked in the code of `vibe/main` at `f82424e`, not in the plans:

- 28 apps go into the Setup pack, but nothing ran *between* them: no named pipe, no service, no shared events. Apps found each other with `FindWindow` and private messages.
- Settings are one shared file (`apps/settings`), but a running app did not hear that it changed. Helper kept old hotkeys until its menu was opened.
- Control Centre did try to tell open windows about a new theme. It posted `WM_SETTINGCHANGE`, and Wine refuses that with error 1159, so no other window heard it. Windows documents the same rule for messages that can carry a pointer; not checked on Windows.
- Helper, Launcher and Screenshot can each start with Windows. When one crashed, nobody noticed.

## Decision

One small process per signed-in user, `apps/session`, that the apps connect to.

| Choice | Why |
|---|---|
| A normal user process, not a Windows service | A service runs outside the desktop, needs admin rights to install, and cannot start apps on the desktop without more rights. Nothing here needs admin |
| Its own process, not a part of Helper | Helper can crash too, and it is optional |
| Apps connect to it; it does not own a list of apps | Setup's startup choices stay as they are, nothing starts twice, and an app works the same without it |
| Named pipe with one JSON object per line | In Windows already, no port, no firewall prompt, and access can be limited to one user |
| It waits for Windows to call, and never polls | No work while nothing happens. An app that finds no Session looks again at most once a minute |

It does not replace the Windows shell, write the registry, hook the keyboard, inject into anything or use the network.

## Protocol 1

Pipe: `\\.\pipe\LyfeOS.Session.<Windows session number>`. A program writes one line and then only reads.

| Line | Answer |
|---|---|
| `{"protocol":1,"ask":"watch"}` | `{"reply":"done"}`, then one event per line |
| `{"protocol":1,"ask":"watch","app":"helper"}` | the same, and the app is started again after a crash |
| `{"protocol":1,"ask":"status"}` | the running and the last ten stopped apps, and whether a game runs |
| `{"protocol":1,"ask":"stop"}` | `{"reply":"done"}`, and Session ends |

Events: `settings_changed` (key names, never values), `display_changed`, `power_changed`, `suspending`, `resumed`, `locked`, `unlocked`, `gaming` (on or off, never which game), `app_started`, `app_stopped`. The app's side adds `joined`, also after Session itself came back: read your state again then. It adds `left` when the connection ends. Unknown events and fields are skipped, so new ones do not need a new protocol number.

## Games

Session finds out once whether a game runs, and every app reads it from `session_core::gaming()`: `Some(true)`, `Some(false)`, or `None` without Session.

- **What counts:** the window in front covers its monitor (99%) and its program is in a known game folder (`apps/resource-engine/src/games.rs`) or in Game Library's list (`quiet.on` in `%APPDATA%\LyfeOS\GameLibrary\games.json`), or Windows says that Direct3D has a screen for itself. The second counts for any program, as it does in Workspaces; the Resource Engine design asked for a listed game there. A game whose "Quiet while playing" is off in Game Library (`quiet.off`) never counts, unless Windows hides its path.
- **When:** after 5 seconds in front, until it is gone for 15. A quick Alt+Tab changes nothing.
- **The user's choice** `gaming.mode` (`auto`, `on`, `off`) wins.
- **When Session looks:** when Windows says that another window came to the front or that the display changed, once 30 seconds after that, and once when the 5 or 15 seconds are over. No repeating timer.
- **What it touches:** nothing in the game. It asks Windows for the front window, its size and its program's name (`PROCESS_QUERY_LIMITED_INFORMATION`). The front-window news is `WINEVENT_OUTOFCONTEXT`, so nothing is loaded into another program.

Limits: a game without a border outside the known folders needs Game mode by hand. So does a game that goes full screen in the same window later than 30 seconds after it came to the front. More than 15 seconds of Alt+Tab ends it. Not tried with a real game or anti-cheat.

## Safety

- Only the signed-in user may open the pipe, and not over the network. The app checks that the other end is in its own Windows session, because pipe names are shared by everyone on the PC.
- A program can name an app only by its Setup id, never by a path. Session finds the program itself, as Launcher and Helper do.
- Any program of the same user can connect, read events and stop Session. Such a program could already do that and more without it, so events carry no secrets, and nothing here approves anything.
- A program that does not read its events is cut off after 64 and does not hold up the others.
- An app that ends with code 0, or during sign-out, is not started again.

## Known limits

- An app ended in Task Manager looks like a crash, so it comes back up to three times. Use the app's own Exit.
- Explorer, Search and Storage windows have other class names, so the theme message skips them, as before.
- Memory and idle CPU are not measured. That needs the PC.

## What this makes possible

1. JARVIS, Automation and Workspaces reacting to lock, sleep and display changes without checking on a timer.

Done since: Updates and Setup ask Session whether a game runs before they change anything (docs/setup/DESIGN.md, "Apps that are open during an update").
