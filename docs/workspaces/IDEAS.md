# Which ideas to add to Workspaces

**Status:** Marie said on 2026-12-22 that these should be added. The ideas taken from Tern itself, and one order for everything, are in [TERN_FEATURES.md](TERN_FEATURES.md).

Research only, 2026-12-22. Nothing here is built. This narrows [TERN_INTEGRATION_ROADMAP.md](TERN_INTEGRATION_ROADMAP.md) to a set worth building.

## Recommendation

Add these seven, in this order. Together they give what Workspaces is missing: **one click takes you back to what you were doing, even after a restart.**

| # | Idea | What you notice | Cost |
|---:|---|---|---|
| 1 | **Two windows of one app keep their own places** | Two Brave windows stop landing on top of each other | Small. This is a bug today |
| 2 | **Open the apps that are closed** | After a restart, one click starts the apps and puts them in place | Medium. The biggest gap |
| 3 | **See what worked, retry what did not** | A line per app: open, already open, or why not | Small |
| 4 | **"Where I left off" line** | The project card shows your own last note, such as "fix the folder bug next" | Small |
| 5 | **Web pages for a project** | Its pages open together in a new Brave window | Small, after 2 |
| 6 | **Tidy the rest** | Other windows can be minimised when you switch, and Undo brings them back | Small |
| 7 | **Open from anywhere** | Type the project's name in Launcher, or use a desktop shortcut or hotkey | Small |

Cost is relative: small is one focused change, medium is one pull request of its own. None needs a new package, a background process or administrator rights.

Ideas 5, 6 and 7 are optional extras on top of the first four. If only one thing is built, build 2.

## What is missing today

**Verified** in `vibe/main` at `3411ea8` and PR 146 at `98ae83a`.

- Workspaces **only moves windows that are already open**. [DESIGN.md](DESIGN.md) lists starting closed apps as a non-goal and leaves it to `Project`, but `Project` has no list of apps either. It holds a layout, one terminal session, folders, a sound preset and one agent task.
- **Saving forgets a second window of the same app.** `capture` keeps the first window of each app and skips the rest (`apps/workspaces/src/snapshot.rs:166-172`). Applying then sends every window of that app to that one place. I ran it on the test desktop: two Brave windows side by side, saved and applied, both ended in the left half. Control Centre and PR 146 both use this function. Not checked on Windows, but the logic is the same there.
- Audio has a preset type, but nothing saves or names presets, so a project cannot point at one yet.

## What other tools do

