# Tern research

Checked 2026-12-22. Read this one first; the comparison and the roadmap build on it.

- [TERN_ARCHITECTURE_COMPARISON.md](TERN_ARCHITECTURE_COMPARISON.md): how Tern maps onto LyfeOS, and options A to D.
- [TERN_INTEGRATION_ROADMAP.md](TERN_INTEGRATION_ROADMAP.md): what to build, in which order, and how to test it.
- [TERN_FEATURES.md](TERN_FEATURES.md): which Tern features to copy, what they look like, and one order of work.
- [IDEAS.md](IDEAS.md): the seven ideas worth adding to Workspaces, ranked.

## Recommendation

**Do not put Tern, or any of its code, into LyfeOS. Finish Workspaces, and copy a few of Tern's ideas.**

1. LyfeOS already has the piece Tern would add: a `Project` that opens a layout, a terminal, folders, sound and an agent task together. It was written and tested, but **no app uses it and most of its connections do not exist**. Finishing it is far cheaper than adopting Tern.
2. The apps stay separate. Workspaces opens them and says what happened. It does not become a terminal, an editor or an agent host.
3. For agents in a terminal, **try Microsoft's Intelligent Terminal before building anything**. It is MIT, based on Windows Terminal, and already covers most of what is attractive in Tern's agent side. It has security limits, listed below.
4. Mistral's two open windows do not need Tern. **Workspaces (PR 146) needs two fixes first**: it saves layouts in a different folder from Control Centre, and two windows of one app are put in the same place. **Sandbox (PR 145) needs nothing from this research.**

## How to read this

Every claim carries one of four labels.

| Label | Meaning |
|---|---|
| **Verified** | Read in source at the pinned commit, or measured here. Says how. |
| **Interpretation** | My reading of what verified facts mean. |
| **Recommendation** | What I think LyfeOS should do. |
| **Open** | Not known. Says what would answer it. |

"Verified" never means "works on Windows". **Nothing here was run on Windows.** All Windows statements come from reading code.

## Sources

