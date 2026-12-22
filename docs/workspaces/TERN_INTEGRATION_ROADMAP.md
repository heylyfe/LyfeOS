# Roadmap: Tern's ideas in LyfeOS

Checked 2026-12-22. This is a proposal. It does not change `ROADMAP.md`, and nothing here is built. Reasons are in [TERN_RESEARCH.md](TERN_RESEARCH.md) and [TERN_ARCHITECTURE_COMPARISON.md](TERN_ARCHITECTURE_COMPARISON.md).

**Which ideas to build, and why: [IDEAS.md](IDEAS.md).** It adds three things to Phases 1 and 2 that this page first missed: opening closed apps, keeping two windows of one app apart, and a "where I left off" line.

**Features to copy from Tern, and the current order of work: [TERN_FEATURES.md](TERN_FEATURES.md).** Where that order differs from this page, follow that one. It moves "needs you" notices earlier, because Claude Code and Codex can report it without a special terminal.

## Start here

1. Finish PR 146, with the layout folder and the two-windows bug fixed.
2. Finish PR 145. It has no link to Tern.
3. Do Phase 1, then Phase 2. **Stop there and use it for a while.** Phases 3 to 5 each need a reason of their own.

## Ranking

Value, effort, performance cost and risk are my judgement. "Effort" is relative: small is one focused PR.

| # | Item | Value | Effort | Performance cost | Risk | Depends on |
|---:|---|---|---|---|---|---|
| 1 | One layout folder for Control Centre and Workspaces | High | Small | None | Low | PR 146 |
| 2 | Terminal in the Setup pack | High | Small to medium | None | Low | C++ build in the pack script |
| 3 | Real Terminal and folder connections | High | Small | None | Low | 1, 2 |
| 4 | Projects in the Workspaces window | High | Medium | None when idle | Low | 1, 3 |
| 5 | Try Intelligent Terminal | High if it works | Small, no code | Measure | Medium: experimental, weak pane separation | Marie's PC |
| 6 | Files to open in Notepad | Medium | Small | None | Low | 4 |
| 7 | Read-only Git status | Medium | Small | One short command when shown | Low | 4 |
| 8 | Honest agent status and "needs you" notices | Medium | Medium | Low | Medium | 5 |
| 9 | Real isolation for untrusted agents | High for safety | Large | Unknown | High | Sandbox design, Marie's yes |
| 10 | Markdown board in Notepad | Low to medium | Medium | Low | Low | Marie wants it |
| 11 | Suggest closing idle agents | Low now | Medium | Saves memory | Medium | 8, Resource Engine |
| 12 | Shared panel protocol | Unproven | Large | Unknown | High | Conditions in comparison, section 5 |

### Avoid

| Item | Why |
|---|---|
| Tern as the base of Workspaces, or its code | 412 MB program, over two million lines, one main author, new |
| Own terminal emulator, session daemon or ACP client | Terminal hosts already do it |
| Tern's plugins | Full rights with no review |
| Browser block | Chromium; Brave is already chosen |
| Notebooks | Need Python |
| SQLite browser, remote sessions, relay | No need stated; more to secure |
| Tern's GPU and CSS toolkit | Would decide LyfeOS's shared UI by accident |

### Where each thing lives

| Part of Workspaces | Stays its own app | Linked to JARVIS |
|---|---|---|
| Projects, layouts, the Open button, result per step | Terminal, Notepad, Explorer, Sandbox, Monitor, Settings, Packages | "Open project X" as a named, confirmed action. Nothing more |

## Phase 1: Foundations

**Goal:** one meaning of "project" and one place for it.

1. Use `%APPDATA%\LyfeOS\Workspaces` everywhere. If PR 146's folder already holds setups on a PC, copy them once and never overwrite a file with the same name.
2. Put project files in a `Projects` folder inside it, using the existing `Project` type.
3. Write in `docs/workspaces/DESIGN.md` that Workspaces owns projects.
4. Add Terminal to the Setup pack.
5. Fix saving and applying two windows of one app (idea 1).
6. Add the two missing connections: Terminal through `terminal_launcher.exe`, folders through Explorer.