| Tool | Useful idea | Lesson |
|---|---|---|
| [PowerToys Workspaces](https://learn.microsoft.com/en-gb/windows/powertoys/workspaces) | Starts apps with saved arguments, such as a file or a list of web pages. Shows a tick, a spinner or a cross for each app. "Move existing windows" option. Desktop shortcut | Apps open first and then visibly jump, which is why it shows a progress window. Saving again wipes the arguments you typed. Avoid that |
| [Raycast layouts](https://manual.raycast.com/window-management) | Each entry can carry a file, folder or web page. "Other windows": leave, minimise or close | Closing asks about unsaved work, through the app. Minimising is safer |
| [Raycast Focus](https://manual.raycast.com/focus) | A named goal and a time limit | Its blocking of apps and sites is a different product |
| [Bunch](https://bunchapp.co/docs/bunch-files/quick-reference/) (Mac) | A plain text file opens apps, files and pages, and can undo things when you close it | Its power comes from running scripts. We should not |
| [KDE Activities](https://pointieststick.com/2024/02/06/whats-going-on-with-activities-in-plasma-6) | A whole desktop per project | Its own developers call the purpose unclear. [Stopping and restoring a project was removed](https://planet.kde.org/david-edmundson-2025-09-19-upcoming-changes-to-activities-in-plasma-6-5/) because it rarely worked |
| [Tern](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/examples/workspaces.md) | A project file lists tabs, folders and commands. Opening a project twice does not open it twice. Set-aside panes are sorted by "needs you, done, failed, working, idle" | A mistake in the file stops everything before the first tab opens, and the message names the field |
| [Agent apps](https://agentpedia.codes/blog/best-parallel-coding-agent-orchestrators-2026) such as Conductor, cmux and Emdash | A separate copy of the code for each agent task, and a sign when one needs you | Many are Mac only. This is agent work, not Workspaces work |

**Why the note is worth it.** In [research by Leroy and Glomb](https://www.washington.edu/news/2018/01/16/task-interrupted-a-plan-for-returning-helps-you-move-on/), people who spent about a minute writing where they were and what comes next did better on the task they switched to. The limits matter: the main tests used small groups of students, and they did not measure whether the first task went better on return. The benefit for you is my interpretation, not a proven result.

## The seven ideas in detail

### 1. Two windows of one app

- Save every window, with its place and its order among windows of that app.
- When applying, use the title if it still matches. If not, pair them in order. If an app has several saved places, extra windows stay where they are. If it has one, all its windows go there, as now.
- Titles change in browsers, so the pairing can swap two windows. Say so; do not claim it is exact.
- **Done when** two and three windows of one app return to separate places, old files still load, and an extra window beyond the saved places is not moved.
- **Touches:** `workspaces-core`. Control Centre and PR 146 gain it without their own code.

### 2. Open closed apps

- A project gets a list of apps: the program, what to open with it, and nothing else.
- If the app already has a window, use it. If not, start it, wait a limited time for its window, then place it.
- Watch only while opening, then stop. No permanent hook.
- Store apps need a different start call, [`ActivateApplication`](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-iapplicationactivationmanager-activateapplication), which Windows documents.
- Never start anything as administrator. Never pass text through a shell. Refuse script files. Skip games and anti-cheat programs with the existing deny list.
- Windows does not hand over the arguments an app was started with in a simple documented way, so saving captures the app and you add the file or page.
- Saving again must keep what you typed.
- **Done when** a project opens on a freshly started PC; an app that is already open is not opened twice; a missing or slow app does not hold up the others; nothing opens during a game.
- **Touches:** `Project`, the Windows part of `workspaces-core`, PR 146's window. This changes a stated non-goal, so [DESIGN.md](DESIGN.md) must change with it.

### 3. What worked

- One line per item: opened, already open, waiting, or failed with a plain reason and Retry.
- `Project` already returns a result for each step, so most of this is display.
- **Done when** one failure does not stop the rest and Retry repeats only that item.

### 4. Where I left off

- One optional line on the project card, with the date. You can edit it on the card at any time.
- No pop-up when you leave. A forced question would soon be ignored.
- **Changed:** it is the first line of the project's note in Notepad (pick 3 in [TERN_FEATURES.md](TERN_FEATURES.md)), so there is no second place for notes. Editing it on the card edits that line.
- **Done when** it survives a restart and an empty line takes no space.

### 5. Web pages

- A list of `http` and `https` addresses, opened in one new Brave window through idea 2.
- It does not read, save or close your tabs. You paste the addresses in.
- **Done when** all pages open in one window, other address types are refused, and a missing Brave is reported.
- **Open:** how Brave behaves with several profiles. Try it on the PC.

### 6. Tidy the rest

- A choice per project: leave other windows (default) or minimise them.
- **Never close them.** Undo restores every window it minimised.
- Leave out fullscreen windows, administrator windows, games, and anything on the deny list.
- **Done when** Undo restores the exact earlier state and nothing is closed.

### 7. Open from anywhere

- One command: `workspaces.exe --open "name"`. Launcher, desktop shortcuts, Automation and JARVIS all use it.
- Hotkeys already exist in the layout file, but no app window uses them yet. Helper is the app that holds hotkeys, so use Helper and check for clashes there.
- JARVIS asks first, as for its other actions.
- **Done when** an unknown name gives a clear message and two quick presses open the project once.

## Ideas that can wait

| Idea | You would notice | Why wait |
|---|---|---|
| Git line | Branch and number of changed files | Nice for code projects only. Easy to add later |
| Sound per project | Music down, chat up | Audio must save named presets first |
| Focus timer with a goal | A named work session | Clock already owns timers. Could be a button that starts one |
| Open at a set time | Work project at 9:00 | Automation can do it with idea 7. Test 7 first |
| A separate code copy per agent | Two agents cannot overwrite each other | Useful with several agents at once. Belongs to the agent phase |
| Project file kept inside a code folder | Share a setup with the code | A downloaded folder could start programs. Would need your approval of the exact contents |

## Ideas to leave out

| Idea | Why |
|---|---|
| Freeze a project and bring every app back exactly | KDE removed this because apps do not support it |
| A Windows virtual desktop per project | Windows keeps those controls private. [PowerToys is stuck on the same thing](https://github.com/microsoft/PowerToys/issues/34578) |
| Close other apps for you | Risk of lost work |
| Recording everything you open | Private, always running, and not needed |
| Blocking apps and websites | A different product, and it needs deep access |
| Tern's infinite plane of agents | Even Tern leaves it out of its public builds |

## Order of work

1. **Finish PR 146:** the shared layout folder, then idea 1, because both apps save files in that format.
2. **Finish PR 145.** Nothing here affects it.
3. **Projects, one pull request:** ideas 2, 3 and 4, with the Terminal and folder connections from the roadmap.
4. **Small extras:** ideas 5, 6 and 7.
5. **Continue with the Tern picks** in [TERN_FEATURES.md](TERN_FEATURES.md).

**Tests for the whole set:** the headless desktop already in `workspaces-core`, with stand-in programs that start late, never show a window, open two windows or fail; old project files; undo; a game starting halfway. Then an owner test on the PC after a restart, with two screens. Idle CPU must stay at zero.

## Not known yet

1. How well late windows are caught on real Windows, especially apps that show a splash screen first.
2. Brave with several profiles or a running session.
3. Whether minimising the rest feels helpful or annoying. That is why it is off by default.

## Sources

Pages were read on 2026-12-22, some from a stored copy a few weeks old. Ideas only: no code, text or artwork was copied, so there is nothing to add to `docs/THIRD_PARTY.md`. An earlier study of FancyZones, komorebi, GlazeWM and AquaSnap is in [RESEARCH.md](RESEARCH.md).
