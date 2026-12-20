# Terminal alternatives to Windows Terminal

Research only, 2026-12-20. Nothing here was installed or run on Windows. Versions and installer sizes come from each project's latest GitHub release (read through the GitHub API on 2026-12-20). Startup time and memory were **not measured**: no project publishes trustworthy Windows numbers, so the owner test at the end measures them on the target PC.

The LyfeOS Terminal app ([DESIGN.md](DESIGN.md)) is a profile/project launcher, not an emulator. It launches `wt.exe` or falls back to conhost. So for each terminal the question is: **integrate** (link its code), **borrow** (copy an idea, write our own code), or **launch** (start it as a separate program, like `wt.exe` today).

## Recommendation

1. **Keep Windows Terminal as the default host.** It is MIT, ships with Windows 11, and the launcher already targets it. No change.
2. **Add WezTerm and Alacritty as optional launch hosts** (config v2, sketch below). Both take an argument vector and a working directory on their command line, so they fit the existing argv-only, no-shell-string rule. WezTerm is the "good tools" pick: splits, tabs, built-in multiplexer, SSH client, Lua scripting, `wezterm cli`, image protocols. Alacritty is the light pick: 2 MB installer, Apache-2.0, fast, but no tabs or splits by design.
3. **Evaluate Microsoft Intelligent Terminal on the PC** as the agent-friendly host. It is an MIT fork of Windows Terminal with an agent pane and "bring your own model" for any OpenAI-compatible server, so it could talk to the local LFM 3 1.7B through JARVIS's `llama-server` with no cloud. It is experimental (v0.3) and whether it accepts `wt.exe`-style arguments is unverified.
4. **Borrow ideas, do not link code.** The table under "Ideas to borrow" maps each idea to the app.
5. **Launch only, never link:** Warp (AGPL-3.0, cloud-first AI), Cmder (bundles GPL-3.0 Clink), mintty (GPL-3.0). **Skip:** Kitty (no Windows, GPL-3.0, embeds Python) and Ghostty (no Windows app yet; watch `libghostty`).

Default chosen without asking: WezTerm over Tabby/Wave as the "tools" host, because Tabby and Wave are Electron apps of 150 MB+ installers and do not accept an arbitrary argv to launch, while WezTerm does.

## Comparison

Sizes are the Windows x64 installer from the latest release. "—" means the release has no Windows asset or the API returned no size.