**Components changed:** Workspaces, Control Centre (shared path only), Terminal packaging, `scripts/build-pack.ps1`.

**Done when**

- a layout saved in Control Centre shows in Workspaces, and the other way round, and saving the same name from both leaves one file;
- a project file with an unknown field, a missing layout or a broken line gives a clear message and is not overwritten;
- the Terminal connection starts exactly the saved session, or says why it did not;
- names with spaces, quotes, `&`, `;` and accents reach the other program unchanged;
- two windows of one app return to separate places;
- Setup installs, repairs and removes Terminal without touching the user's Terminal config.

**Tests:** temporary-folder tests for the shared path and copy; argument tests with a stand-in program; existing Workspaces, Control Centre, Terminal and Setup tests; a Windows cross-build that links; then Setup on the PC.

## Phase 2: Workspaces integration

**Goal:** one click opens a project, and the window tells the truth about it.

1. Add a Projects section to the window from PR 146.
2. Show what will open before it opens, using the existing `preview`.
3. After opening, show each step: done, failed with the reason, not connected, or not used.
4. Let the user retry one failed step.
5. Start apps that are closed, and place them once their window appears (idea 2).
6. Show and edit the "where I left off" line (idea 4).
7. Then the small extras: web pages, minimising other windows, and opening by name from Launcher, a shortcut or a hotkey (ideas 5, 6 and 7).

**Components changed:** `workspaces-core`, Workspaces window, Launcher, Helper.

**Done when**

- one failed step does not stop or undo the others;
- after a restart, one click starts the project's closed apps and places them, never as administrator;
- opening twice does not double the windows without asking first;
- nothing opens while a game is running, and the window says so;
- closing Workspaces leaves every opened app running;
- a reopened terminal is labelled "opened new" unless its host confirms otherwise;
- the window works with the keyboard and a screen reader, in both themes, at 100%, 150% and 200% scaling;
- Workspaces uses no measurable CPU after opening.

**Tests:** state tests with stand-ins for every result; a Wine look at the window; owner test on the PC with two monitors, one missing monitor, one missing app and one running game.

**Then stop and use it.** If it saves no time in real use, do not start Phase 3.

## Phase 3: Developer tooling

**Goal:** a code project opens with its files, and shows its state.

1. **Try Intelligent Terminal** with trusted projects only. Set `windows_terminal_executable` to `wtai.exe`. Do not run it as administrator and do not mix trusted and untrusted work in it.
2. Add a `files` list to projects, opened in Notepad.
3. Show the branch and number of changed files, read-only.
4. Only if Marie wants it: a board view of a Markdown task file in Notepad.

**Components changed:** Terminal docs or settings, Workspaces, Notepad only for item 4.

**Done when**

- the PC test records the version, start-up time, memory, typing delay, start folder, layouts, and what survives closing the window, a crash and a reboot, next to plain Windows Terminal;
- Windows Terminal stays the default unless the test clearly favours the other;
- a missing or moved file is reported and not created;
- Git status changes nothing in the repository, runs no repository hook or external helper, has a time limit, and is hidden when Git is missing;
- a board edit changes only the lines of that card.

**Tests:** the PC test above; Git fixtures for clean, changed, detached, huge, broken and hostile repositories; byte-for-byte board tests if item 4 is chosen.

Item 1 can be done as soon as Marie is at the PC. It needs no code, and its result decides Phase 4.

## Phase 4: Agents

**Goal:** know which agent needs attention, without a new manager.

1. Let a project name the Terminal session that starts an agent, including OpenCode as a custom profile.
2. If the chosen host passes on OSC 7501, show working, needs you, done or error. If not, show nothing.
3. Use the host's own conversation restore. Do not write one.
4. Give JARVIS one action: open a project by name, with confirmation.

