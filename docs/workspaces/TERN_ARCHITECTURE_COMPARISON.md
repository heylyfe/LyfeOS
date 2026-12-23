# Tern and LyfeOS compared

Checked 2026-12-22 against `vibe/main` at `3411ea8`, PR 145 at `2ed5fe3`, PR 146 at `98ae83a` and Tern at `5469cf7`. Labels and sources are explained in [TERN_RESEARCH.md](TERN_RESEARCH.md).

## Answer

**Option D, kept small.** Workspaces opens a project. The other apps stay separate. No Tern code, no new background process, no shared panel protocol yet.

## 1. The four options

| | A. Inside Workspaces | B. Separate Development Workspace | C. Separate apps, shared protocol | D. Hybrid |
|---|---|---|---|---|
| Idea | Terminal, editor, Git and agents become panels of Workspaces | A second, Tern-like app | Apps stay separate and draw panels in each other through a TSP-like protocol | Workspaces opens the separate apps and shows the result |
| Fits "one app for each tool" (owner decision, 2026-12-21) | No | No | Yes | Yes |
| Duplicates existing apps | Terminal, Notepad, Explorer | The same, plus Workspaces itself | No | No |
| New code | Very large | Very large | Large: protocol and renderer | Small: connections and one window section |
| New always-on process | Likely | Yes | Yes | No |
| If one part crashes | Takes the workspace with it | Takes the dev app with it | Contained | Contained |
| Runs beside a game | Heavier | Heavier | Medium | Nothing runs after opening |
| Verdict | **Reject** | **Reject** | **Later, only if needed** | **Choose** |

**Interpretation.** What makes Tern pleasant is that one action brings a project back. That does not require one window. Option D gives that benefit with the apps LyfeOS already has. Its honest cost is that the windows are not as tightly joined as Tern's.

A "development workspace" is then simply a **project with a terminal and a code folder**, not another kind of app.

## 2. What LyfeOS has today

**Verified** in the code.

| Part | State | Where |
|---|---|---|
| Layouts, undo, rescue, game pause | Built, tested on Linux and in CI; owner's PC test pending | `apps/workspaces/src` |
| `Project`: layout, terminal session, sound preset, folders, agent task | Built as a library. **No app calls it.** | `apps/workspaces/src/project.rs` |
| Connection to the agent (Echo) | Real | `apps/workspaces/src/echo.rs:97` |
| Connections to Terminal, Audio, folders | **Test stand-ins only** | `apps/workspaces/tests/round2.rs`, `round3.rs` |
| Workspaces window | PR 146, open. Layout cards only, no projects | `apps/workspaces/app` on that branch |
| Terminal | Launcher for Windows Terminal, with its own projects, sessions and layouts. Has the commands `open`, `launch` and `layout` | `apps/terminal` |
| Terminal in Setup | **Missing**: no `setup-component.json`, not in `scripts/build-pack.ps1` | |
| Agent runner in Terminal | Off by default, asks every time, 60 second limit | `apps/terminal` |
| Sandbox | Limits through a Job Object. Real isolation designed, not built | `apps/sandbox`, `docs/sandbox/ARCHITECTURE.md` |

### Problems to fix whatever happens with Tern

1. **Layouts are saved in two places.** Control Centre uses `%APPDATA%\LyfeOS\Workspaces` (`apps/control-centre/src/windows.rs:260`). PR 146 uses `%LOCALAPPDATA%\LyfeOS\Workspaces` (`apps/workspaces/app/src/lib.rs:37`). A layout saved in one will not show in the other. Both read the same file format, so the fix is small. They also name files differently (`<name> layout.toml` in Control Centre), so the same name could end up in two files.
2. **"Project" means three things.** Workspaces has `Project`, Terminal has `projects` in its config, and Automation has `ProjectRequest` (`apps/automation/src/ideas/project.rs`), whose connections are also only in tests.
3. **Workspaces cannot start Terminal on an installed system**, because Setup does not install it.
4. **Closed apps stay closed, and two windows of one app land in one place.** Details and fixes are in [IDEAS.md](IDEAS.md).

**Recommendation.** Workspaces owns "project". Terminal keeps the details of its own sessions, and a Workspaces project only names one. Automation asks Workspaces to open a project by name. The layout folder becomes `%APPDATA%\LyfeOS\Workspaces`, because Control Centre already ships that path on `vibe/main` and its owner test uses it.

## 3. Integration table

"Change" is what LyfeOS would do under option D.