| Source | Pinned at | Licence |
|---|---|---|
| [Tern](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484) | `5469cf7`, 2026-12-22; also the v1.0.2 release files | MIT |
| [Intelligent Terminal](https://github.com/microsoft/intelligent-terminal/tree/2d0b919ad2bb008ae98c4376116ff3822049f75e) | `2d0b919`, 2026-12-22 | MIT |
| [LyfeOS `vibe/main`](https://github.com/heylyfe/LyfeOS/tree/3411ea836690c0318bea690db1c5f3e1ca30bc12) | `3411ea8` | Undecided |
| LyfeOS PR 145 (Sandbox window) | `2ed5fe3` | |
| LyfeOS PR 146 (Workspaces window) | `98ae83a` | |
| LyfeOS PR 147 (Mistral's Tern research) | `f5c0017` | |
| [OSC 7501 Program Status](https://mitchellh.com/writing/program-status-osc7501) | 2026-10-06 | None stated |
| [OSC 7577 Program Resume](https://www.superlogical.com/rex/docs/build/program-resume) | rev 0.6, 2026-12-01 | None stated |
| [ACP agent list](https://agentclientprotocol.com/get-started/agents) | 2026-12-22 | |

File paths without a link are inside the pinned repository named in the sentence.

## 1. What Tern is

**Verified.** Tern is a terminal application written in Rust with its own window system, layout, text and GPU drawing. On top of that it has file, editor, Git, browser, database, notebook, task board and agent panels.

| Fact | Value | How checked |
|---|---|---|
| First commit | 2026-09-28, an import | `git log` |
| First 1.0 release | 2026-12-20, two days before this check | Release list |
| Authors | 4,666 of 4,972 commits by one person | `git shortlog` |
| Rust lines | about 1.0M in `app/`, 1.46M in `lib/` | Raw count, with tests and generated code |
| Locked packages | 1,051 | `Cargo.lock` |
| Compiler | A pinned nightly Rust | Toolchain file |
| Windows program | `tern.exe` is **412 MB**, plus about 1.7 MB of console files | Downloaded v1.0.2; hash matched the manifest |
| Windows download | 134.7 MB zip, 91.7 MB installer | Same |

**Interpretation.** It is impressive and very new. One main author, three months of public history and a two-day-old 1.0 make it a poor foundation for something LyfeOS must maintain.

### 1.1 Layers

**Verified.**

| Layer | Where | Role |
|---|---|---|
| Window | `app/tern/src` | Draws tabs and panes. Can close without ending sessions. |
| Session daemon | `app/tern/src/daemon` | One per user. Owns the shells, screens and saved state. |
| Terminal engine | `lib/term` | Reads terminal output, holds the screen, talks to Windows ConPTY. |
| Terminal view | `lib/termview` | Draws a terminal screen. |
| UI framework | `lib/ui`, `lib/kit`, `lib/css`, `lib/gfx`, `lib/platform`, `lib/window` | Tern's own toolkit. Direct3D 11 on Windows. |
| Surface panels | `sdk`, `lib/term/src/surface`, `app/tern-surface` | Native panels sent by programs in a terminal. |
| Agents | `lib/acp`, `app/tern/src/acp`, `app/tern-acpchat` | Starts and talks to agents. |
| Plugins | `app/tern-plugins` | Runs Luau scripts. |

### 1.2 Terminal engine and persistent sessions

**Verified.**

- The daemon owns the terminals. Closing the window leaves programs running.
- It is not always running. With no window and no live pane it stops after 10 seconds, or 60 seconds if no window ever connected (`IDLE_EXIT`, `FIRST_CLIENT`, [`server.rs:185-190`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/app/tern/src/daemon/server.rs#L185-L190)). Starting at login is optional.
- It saves state every 10 seconds, with up to 2 MiB of history per pane and 64 MiB in total, under `%LOCALAPPDATA%\Tern` (`daemon/state.rs`).
- **A reboot ends every program.** Panes come back with old text and a new shell. Only a fixed list is started again, such as Claude, Codex, Gemini, Copilot, OpenCode, Vim, Helix, lazygit and pagers ([`restartable`, `state.rs:1105`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/app/tern/src/daemon/state.rs#L1105)). Builds, servers and scripts are not.
- Replacing the daemon while keeping shells alive works on macOS and Linux only. On Windows, updating it ends the programs, and it asks first.
- **Hibernation** (`daemon/server/hibernate.rs`): an idle pane is saved and its program stopped to free memory, but only if that program can provably resume. Typing wakes it. It is experimental and off by default (`HibernateSettings`, `settings.rs`).

**Interpretation.** "Persistent" means three different things: still running, restarted with its conversation, or only the old text shown. LyfeOS must never show these as one state.

### 1.3 Surface Protocol (TSP)

**Verified.**

- A program in a terminal writes hidden messages into its normal output. Tern turns them into native panels: cards, tables, trees, forms, charts and more. The Rust SDK lists 77 kinds ([`sdk/rust/src/wire.rs`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/sdk/rust/src/wire.rs)).
- **There is no registration.** The program asks "do you speak TSP?" and a normal terminal simply does not answer ([handshake](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/protocol/handshake.md)). The program then falls back to plain text.
- The program sends *what* to show. Tern decides layout, look and animation. The program never measures text.
- Each node has a stable id. After the first picture, only changes are sent.
- Clicks and typing come back as events. The program keeps the real state; Tern keeps the drawn state, focus and scroll position.
- Flow control: at most two frames may be waiting for an answer.
- Limits: 64 KiB per message chunk, 16 MiB per picture or file, 200,000 nodes and 64 levels per panel.
- On Windows it depends on Tern's **own bundled console files**. The console built into Windows drops these messages (`lib/term/src/pty/conpty.rs`).

**Interpretation.** Splitting what to show from how it looks, with stable ids, small updates and flow control, is good design and worth copying as an idea. The transport is not a good fit for LyfeOS: it is built to pass through a terminal and over SSH, while LyfeOS apps are ordinary windows. The protocol code is separate from Tern, but the part that *draws* is not. `app/tern-surface` alone is about 139,000 lines and depends on roughly 30 Tern libraries.

**Could LyfeOS adapt it as a general protocol?** Legally yes, it is MIT. Technically the SDK is small enough (about 8,000 lines). In practice LyfeOS would still have to write the whole renderer, and no LyfeOS app has asked for one. **Recommendation:** defer. Section 5 of the comparison gives the condition for reopening it.

### 1.4 Plugins

**Verified.** Plugins are Luau scripts. Tern's own page says there is no review, no signing, no permission list and no question before a plugin acts, and that service and window entries run with the user's full rights ([security.md](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/docs/src/concepts/security.md)). Separate plugin UI bundles are restricted.

**Interpretation.** Tern is honest about this and it is a normal choice for a terminal. It conflicts with LyfeOS, where actions are named, confirmed and logged. **Recommendation:** avoid.

### 1.5 Agents

**Verified.**

- ACP is an open protocol between an agent program and an app. Tern starts the agent as a child process and talks to it over standard input and output (`lib/acp`).
- Its built-in catalogue covers Claude and Codex (through npm adapters), Copilot, Antigravity and Mistral's Vibe. Any other ACP command can be added.
- By default Tern **offers** its own file and terminal tools to an agent, unless that agent is listed in `own_tools` ([`acp/mod.rs:345`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/app/tern/src/acp/mod.rs#L345)). On Windows, commands run through PowerShell.
- Permission questions from the agent are shown to the user.
- Status and resume use two open conventions that are **not** Tern inventions: OSC 7501 (idle, working, blocked, done, error) and OSC 7577 (how to resume this conversation).

**Interpretation.** Being asked for permission is not isolation. An agent that ignores the protocol runs with the user's full rights.

### 1.6 Files, Git, browser, board, SQLite, notebooks, remote

**Verified** from the guides in `docs/src/guide` and the matching libraries. These are feature descriptions; I did not run them.

| Feature | What it does | Fit for LyfeOS |
|---|---|---|
| Files and editor | File tree that follows the terminal, quick preview, editor tabs | Explorer and Notepad do this. The "folder follows the project" idea is useful. |
| Git | Graph, changes, review view, GitHub pull requests | LyfeOS has none. A small read-only status is useful; a full client is a project of its own. |
| Task board | Reads and writes a plain Markdown file, changing only edited lines (`lib/board`) | Nice idea: the file stays the truth. Belongs in Notepad if wanted. |
| Browser | Web pages drawn by the system engine, WebView2 on Windows (`lib/platform/src/webview.rs`) | Avoid. WebView2 is Chromium. Marie already chose Brave. |
| SQLite | Browse and edit databases | Avoid for now. No stated need. |
| Notebooks | Runs `.ipynb` cells in a Python process (`lib/notebook`) | Avoid. Needs Python; LyfeOS has no Python runtime. |
| Remote | Sessions on other machines over SSH, UDP, or Stencil's relay | Avoid. Large network surface, and no current need. |
| `tern sandbox` | On Windows: a Job Object with CPU and memory caps that ends the programs on close (`sandbox/windows.rs`) | Already equal to what LyfeOS Sandbox does today. **It is a limit, not isolation.** |

### 1.7 Windows gaps

**Verified.**

- Tern cannot see a pane's program arguments, folder or child programs on Windows. `FOLLOWS` is true only for macOS and Linux ([`process.rs:22`](https://github.com/stencil-hq/tern/blob/5469cf783ef37901c43b1e089309afcd369fa484/app/tern/src/daemon/process.rs#L22)). It relies on shell integration instead.
- It uses two ConPTY flags its own comments call undocumented. The comments also say Windows Terminal opens its console the same way (`conpty.rs:53-57`), so this is a smaller risk than it sounds.
- Upstream publishes no Windows performance results.

## 2. Performance

**Verified, measured here.** Linux container, 4 virtual CPUs, no network, v1.0.2, session daemon only, no window, one run each. **This is not a Windows result.**

| State | Memory (PSS) | Threads | CPU over 10 s idle |
|---|---:|---:|---:|
| Daemon, no panes | 67 to 68 MiB | 14 | |
| Daemon, 4 idle shells (shells not counted) | 89 MiB | 27 | 0 ticks |

**Verified, upstream numbers, not repeated here.** Tern's own Linux benchmark lists 123 MiB idle for a settings page in its UI toolkit, against 328 for Electron and 160 for GPUI. It also flags 21 of 78 runs as noisy, and its long list peaks at 642 MiB, worse than Electron's 549.

**Interpretation.** The idle cost is reasonable for what it does. The cost for LyfeOS would be the 412 MB program, build time and maintenance, not idle CPU.

**Open.** Windows start-up time, memory, battery and GPU use, and behaviour beside a game. Only a test on the target PC answers these.

## 3. The alternative: Microsoft Intelligent Terminal

Mistral's documents do not mention it. LyfeOS already lists it under "evaluate" in [`docs/terminal/ALTERNATIVES.md`](../terminal/ALTERNATIVES.md).

**Verified from its source and documents.**

| Wanted from Tern | In Intelligent Terminal |
|---|---|
| Agents in panes | Copilot, Claude, Codex, Gemini, OpenCode, Antigravity, and custom ACP commands |
| Local models | OpenAI-compatible addresses, including keyless local ones, through Copilot or OpenCode |
| Agent status | OSC 7501, marked as dev builds in `doc/program-status.md` |
| Programs survive closing the window | Yes, opt-in per tab. Not a crash, app update, sign-out or reboot (`doc/specs/tab-keep-running.md`) |
| Layout, text and conversations come back | Yes, for supported agents (`doc/specs/restore-after-close.md`) |
| Fits LyfeOS Terminal | It keeps Windows Terminal's command line and has the alias `wtai.exe`. LyfeOS Terminal has a `windows_terminal_executable` setting for such a program (`apps/terminal/src/launch.cpp:394`) |

**Verified risks, from its own [`doc/security-model.md`](https://github.com/microsoft/intelligent-terminal/blob/2d0b919ad2bb008ae98c4376116ff3822049f75e/doc/security-model.md).**

- It is an experimental fork.
- **Any program in one of its panes can type into another pane.** Microsoft's draft says the earlier barrier was removed on purpose.
- Its "ask before acting" settings exist but are not enforced on the paths they reviewed.
- Logs and saved text can hold secrets.
- Claude and Codex adapters are fetched through `npx`.

**Interpretation.** Good for trusted projects with an agent you already trust. Wrong for untrusted code, or beside an administrator window.

**Open.** Whether the `wtai.exe` setting really works with LyfeOS layouts, and which of these features are in the public build. A short test on Marie's PC answers both.

## 4. Licence

**Verified.**

- Tern and its SDK are MIT, copyright Stencil Labs 2026. Copying is allowed if the copyright and licence text travel with it.
- A real build also carries a 2.19 MB third-party notice file, MPL-2.0 packages (`cssparser`, `selectors`, `symphonia` and others), modified vendored packages, and fonts, icons and grammars with their own terms.
- The OSC 7501 and 7577 pages state no licence.

| Reuse | Allowed? | Obligation |
|---|---|---|
| Ideas and behaviour, own code | Yes | None. Credit the source in docs. |
| Copy MIT source files | Yes | Keep the notice, record URL, commit and changes in `docs/THIRD_PARTY.md` |
| Modify MPL-2.0 files | Yes | Publish those modified files |
| Fonts, icons, names, logo | Check each one | MIT on the code does not cover them |
| Implement OSC 7501 or 7577 | Probably, as a message format | Write own code; do not copy the page text |

This is an engineering reading, not legal advice. **Recommendation:** ideas only, so no new obligation and no new package.

### Upstream record

| Project | Version | Licence | Obligations | Reason |
|---|---|---|---|---|
| Tern | `5469cf7`, v1.0.2 | MIT | None while no code is copied | Studied. **Not adopted:** size, age, overlap, plugin trust |
| Intelligent Terminal | `2d0b919` | MIT | None when installed separately by the user | **Evaluate** as an optional terminal host. Not forked, not bundled |

## 5. What was right and wrong in PR 147

I read all three of Mistral's documents and checked them against the source.

**Right, and kept here:** how sessions and the daemon work, how TSP frames and limits work, the plugin trust problem, the ACP tool default, the benchmark caveats, the licence, choosing the hybrid option, not importing Tern, and JARVIS staying in charge of its own permissions.

**Wrong or missing:**

| In PR 147 | What I found |
|---|---|
| Treats the Workspaces connections as existing pieces to join up | Terminal, folder and audio connections are **only implemented in tests**. No window calls `Project` at all. |
| Did not notice | Control Centre and PR 146 save layouts in **different folders** |
| Did not notice | LyfeOS has **three** separate "project" ideas |
| Did not notice | Terminal is not in the Setup pack, so an installed LyfeOS has nothing to launch |
| Describes the daemon as a lasting service | It stops itself after 10 seconds when idle and empty |
| Leaves OpenCode support open | OpenCode speaks ACP (`opencode acp`), and Tern restarts it after a reboot |
| Leaves out the closest alternative | Intelligent Terminal already covers most of the agent part |
| Not mentioned | Hibernation, `tern sandbox`, the open OSC 7501 and 7577 conventions, the 412 MB program, the project's age, missing Windows process information |
| Proposes a new project-session process and named pipes early | Not needed. Workspaces can start each app by its normal command line |
| Targets `main` | Work goes to `vibe/main` |

PR 147 can be closed once this is accepted. I have not touched it.

## 6. Unanswered questions

1. Does LyfeOS Terminal work with `wtai.exe`, including layouts and the start folder? Test on the PC.
2. Which Intelligent Terminal features are in its public build? Same test.
3. How do Terminal, Intelligent Terminal and Tern compare on Marie's PC for start-up time, memory and typing delay beside a game?
4. Which agents send OSC 7501 on Windows, and does it get through the built-in console?
5. Does Marie want a task board at all?
