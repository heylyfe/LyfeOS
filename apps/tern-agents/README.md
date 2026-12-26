# Agent panel for Tern

A panel in [Tern](https://github.com/stencil-hq/tern)'s sidebar. It shows every
agent, whether it is working, finished, ready or needs you, the last thing it said
(when Tern knows it), how many files changed in its folder, and the web pages
agents have open. A pixel pet beside each agent shows how it is doing.

| Do this | To |
|---|---|
| Click an agent | Go to its terminal or chat |
| Point at an agent | Get its icons: changed files, message, stop. Right-click has the same by name |
| Changed files | Open Tern's Git view of the agent's folder. Agents that share a folder share the number |
| Message | Send it a message without leaving what you are doing |
| Stop | Stop the current turn (Ctrl+C for agents other than omp) |
| + | Start an agent, as Tern's own command does |
| ⋯ | Open the panel's settings, check for updates, or stop all agents |
| Click a row under Earlier | Start Claude Code or Codex again in its folder with its last chat, in a new tab. Shows their own list to pick from when there were several. × forgets it |
| The eye on a web page | Show a page an agent is using, or put it away while the agent carries on |

**Check for updates** asks Tern's build service for the newest version. If there is
one, it starts your default agent to test it with this panel. It never installs anything.

**Next agent:** Ctrl+Alt+Shift+Z goes to the agent that needs you, then to one that
finished while you looked elsewhere (green dot).

**Pets:** fifteen to choose from in the panel's settings, or none. *New pet* draws one: 16 by
16 pixels, two pictures that it switches between. *Copy code* gives a text to send
to someone, who pastes it under *Add a pet*. The same code
pasted in LyfeOS Settings (*Your companion*) puts the pet in the JARVIS pill. A code holds only a name and
colours, and anything else is refused.

**Usage left:** the panel's settings can install
[Agent quota](https://github.com/ohmy-july/tern-agent-quota). It reads nothing
until you press Connect there. Then it asks the `claude` or `codex` command every
few minutes. It is someone else's code: this installs the one version we read.

Agents use Tern's own browser (`tern browser`), in the background and without
your mouse or keyboard. On Windows that is WebView2, which Windows 11 already
has. No second browser, server or background program is added, so Obscura is
not needed.

## Try it on Windows

Not run on Windows yet. Needs Git.

1. Install [Tern](https://stencil.so/tern) and open it.
2. In a Tern terminal:

   ```powershell
   git clone --depth 1 -b vibe/main https://github.com/heylyfe/LyfeOS lyfeos-panel
   tern plugin install lyfeos-panel/apps/tern-agents
   ```
3. Open the command palette and choose **Show agent panel**. It puts the tabs on
   the side, because the panel lives in the sidebar.
4. Paste this into your project's `CLAUDE.md` or `AGENTS.md`:

   ```text
   For web pages, use Tern's browser: run `tern browser --help`, then
   `tern browser '{"op":"open","owner":<$TERN_PANE>,"url":"...","show":false}'`.
   Always open pages with "show":false. Only use pages you opened yourself.
   Never control the desktop, the mouse or the keyboard.
   ```

Check: ask the agent to open example.com. The page is listed in the panel and
nothing appears on screen until you press its eye. Old Windows PowerShell (5.1)
drops the quotes in step 4's command; use PowerShell 7 if it reports bad JSON.

Undo: `tern plugin remove lyfeos-agents`.

## What it does not do

- It is not a wall. Agents still reach your files and the internet, and `tern
  browser` can also reach pages you opened yourself. The text in step 4 asks
  agents to behave; nothing enforces it.
- A desktop app that an agent starts still opens on your screen.
- Agents outside Tern are not listed. In a normal Tern terminal it knows Claude
  Code, Codex, Gemini, Copilot and OpenCode by their command. Some of them never
  say when they work, so the panel then says Running.
- Earlier remembers the folder and the program, not the chat: the program itself
  finds its last chat. After a restart Tern may also start the agent again with an
  empty chat; that one can be closed.

## Updates, and the fork

Decided by Marie on 2026-12-22: take Tern's updates and keep them if nothing
breaks. No fork for now; fork `stencil-hq/tern` on GitHub once this is finished.
The panel is a plugin and changes none of Tern's files, so it moves into a fork
as it is.

1. In Tern, turn off Settings > General > **Update automatically**. Otherwise
   Tern installs updates before they are tested.
2. Choose **Check for updates** in the panel's ⋯ menu. The agent uses your plan or credits.
3. If the agent says it is safe, use Tern's own **Check for updates** command to
   install it. If something breaks later, Tern can go back one version.

The test is `tern plugin test apps/tern-agents`, run with the new Tern. It needs
a graphics driver (Mesa's software one will do). `tests/panel.txt` uses stand-in
agents and a Unix shell, so it is left out on Windows. The others check that the
panel loads and takes a click, and that a pet can be chosen, drawn, saved and deleted.

## Checked

2026-12-22, official Tern 1.0.2 (2d7f515) on Linux, signature and SHA-256
verified: the test above, plus a real window where a stand-in agent opened a
hidden page, read it, filled in a form and pressed its button, with showing it,
hiding it and Stop.
The update button was tried for: up to date, a newer version (pretend answer, the
stand-in agent got the request), a bad answer, and no `tern` command. Also in a real window with a stand-in `claude`: the changed files and their button,
the finished dot, Ctrl+Alt+Shift+Z, Resume after closing the window and after
restarting Tern, drawing with the mouse, undo, copying and pasting a pet code, a
bad code, and installing and opening Agent quota (not connected to an account).

No real Claude Code or Codex session, and nothing on Windows. Resume uses `claude
--continue` and `--resume` (in Claude Code's documentation) and `codex resume`
(seen in Codex's issues only).

## Upstream

| Project | Version | Licence | Use |
|---|---|---|---|
| [Tern](https://github.com/stencil-hq/tern) | 1.0.2, source read at 5469cf7 | MIT, plus its `THIRD-PARTY-NOTICES.txt` | Host program, installed by the user. No Tern code is copied here. A build we hand out must keep both files. |
| [Agent quota](https://github.com/ohmy-july/tern-agent-quota) | 0.12.2, commit 3109ebdee1b6c6e37aa3a249ff9907b58430306c | 0BSD (no conditions) | Optional, downloaded from GitHub when the user presses Install. Not copied here. |

The pets are our own drawings.

## Look

The panel and its settings use Tern's own style names (`nav-row`, `pf-row`, `btn`
and others), so they follow its themes. Tern does not promise to keep those names.
If an update changes them, the panel still works but looks plain: compare the
pictures that `tern plugin test` saves after each update.
