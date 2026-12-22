# What to copy from Tern

Research only, 2026-12-22. Nothing here is built. Marie asked for ideas taken from Tern itself. The seven ideas in [IDEAS.md](IDEAS.md) are to be added as well; this list comes on top.

Tern facts are read at [`5469cf7`](https://github.com/stencil-hq/tern/tree/5469cf783ef37901c43b1e089309afcd369fa484), mostly from its own guide in `docs/src/guide`. I did not run Tern's window. LyfeOS is `vibe/main` at `3411ea8`.

## My picks

| # | Copy from Tern | What it looks like for you | Where it lives | Cost |
|---:|---|---|---|---|
| 1 | **"Needs you" cards** | Claude Code or Codex stops to ask something, and a card appears in the corner: which agent, which project, how long it has waited. Click it and that terminal comes forward | JARVIS pill, with the Terminal app | Medium |
| 2 | **Parked windows** | Set any window aside without closing it. One key deals the parked ones out as cards with a live picture. Pick one and it is back where it was | Workspaces | Medium |
| 3 | **Project note** | Each project has its own note. It opens with the project, and its first line shows on the project card | Notepad and Workspaces | Small |
| 4 | **Drop-down terminal** | One key, and a terminal slides over whatever you are doing. The same key puts it away | Helper | Small |
| 5 | **Task board** | A plain `TODO.md` shown as cards in Todo, Doing and Done. Drag a card and the file changes | Notepad | Medium |
| 6 | **Picture in picture** | A small live view of any window stays on top, such as a build or a video | Workspaces | Small, after 2 |
| 7 | **Review changes** | Read what an agent changed, file by file, tick files off, write comments on lines, and copy the comments to the agent | Its own small app | Large |

Small is one focused change. Medium is a pull request of its own. Large is several.

**Build 1 to 4 first.** They are the most useful for the least work, and together they feel the most like Tern. Number 7 is the most valuable later on, because so much of LyfeOS is written by agents.

## The picks in detail

### 1. "Needs you" cards

**In Tern:** an agent waiting for approval, a question or a sign-in stays as a card at the top right until you deal with it. Cards show how long each has waited, and one key jumps to the oldest (`docs/src/guide/agents.md`, `app/tern/src/needs.rs`).

**Our version:**

- [Claude Code](https://code.claude.com/docs/en/hooks.md) and [Codex](https://learn.chatgpt.com/docs/hooks.md) can both run a small program when they need permission or finish a turn. That program tells the pill. No terminal of our own is needed.
- The user turns it on for each agent, because it adds a line to that agent's settings. LyfeOS shows the exact line first and can remove it. Codex also asks you to trust it.
- **It shows and jumps. It does not approve.** Tern can answer from the card because it runs the agent itself. Approving from outside is easy to get wrong, so you answer in the terminal.
- Agents without such a setting show nothing, never a guess.
- **Done when** two agents in two projects show separate cards, a card leaves once its agent goes on, text from the agent is shown as plain text only, and nothing appears over a game.
- **Open:** finding the right terminal tab, not only the right window. Needs a test on the PC.

### 2. Parked windows

**In Tern:** Park sets a pane aside with its program still running. The parked ones come out as cards in columns: needs you, done, failed, working, idle (`docs/src/guide/tabs-panes-sessions.md`).

**Our version:**

- Works for every normal window, not only terminals. The window is minimised and remembered, and comes back to its old place.
- Cards can be grouped by project. "Needs you" goes first once pick 1 exists.
- Windows has a documented way to show a [live picture of another window](https://learn.microsoft.com/en-us/windows/win32/dwm/thumbnail-ovw). It is only used while the cards are open.
- Skip games, fullscreen and administrator windows, as Workspaces does now.
- **Done when** a parked window returns to its exact place, nothing stays hidden if Workspaces closes or crashes, and there is no work while the cards are closed.
- **Open:** a minimised window may show an old picture or none. If so, show its icon and title.

### 3. Project note

**In Tern:** every session has one note that all its tabs can reach (`docs/src/guide/files.md`, "Session note").

**Our version:**

- One Markdown file in the Notepad vault for each project. This replaces the separate "where I left off" text in [IDEAS.md](IDEAS.md): the card shows the note's first line, so there is only one place to write.
- **Done when** the note opens with the project, the card updates after saving, and a missing note is offered, not created silently.

### 4. Drop-down terminal

**In Tern:** a global key brings a quick terminal over any app (`FEATURES.md`, "Quick terminal").

**Our version:**

- [Windows Terminal already has this](https://learn.microsoft.com/windows/terminal/tips-and-tricks) with `wt -w _quake`. Helper only needs to give it a key.
- Its limits come along: it sits on the top half of the screen, and there is only one.
- **Done when** the key opens and hides it, a clash with another key is reported, and it does nothing during a fullscreen game.
- **Open:** whether running the command again hides it, or Windows Terminal's own key must be set. Test on the PC.

### 5. Task board

**In Tern:** the project's `TODO.md` opens as a board. Editing a card changes only that card's lines, and other programs can edit the file at the same time (`lib/board`).

**Our version:**

- A Board view beside the Tasks page Notepad already has (Ctrl+Shift+T). The file stays normal Markdown, so agents and JARVIS can read it too.
- **This is the one part of Tern whose code is worth copying.** `lib/board/src` is about 1,900 lines, MIT, and draws nothing. It leans on three other small Tern libraries (text lines, comparing, translations) that we would replace.
- If copied: keep the MIT notice and record the URL, commit and changes in `docs/THIRD_PARTY.md`.
- **Done when** moving a card changes only its lines, a file edited elsewhere is reloaded and not overwritten, and Undo works.

### 6. Picture in picture

**In Tern:** any block can float over the others (`docs/src/guide/blocks.md`).

**Our version:** the same live picture as pick 2, in a small window that stays on top. You can look but not click inside; clicking brings up the real window. It closes when the real window closes, and hides during games.

### 7. Review changes

**In Tern:** you read changes file after file, mark files as reviewed, and comment on lines. All comments go to the agent as one review (`docs/src/guide/git.md`, "Reviewing").

**Our version:**

- Read-only for Git: show changes, colour them with our `syntax-highlight` crate, tick files, write comments.
- "Copy comments" makes one text with file names, line numbers and your notes, ready to paste into Claude Code or Mistral.
- No commit, merge, push or branch buttons.
- **Done when** it changes nothing in the repository, handles large and binary files, and runs no program the repository asks for.
- **Not** Tern's Git code: `lib/git` alone is about 26,000 lines and is tied to its window toolkit.

## Good, but later

| From Tern | For you | Why later |
|---|---|---|
| **Terminal text returns after a restart** | Old output is still there | [Windows Terminal can do this](https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-21-release/) since 1.21. We only need to explain or offer the setting. Programs still start again |
| **Send selection to agent** | Pick text in Notepad and copy it with its file name and lines | Small. Goes well with pick 7 |
| **Desktop pet that watches your agents** | Tern's pet Clawdi reacts to typing and follows agent sessions | You parked your own sprite idea for later. When it returns, pick 1 can feed it. Draw our own character |
| **Agents that go to sleep** | An idle agent frees memory and wakes when you type | Off by default even in Tern. Needs reliable resume |
| **Pull request list** | Your open pull requests and their checks in a window | Useful for you, but GitHub's page already does it |
| **CSV and database tables** | Preview shows them as a table | Small need so far |
| **AI limits meter** | How much of your Claude or Codex allowance is left | Tern reads this through its own agent. I found no agreed way to get it |

## The big one: command output as tables

Tern turns the output of 73 kinds of command, such as `git status` or `cargo test`, into tables and trees. It also draws the prompt itself and folds long output.

**All of this needs our own terminal window.** LyfeOS Terminal starts Windows Terminal, which gives us no place to draw. Building a terminal means text drawing, input, selection, screen readers and years of odd cases, and Terminal's design rules it out today ([DESIGN.md](../terminal/DESIGN.md)).

**Recommendation:** not now. None of the seven picks needs it. If you miss it after using them, treat "our own terminal window" as a project of its own.

## Already in LyfeOS

| Tern | LyfeOS |
|---|---|
| Command palette | Launcher, and palettes in Terminal and Notepad |
| Project layouts with tabs and splits | Terminal layouts |
| Carly the assistant, dictation, scheduled tasks | JARVIS, Dictation, Automation |
| Linked notes with `[[name]]` | Notepad's vault |
| Task manager | Monitor |
| File viewers | Preview |
| Whiteboard | Sketch, for drawing |
| Warning before risky commands | Terminal's command check |

## Leave out

| Tern | Why |
|---|---|
| Browser | It is Chromium. You picked Brave |
| Viewing another computer's screen, phones, remote sessions | You picked Parsec. Large network surface |
| Notebooks | Need Python |
| Plugins | Run with your full rights, with no review |
| Full code editor with language servers | A different product from Notepad |
| Full Git client | Large. Pick 7 covers the useful part |
| Infinite plane of agents | Tern leaves it out of its own releases |
| Glass effects and Tern's drawing system | LyfeOS uses solid surfaces |

## Everything in one order

1. **Finish PR 146 and PR 145.** The two-windows bug is fixed in 146.
2. **Projects:** open closed apps, show what worked, and the project note (pick 3) as the "where I left off" line.
3. **Quick wins:** drop-down terminal (pick 4), web pages, tidy the rest, open from anywhere.
4. **"Needs you" cards** (pick 1).
5. **Parked windows and picture in picture** (picks 2 and 6).
6. **Task board** (pick 5).
7. **Review changes** (pick 7).

Each step is useful alone, so you can stop after any of them. Nothing here needs administrator rights, a new background program or a new toolkit. Pick 1 uses the pill, and pick 4 uses Helper, which already run when you turn them on.

**Tests:** the same as in [IDEAS.md](IDEAS.md): stand-ins on Linux for every failure, then an owner test on the PC. For pick 1, fake and oversized messages, two agents at once and an agent that crashes while waiting. For picks 2 and 6, closing Workspaces while windows are parked, two screens and a game. For pick 5, files with odd line endings and a file changed by another program during a drag.
