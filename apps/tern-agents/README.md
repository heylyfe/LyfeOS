# Agent panel for Tern

A panel in [Tern](https://github.com/stencil-hq/tern)'s sidebar. It shows every
agent, whether it is working, ready or needs you, the last thing it said (when
Tern knows it), and the web pages agents have open.

| Button | Does |
|---|---|
| New | Starts an agent, as Tern's own command does |
| The agent's name | Goes to its terminal or chat |
| Message | Sends it a message without leaving what you are doing |
| Stop, Stop all | Stops the current turn (Ctrl+C for agents other than omp) |
| Watch, Hide | Shows a page an agent is using, or puts it away while the agent carries on |
| Check for updates | Asks Tern's build service for the newest version. If there is one, starts your default agent to test it with this panel. It never installs anything |

Agents use Tern's own browser (`tern browser`), in the background and without
your mouse or keyboard. On Windows that is WebView2, which Windows 11 already
has. No second browser, server or background program is added, so Obscura is
not needed.

## Try it on Windows

Not run on Windows yet. Needs Git.

1. Install [Tern](https://stencil.so/tern) and open it.
2. In a Tern terminal:

   ```powershell
   git clone --depth 1 -b claude/agent-browser-tern https://github.com/heylyfe/LyfeOS lyfeos-panel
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
nothing appears on screen until you press Watch. Old Windows PowerShell (5.1)
drops the quotes in step 4's command; use PowerShell 7 if it reports bad JSON.

Undo: `tern plugin remove lyfeos-agents`.

## What it does not do

- It is not a wall. Agents still reach your files and the internet, and `tern
  browser` can also reach pages you opened yourself. The text in step 4 asks
  agents to behave; nothing enforces it.
- A desktop app that an agent starts still opens on your screen.
- Agents outside Tern are not listed.

## Updates, and the fork

Decided by Marie on 2026-12-22: take Tern's updates and keep them if nothing
breaks. No fork for now; fork `stencil-hq/tern` on GitHub once this is finished.
The panel is a plugin and changes none of Tern's files, so it moves into a fork
as it is.

1. In Tern, turn off Settings > General > **Update automatically**. Otherwise
   Tern installs updates before they are tested.
2. Press **Check for updates** in the panel. The agent uses your plan or credits.
3. If the agent says it is safe, use Tern's own **Check for updates** command to
   install it. If something breaks later, Tern can go back one version.

The test is `tern plugin test apps/tern-agents`, run with the new Tern. It needs
a graphics driver (Mesa's software one will do). `tests/panel.txt` uses stand-in
agents and a Unix shell; on Windows only `tests/load.txt` is used, which checks
that the panel loads and takes a click.

## Checked

2026-12-22, official Tern 1.0.2 (2d7f515) on Linux, signature and SHA-256
verified: the test above, plus a real window where a stand-in agent opened a
hidden page, read it, filled in a form and pressed its button, with Watch, Hide
and Stop.
The update button was tried for: up to date, a newer version (pretend answer, the
stand-in agent got the request), a bad answer, and no `tern` command. No real Claude Code or Codex session, and nothing on Windows.

## Upstream

| Project | Version | Licence | Use |
|---|---|---|---|
| [Tern](https://github.com/stencil-hq/tern) | 1.0.2, source read at 5469cf7 | MIT, plus its `THIRD-PARTY-NOTICES.txt` | Host program, installed by the user. No Tern code is copied here. A build we hand out must keep both files. |