**Components changed:** Terminal profiles, Workspaces, Notifications, JARVIS.

**Done when**

- a program's message is treated as untrusted text: limited in size, cleaned, never run as a command, never used as proof of who sent it;
- no status is ever guessed from a title or from silence;
- notices wait while a game runs;
- opening a project gives an agent no permission it did not already have;
- ending an agent never ends another project's programs;
- the window says plainly that agents have the user's full rights.

**Tests:** broken, oversized and false status messages; two agents in two projects; agent crash; JARVIS refusal and confirmation tests; owner test with at least two real agents.

**Reconsider an ACP client only if** the terminal host cannot do something Marie uses every week.

## Phase 5: Advanced

Each item is separate and needs its own yes.

| Item | Start only when | Done when |
|---|---|---|
| Untrusted agents in Sandbox | Sandbox's isolation tier exists and its owner tests pass | The agent cannot read outside its folder, use the network or reach other processes, shown by tests on the PC |
| Suggest closing idle agents | Resume works every time for that agent | Closing and resuming loses nothing in 50 tries; the user always decides |
| Shared panel protocol | All three conditions in the comparison, section 5 | Two real apps use it with ten or fewer element kinds, and hostile input cannot freeze or crash either |

**Tests:** escape attempts for Sandbox; forced failures during closing; random broken input for any protocol.

## Checks that apply to every phase

- No Windows claim without a run on the PC. No game or anti-cheat claim without a real test.
- Measure before and after on the target PC: start-up time, memory and idle CPU.
- No new always-on process, Python, Electron or embedded browser.
- Every new package goes into `docs/THIRD_PARTY.md`. None is expected in Phases 1 and 2.
- Each phase can be removed without losing the user's layouts, terminal config or notes.

## Decisions I made

- Documents live in `docs/workspaces/`, next to the design they affect, not in the repository root.
- The shared layout folder is the one Control Centre already uses.
- The terminal test comes before any agent work, because it may remove the need for most of it.

## Prompt for finishing PR 146

```
Continue PR 146 (branch vibe/workspaces-window-0a5c9f, base vibe/main). Draft only, never push to main, [skip ci] in the head commit.

Fix two things.

A. The Workspaces window stores setups in %LOCALAPPDATA%\LyfeOS\Workspaces, but Control Centre (apps/control-centre/src/windows.rs:260, already on vibe/main) uses %APPDATA%\LyfeOS\Workspaces. Layouts saved in one never show in the other.

1. Merge current vibe/main into the branch.
2. Change SetupStore::default_path in apps/workspaces/app/src/lib.rs to %APPDATA%\LyfeOS\Workspaces. Both apps already use the same Workspace TOML and list every .toml file, but they name files differently: Control Centre writes "<name> layout.toml". Make sure one name cannot end up in two files. Prefer sharing one path and file name function over copying it.
3. Update apps/workspaces/app/README.md, docs/workspaces/DESIGN.md and docs/workspaces/OWNER-TEST.md.
4. Add a test: a layout written the way Control Centre writes it is listed and loaded by the window's store.
5. Fix B: saving forgets a second window of the same app. capture() in apps/workspaces/src/snapshot.rs keeps only the first window per exe and class, so on apply every window of that app goes to one zone. Save one rule per window. On apply, match by title first, then pair the remaining windows of that app in order. If an app has several rules, leave extra windows where they are. If it has exactly one rule, keep today's behaviour: every window goes there. Old files must still load. Browser titles change, so do not claim exact matching. First write a failing test with HeadlessDesktop: two windows of one exe side by side, capture, move both, apply, each returns to its own zone. Also test three windows, one extra window, and undo.
6. Run the tests and clippy for workspaces, workspaces/app and control-centre, and a Windows cross-build that links.

Do not add projects, opening closed apps, agents, a terminal or anything from Tern. That is a later PR, see docs/workspaces/IDEAS.md. Do not claim it works on Windows. Report what you ran and what you could not run.
```