| Terminal | Version (date) | Licence | Win installer | Built-in tools | Windows maturity | LyfeOS fit |
| --- | --- | --- | --- | --- | --- | --- |
| [Windows Terminal](https://github.com/microsoft/terminal) (baseline) | 1.25.3521.0 (2026-12-19) | MIT | 22 MB msixbundle, 11 MB zip | Tabs, panes, search, profiles, session restore, Quake mode, JSON settings | Native, in-box on Win 11 | **Current host** |
| [Intelligent Terminal](https://github.com/microsoft/intelligent-terminal) | 0.3.3491 (2026-12-17) | MIT | 84 MB msixbundle | Windows Terminal features + agent pane, per-tab agents (OpenCode built in, Copilot, Claude plugin), BYOM (Ollama or any OpenAI-compatible URL), session history, vertical tabs | Experimental (Microsoft says so); Windows only | **Evaluate as host**; borrow agent pane |
| [WezTerm](https://github.com/wezterm/wezterm) | 20240203-110809-5046fc22 (2024-02-03), nightlies since | MIT (+ OFL-1.1 bundled fonts) | 40 MB setup.exe, 63 MB zip | Tabs, splits, multiplexer (local, SSH, unix domains), built-in SSH, serial, Lua config, `wezterm cli`, search, quick select, copy mode, sixel/iTerm2/kitty images | Long-standing Windows support; **last tagged release is almost 3 years old**, active work ships as nightlies | **Optional launch host**; borrow quick select |
| [Alacritty](https://github.com/alacritty/alacritty) | 0.17.0 (2026-04-06) | Apache-2.0 | 2 MB msi, 5 MB portable | Vi mode, regex search, hints (URLs), `alacritty msg` IPC, TOML config. No tabs/splits by design | Mature, ConPTY-based | **Optional launch host** (light) |
| [Wave Terminal](https://github.com/wavetermdev/waveterm) | 0.14.5 (2026-04-16) | Apache-2.0 | 156 MB exe, 171 MB msi | Block layout (terminals, editor, browser, previews), durable SSH sessions, `wsh` CLI, inline file preview, Wave AI with BYOK and local models (Ollama, LM Studio, vLLM) | Windows 10 1809+ x64; Electron + Go | **Borrow** blocks, durable sessions, inline preview |
| [Tabby](https://github.com/Eugeny/tabby) | 1.0.238 (2026-10-07) | MIT | 161 MB setup, 177 MB portable | SSH/telnet/serial, SFTP, Zmodem, encrypted secrets container, splits, tab restore, plugins (incl. third-party MCP server and Claude Code tab plugins), Quake mode | Mature; Electron; its own README says it is not lightweight | **Borrow** connection manager; launch only |
| [Warp](https://github.com/warpdotdev/warp) | v0.2026.06.03.09.49.stable_00 (latest GitHub release) | AGPL-3.0 (client open-sourced 2026-04-28) | — (installers on warp.dev) | Command blocks, AI agents, workflows, notebooks, team sharing | Windows builds exist; login optional since 2024-11, but AI and team features are cloud services | **Launch only** (AGPL, cloud-first AI); borrow blocks idea |
| [Rio](https://github.com/raphamorim/rio) | 0.5.32 (2026-11-15) | MIT | 10 MB msi, 23 MB portable | Tabs, splits, wgpu renderer, sixel/iTerm2 images | Windows listed as supported; small project, less proven | Watch; possible light host later |
| [Contour](https://github.com/contour-terminal/contour) | 0.8.0.9335 (2026-10-23) | Apache-2.0 | win64 msi/zip (size not returned) | Sixel, Unicode/grapheme work, vi mode, profiles | Windows builds published; small project | Watch |
| [ConEmu](https://github.com/ConEmu/ConEmu) | 23.07.24 (2023-07-24) | BSD-3-Clause | 7 MB setup | Tabs, splits, Quake mode, hotkeys, task presets | Mature but no release since 2023 | Skip (stale) |
| [Cmder](https://github.com/cmderdev/cmder) | 1.3.26 (2026-11-10) | MIT; bundles ConEmu (BSD-3) and Clink (GPL-3.0) | zip/7z (size not returned) | ConEmu + Clink line editing + optional Git for Windows | Mature, portable | **Launch only** (GPL piece) |
| [mintty](https://github.com/mintty/mintty) | not checked | GPL-3.0+ | ships with Git for Windows / MSYS2 | Fast, sixel images, Cygwin/MSYS/WSL | Mature | **Launch only** (already on PCs with Git Bash) |
| [Ghostty](https://github.com/ghostty-org/ghostty) | 1.4.0 ([notes](https://ghostty.org/docs/install/release-notes/1-4-0)); no GitHub releases | MIT | — | Native UI, splits, tabs, kitty images | **No Windows app.** Maintainer, 2026-04-15: "There is no set timeline"; `libghostty` already supports Windows as a target ([discussion](https://github.com/ghostty-org/ghostty/discussions/12290)) | Watch `libghostty` |
| [Kitty](https://github.com/kovidgoyal/kitty) | 0.51.1 (2026-11-23) | GPL-3.0 | — (no Windows build) | Splits, layouts, kittens, kitty graphics protocol, remote control | Not supported on Windows | Skip |
| [Zellij](https://github.com/zellij-org/zellij) (multiplexer, runs inside a terminal) | 0.46.1 (2026-11-24) | MIT | 31 MB msi, 35 MB zip | Panes, tabs, layouts, session resurrection, plugins (WASM), web client (optional, a no-web build exists) | Windows MSVC builds now published; maturity unverified | Possible **custom profile** (it is a console program) |
| [wmux](https://github.com/openwong2kim/wmux) | not checked | MIT ([article](https://dev.to/wong2kim/wmux-run-claude-code-codex-and-gemini-cli-side-by-side-on-windows-pkg)) | — | Side-by-side agent CLIs, browser panel exposed as MCP tools, OSC 133 events, done/danger notifications, PTY daemon for persistence | Windows-native (ConPTY + Electron + xterm.js); small project | **Borrow** notifications, OSC 133 events |

### Startup speed and memory

Not measured. The only independent Windows benchmark found is keypress-to-pixel **latency**, not startup or memory: [Chad Austin, 2024-02-18](https://chadaustin.me/2024/02/windows-terminal-latency/) (Windows 10, i7-4771, GTX 1060, 240 Hz camera, median of 5). In an 80x50 window: conhost 33 ms, mintty 33 ms, WezTerm 62.5 ms, Alacritty 62.5 ms, Windows Terminal 66.7 ms. The same post notes Windows Terminal 1.19 later halved its latency. These are old versions on different hardware; treat as background only. Vendor pages (for example Warp's) are marketing and are not used.

Expectation, not measurement: Electron apps (Wave, Tabby, wmux) start slower and use more memory than native ones (Windows Terminal, Alacritty, WezTerm, Rio). The owner test below checks this.

## Ideas to borrow

| Idea | Seen in | Where it would go in LyfeOS Terminal |
| --- | --- | --- |
| Agent pane with bring-your-own model pointed at a local OpenAI-compatible URL | Intelligent Terminal, Wave | Agent helper: a `local-jarvis` provider that targets JARVIS's local `llama-server`. Keeps the explicit-trigger and no-auto-run rules in [AGENT-HELPER.md](AGENT-HELPER.md). |
| Command blocks and prompt marks (OSC 133) | Warp, Wave, wmux | Last-command and last-output context for the agent helper, instead of scraping text. Needs shell integration, so a later step. |
| Durable sessions that survive restarts | Wave, wmux, WezTerm mux, Zellij | Recent sessions already exist; full persistence belongs to the host. Zellij as a custom profile gives it without new code. |
| "Task finished" / "dangerous command" notifications | wmux, Intelligent Terminal (Claude plugin) | Later, through the LyfeOS notification surface. |
| Connection manager for SSH/serial | Tabby, WezTerm | A `custom` profile per host already works (`ssh.exe` argv). No secrets in config, as today. |
| Quick select / hints for paths and URLs | WezTerm, Alacritty | Host feature; nothing to build. |

## Launch-host sketch (config v2, not built)

The parser rejects unknown fields, so adding a host needs `"version": 2`. Proposed field: `settings.host` = `"windows_terminal"` (default) | `"conhost"` | `"wezterm"` | `"alacritty"`, plus `settings.host_executable` (empty = discover). Each host gets the same resolved argv, working directory and environment block as today, created with `CreateProcessW`:

| Host | argv (from upstream CLI docs, untested on Windows) | Note |
| --- | --- | --- |
| WezTerm | `wezterm.exe start --always-new-process --cwd <dir> -- <argv...>` | `--always-new-process` so the environment block is not lost to an already-running WezTerm GUI. |
| Alacritty | `alacritty.exe --working-directory <dir> -e <argv...>` | Alacritty rebuilds a command line for ConPTY on Windows; quoting must be checked with the existing spaces/quotes test cases before shipping. |
| Intelligent Terminal | unknown until tested | Only if it accepts `wt.exe` `new-tab` arguments; then it reuses the Windows Terminal path and bootstrap. |

No Windows result is claimed for any of these.

## Licences and obligations

Nothing in this document adds a dependency, so the SBOM does not change. If one is ever integrated:

- **MIT / BSD-3-Clause / Apache-2.0** (Windows Terminal, Intelligent Terminal, WezTerm, Alacritty, Wave, Tabby, Rio, Contour, ConEmu, Ghostty, Zellij, wmux): keep the copyright and licence text in `THIRD_PARTY.md`; Apache-2.0 also requires carrying any `NOTICE` file and marking changed files. WezTerm bundles OFL-1.1 fonts, which must keep their licence if redistributed.
- **GPL-3.0 / AGPL-3.0** (Kitty, mintty, Clink inside Cmder, Warp): never linked into a LyfeOS binary. Launching an installed copy as a separate process is fine and creates no obligation for LyfeOS code.
- Embeddable cores, only if LyfeOS ever renders its own terminal (out of scope in [DESIGN.md](DESIGN.md)): `alacritty_terminal` (Apache-2.0), WezTerm's `termwiz` and `portable-pty` (MIT), `libghostty` (MIT).

## Owner test (on the PC, after the break)

1. Install Windows Terminal (already there), WezTerm, Alacritty and Intelligent Terminal. Skip any you do not want.
2. For each, open one PowerShell tab, wait 60 seconds, then run in another window:
   `Get-Process WindowsTerminal,wezterm-gui,alacritty,IntelligentTerminal -ErrorAction SilentlyContinue | Select-Object Name,@{n='PrivateMB';e={[int]($_.PrivateMemorySize64/1MB)}}`
   (process names are guesses; use Task Manager if one does not match).
3. Time a cold start (after a reboot) with a phone stopwatch from double-click to blinking prompt. Do it 3 times and keep the middle one.
4. In Intelligent Terminal, add a BYOM provider pointing at JARVIS's local `llama-server` URL and ask one question. Note whether it works with no sign-in.
5. Paste the numbers into this file under "Startup speed and memory", marked as measured on the Ryzen 5 9600X / RX 9060 XT / 16 GB PC.

## Sources

Repository metadata and releases: GitHub API, 2026-12-20. Other pages:
[Warp open source](https://www.warp.dev/blog/warp-is-now-open-source),
[Warp login lifted](https://www.warp.dev/blog/lifting-login-requirement),
[Intelligent Terminal 0.2 local models](https://devblogs.microsoft.com/commandline/intelligent-terminal-0-2-is-here-with-local-model-support/),
[Wave AI modes](https://docs.waveterm.dev/waveai-modes),
[Wave README](https://github.com/wavetermdev/waveterm/blob/main/README.md),
[Tabby README](https://github.com/Eugeny/tabby/blob/master/README.md),
[Ghostty Windows Q&A](https://github.com/ghostty-org/ghostty/discussions/12290),
[Windows latency benchmark](https://chadaustin.me/2024/02/windows-terminal-latency/),
[wmux article](https://dev.to/wong2kim/wmux-run-claude-code-codex-and-gemini-cli-side-by-side-on-windows-pkg).
