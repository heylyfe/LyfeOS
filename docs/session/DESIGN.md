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
| `{"protocol":1,"ask":"status"}` | the running and the last ten stopped apps |
| `{"protocol":1,"ask":"stop"}` | `{"reply":"done"}`, and Session ends |

Events: `settings_changed` (key names, never values), `display_changed`, `power_changed`, `suspending`, `resumed`, `locked`, `unlocked`, `app_started`, `app_stopped`. The app's side adds `joined`, also after Session itself came back: read your state again then. Unknown events and fields are skipped, so new ones do not need a new protocol number.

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
- Two apps that save the shared settings file at the same moment can still lose one change. That is older than this and belongs in `apps/settings`.

## What this makes possible

1. One "a game is running" state from Resource Engine, sent to every app, instead of each app guessing.
2. JARVIS, Automation and Workspaces reacting to lock, sleep and display changes without checking on a timer.
3. Setup and Updates asking apps to close and come back around an update.