| Tern part | LyfeOS part | Change | Depends on | Conflict | Benefit |
|---|---|---|---|---|---|
| Sessions grouped by project | Workspaces `Project` | Connect it; add an Open button with a result per step | PR 146, folder fix | Three "project" ideas | **High.** One click brings a project back |
| Tabs, panes, saved terminals | Terminal, hosted by Windows Terminal | Call `terminal_launcher.exe` with a project and session | Terminal in Setup | None if Terminal keeps its config | **High** |
| Session daemon | The terminal host | Do not build. Use the host's own feature | Host test on the PC | A second owner of processes | Medium, no code |
| File tree that follows the project | Explorer | Open the project's folders | Explorer accepts a folder already | No new Explorer work, as Marie asked | Medium |
| Editor tabs | Notepad | Later: a list of files to open with `notepad file` | New `files` field | Notepad already restores its own session; do not do both | Medium |
| Pane layout | Workspaces layouts | None | | Tern lays out inside one window, LyfeOS lays out real windows | Already there |
| "Needs you" cards | `notifications-core`, JARVIS pill | Later: show blocked or finished agents, from OSC 7501 | A host that passes it on | Must stay quiet during games | Medium |
| Resume a conversation | Terminal session | Prefer the host's restore. Later OSC 7577 | Host test | Must not run a command the program supplied without checking | Medium |
| Hibernation | Resource Engine | Idea only: suggest closing an idle agent that can resume | Reliable resume first | Wrong guess loses work | Low now |
| ACP client | Terminal host | Do not build | | Another orchestration layer | Avoided cost |
| Command and tool limits | Sandbox | Later: choose limits for a session | Sandbox isolation tier | Limits could be mistaken for safety | Medium later |
| Git views | None | Later: branch and changed-file count, read-only | Git installed by the user | Scope could grow into a Git client | Low to medium |
| Markdown board | Notepad tasks | Only if wanted: a board view of the same file | Marie's answer | A second task store | Low |
| Browser blocks | Brave | None | | Chromium | Avoid |
| Luau plugins | Packages | None | | Unreviewed code with full rights | Avoid |
| SQLite, notebooks, remote | None | None | | Python, network surface, scope | Avoid |
| GPU toolkit and CSS engine | `design-tokens` Win32 helpers | None | | Shared UI choice belongs to LyfeOS's own evaluation | Avoid |
| Settings screens | Settings | None. Workspaces keeps its own data | | A second settings store | None |
| Task manager block | Monitor (Argus) | None | | Duplicate | Avoid |

**Kept as they are:** the window manager in Workspaces, Settings as the preferences store, Monitor as the process view, Packages as the installer view, and each app starting and stopping as its own process.

## 4. Talking between apps

**Recommendation.** Start with what exists: Workspaces starts a program with fixed arguments and records whether it started. No sidecar, no named pipes, no message bus.

| Need | Use |
|---|---|
| Open something | The app's normal command line, with each argument passed separately, never as a shell string |
| Give the agent a task | The existing Echo connection, with its own safety checks |
| Store the project | One file per project beside the layouts, written safely |
| Live agent status | Later, OSC 7501 through the terminal host |

Add a channel between apps only when a feature needs **live** answers, not just "please open". That moment has not come.

## 5. Surface Protocol for LyfeOS

**Verified.** The message format could be used without Tern. The drawing part could not: about 139,000 lines tied to Tern's toolkit. Section 1.3 of the research has the details.

**Recommendation: not now.** Reopen it only when all three are true:

1. two LyfeOS apps need to show each other's live content, and opening the other app is not good enough;
2. the shared UI toolkit has been chosen;
3. someone can name the ten or fewer element kinds needed, instead of 77.

If that day comes, copy these ideas and write a small version: describe content and not looks, stable ids, small updates, a waiting limit, hard size limits, a version question at the start, and a plain fallback. Use a private local pipe instead of terminal messages.

## 6. Agents

**Recommendation.** Agents are ordinary, separate programs that a project can start. LyfeOS gains no new manager for them.

| Agent | How it attaches | Notes |
|---|---|---|
| Claude Code, Codex, Gemini | A saved Terminal session in the project | Works with the existing launch commands. Sign-in stays with the tool |
| OpenCode | The same, as a custom Terminal profile | Not in Terminal's helper list today. It also speaks ACP |
| Other ACP agents | Through a host that has an ACP client | No ACP client in LyfeOS |
| Local models | JARVIS, or OpenCode pointed at the local server | Primary model LFM 3 1.7B. Whether it is good enough for coding is **open** |
| JARVIS | Stays the general assistant. May open a project through a named, confirmed action | Never gives its own permissions to another agent |
| Echo | The existing `agent_task` | Guide mode by default, own checks |

| Concern | Rule |
|---|---|
| Persistence | Show one of three states: **still running**, **resumed**, **opened new**. If unsure, say "opened new" |
| Processes | Whoever started it, owns it. Closing Workspaces never ends a terminal |
| Permissions | Each agent keeps its own. Opening a project approves nothing else |
| Communication | Through the terminal host. Agents do not talk to each other through LyfeOS |
| Isolation | **None today.** Agents in a terminal have the user's full rights. Do not run untrusted code until Sandbox's isolation tier is built and tested |
| Games | Opening a project is refused while a game is running, as Workspaces does now |

Tern's `tern sandbox` does not change this. It sets the same kind of limits LyfeOS Sandbox already has.

## 7. Windows and safety

- Nothing in option D needs administrator rights, a driver, a Windows change or code inside another process.
- Defender, updates, Secure Boot and anti-cheat are untouched. Not tested with any anti-cheat, so no claim is made.
- Tern itself is not installed or bundled.
- After a project opens, Workspaces needs no background work.

## 8. What this means for the open windows

| PR | Needs Tern? | Before merging | After merging |
|---|---|---|---|
| **146, Workspaces** | No | Use the same layout folder as Control Centre, and fix two windows of one app | Add a Projects section in a separate PR (Phase 2) |
| **145, Sandbox** | No | Nothing from this research | Later, a project may pick a Sandbox session. Keep the current honest wording: limits, not isolation |

Both change `ROADMAP.md` and `scripts/build-pack.ps1`, so the second one merged will need a small conflict fix. Neither has been tried on Windows.
