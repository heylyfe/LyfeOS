# vibe/main

`vibe/main` is `main` plus all the draft PRs and feature branches from the vibe work, combined with normal merge commits so that everything builds and tests together. Created 2026-12-20 at Marie's request.

- `main` is untouched. Nothing was pushed to, merged into or changed on `main`.
- The original PRs (#9, #13 to #171, except #76, #145, #146, #147 and #149) are still open, unchanged. `vibe/main` only reads their branches.
- No force pushes. Every merge is a `--no-ff` merge commit, so `git log --first-parent vibe/main` lists them in order.
- Base: `main` at `d763fa2`.

## Status of every open PR (thirty-fifth pass, 2026-12-23, vibe/main at `f924452` + docs)

| PR | Title | Latest head | Head in vibe/main? |
|---|---|---|---|
| #187 | Settings: a Shortcuts page for every LyfeOS shortcut, and the Windows key can open our Search | `b3475e4` | Yes (after Marie's yes). All checks pass. The Windows key opened Search 10 of 10 times on GitHub's Windows Server. Not tried on a real PC, in a game or with anti-cheat. |
| #186 | Print Screen without restarting Helper, `setup.exe repair` opens the apps again, Archive without a blank console, our Calculator first in Launcher | `17fc60a` | Yes (after Marie's yes). All checks pass. Print Screen, repair and Archive were seen working on GitHub's Windows Server. A real PC, a sign-out and in, and "calc" in a real Launcher window are not tested. |
| #185 | Settings: a Tweaks page, a before and after game test, a crash check, and 90 gaming tweaks judged | `922bb17` | Yes (after Marie's yes). All checks pass. The new switches and the game test worked on GitHub's Windows Server with a small test game. Not tried on a real PC, in a real game or with a Radeon card. |
| #180 | Voice control: start while you still talk, and act when something shows up on screen | this branch | Yes (after Marie's yes). Tried on Linux only, with real speech recordings but no microphone. Not tried on Windows. |
| #181 | Magnitude as an engine for voice control, with Gemma 4 12B as the bigger brain | `17298dd` | Yes (after Marie's yes). All tests pass on Linux and it type-checks for Windows; GitHub's machines did not run it. The real Magnitude and model were tried on a Linux processor with 8 practice screens. Windows, the Radeon, speed and a whole task are not tested. |
| #184 | JARVIS: timers, reminders, weather, modes, lock and sleep by voice, and the "CPU usage" fix | `76cdceb` | Yes (after Marie's yes). Not tried on a real PC. |
| #183 | The bugs from the VM test: Calculator typing, Clock alerts, Media closing, Workspaces, Print Screen, Automation, Control Centre, Launcher, cut-off text | `b88f22c` | Yes (after Marie's yes). All checks pass. Most fixes were seen working on GitHub's Windows Server. The Launcher fixes, Setup's Print Screen question, an alert popping up and a real PC are not tested. |
| #182 | Our calendar from the taskbar clock (optional Windhawk add-on, off by default), and questions in LyfeOS's own look | `64fd24c` | Yes (after Marie's yes). All checks pass. The small calendar and Settings were tried in Wine only, with a stand-in for WinGet. The add-on compiles but has never run in a real taskbar; Windhawk and games with anti-cheat are not tested. |
| #179 | Linux (Ubuntu in WSL) and Docker Desktop as ticks on the coding page of Packages | `083f99d` | Yes (after Marie's yes). All checks pass. Installing and removing were tried in Wine only, with stand-ins for WinGet and WSL. Real WSL, Docker and games with anti-cheat are not tested. |
| #177 | Startup pictures Dream and Cat beside the rose, and a cat of your own from a file kept out of Git | this branch | Yes (after Marie's yes). Tried in Wine only; the first sign-in and Setup's new question were not tried on real Windows. |
| #173 | Five upgrades (every app opened on GitHub's Windows, Update all with real icons, Move to a new Windows, network drivers on the stick, PC check-up) and a quieter Notepad | this branch | Yes (after Marie's yes). All checks pass, 25 app windows open on GitHub's Windows. Update all, Move and PC check-up were tried in Wine only; the stick with drivers and a real PC are not tested. |
| #176 | Set up coding tools in one go, on the Code tab of Packages | this branch | Yes (after Marie's yes). Tests pass on GitHub's Windows machines; the page and the installing were tried in Wine only, with a stand-in for WinGet. |
| #175 | Five performance modes: Normal, Gaming, Saver, Minimal and AI | this branch | Yes (after Marie's yes). Tried in Wine only, which has no power plans. Memory and power savings not measured. |
| #170 | Choose an engine and a model, a DFlash2 switch, and a look for newer AI engines | this branch | Yes (after Marie's yes). Tried on Linux and in Wine only, with the real llama.cpp and LFM 3. No real Strata, Unsloth or CUDA engine used, DFlash2 not measured on the Radeon. |
| #171 | Everything that opens at sign-in, Store apps out of the background, and the way to remove Edge | `a1fb561` | Yes (after Marie's yes). Tests pass on GitHub's Windows machines; the switches were tried in Wine only. |
| #169 | Windows tracking off and extras such as Copilot removed, asked in Setup, undone in Settings | `89b5a62` | Yes (after Marie's yes). Tests pass on GitHub's Windows machines; the switches and the removal were tried in Wine only. |
| #168 | Voice control: plan at each pause, before the talk key is released | `d8fb673` | Yes (after Marie's yes). Tried on Linux only, without a real microphone. |
| #166 | Packages is an app store: WinGet's list, picked GitHub projects, search and downloads | `e550f91` | Yes (after Marie's yes). Tried in Wine only, with stand-ins for WinGet and GitHub releases. |
| #167 | Voice control: change a task midway, "undo that", learned routines, and a door for Claude Code and Codex | `621ab81` | Yes (after Marie's yes). Tried on Linux only. No real Claude Code or Codex used through the door. |
| #165 | Game Library: the games of every launcher on one wall, with their real covers | `055ddcb` | Yes (after Marie's yes). Tried in Wine only, with invented launchers and real covers. |
| #163 | Voice control: pick Claude, Codex, any AI CLI, an API key or a local model | `b37ba49` | Yes (after Marie's yes). Tried on Linux, and the model menu in Wine. No real account used. |
| #161 | Desktop widgets: clock, weather, month, PC, a cat, and your own from text files | `6ef2307` | Yes (after Marie's yes). Tried in Wine only. |
| #164 | Settings redesigned: folding side list, wallpapers inside, 50 Windows settings, dark at sunset | `c37eda3` | Yes (after Marie's yes; contains #162). Tried in Wine only. |
| #162 | Backgrounds: ten Japan pictures, and the flower at the first sign-in | `f805a04` | Yes, as part of #164. Tried in Wine only. |
| #160 | A pixel companion in the JARVIS pill, yours to choose or add | `922be86` | Yes (after Marie's yes). Tried in Wine only. |
| #159 | Try apps before installing, faster zips, idle Dictation | `57ac048` | Yes (thirty-seventh pass, after Marie's yes). Tried in Wine only. |
| #158 | Notepad: closing keeps every tab and every unsaved text, one window | `16a6c12` | Yes (thirty-sixth pass, after Marie's yes). Tried in Wine only. |
| #157 | Safe settings and updates: nothing lost, open apps come back | `cc9a9b9` | Yes (thirty-fifth pass, after Marie's yes). Tried in Wine only. |
| #156 | Voice control of the PC, and a quicker JARVIS with Peter's voice | `381546e` | Yes (after Marie's yes; settings conflicts with #160 solved, both kept). Tried on Linux, and the mouse stop and Continue button in Wine. |
| #155 | OS plan, and stage 1: every app knows when a game runs | `09a96b4` | Yes (thirty-fourth pass, after Marie's yes). Tried in Wine only. |
| #154 | Session: one background process that connects the apps | `bad5065` | Yes (thirty-third pass, after Marie's yes). Tried in Wine only. |
| #153 | Bug fixes across 14 apps | `9e186cd` | Yes (thirty-first pass; fixes below). Tried in Wine only. |
| #152 | Ten ideas from niche open-source apps | `5352a78` | Yes (thirty-second pass, after Marie's yes; fixes below). Tried in Wine only. |
| #151 | Agent control panel for Tern | `f398cef` | Yes (thirtieth pass). A plugin for Tern in `apps/tern-agents`, not in the pack or Setup. Tried with Tern on Linux and a stand-in agent only. |
| #150 | Workspaces window, agent chats, parked windows, Notepad board and the Review app | `ff27978` | Yes (thirtieth pass; fixes below). Contains and replaces #146. Tried in Wine only. |
| #149 | Sandbox window | `1704e14` | **No.** Scrapped by Marie on 2026-12-22; #151 takes its place. |
| #148 | Tern research for Workspaces | `b43b287` | Yes (thirtieth pass; text only) |
| #147 | Tern integration research | `f5c0017` | **No.** Targets `main`, and #148 covers the same ground. |
| #146 | Workspaces setup card window | `98ae83a` | Only through #150, which contains it |
| #145 | Sandbox window, first version | `2ed5fe3` | **No.** Scrapped together with #149. |
| #143 | ASCII pictures that loop in empty windows | `6dc642c` | Yes (merged by its own thread, no CI) |
| #142 | Updates: a window for the LyfeOS updater | `dc33f72` | Yes (merged by its own thread, no CI) |
| #141 | Automation: window, macro recorder and JARVIS | `9dcdc94` | Yes (merged by its own thread, no CI) |
| #140 | Dictation: Cohere Transcribe 2 instead of TinyASR | `75badb1` | Yes (merged by its own thread, no CI) |
| #139 | Eleven app windows in one shared look | `ef243db` | Yes (merged by its own thread, no CI) |
| #138 | Mail: Outlook and Hotmail, writing, replying and sending | `fe71818` | Yes (thirtieth pass; one text fix below). Outlook and Hotmail stay off until Marie registers the app with Microsoft (`docs/mail/HOTMAIL-SETUP.md`). Never used with a real mailbox. |
| #136 | Preview: sandbox files without administrator rights | `ae6aa32` | Yes (merged by its own thread, no CI) |
| #137 | Weather: our own light window | `4f27652` | Yes (merged by its own thread, no CI). Checked with real forecasts for 8 cities against MET Norway; tried in Wine only. |
| #144 | New app logos: one small object per app | `claude/project-thread-j82c5k` | Yes (merged by its own thread, no CI). Tried in Wine only. #137 and #142 add the same `IconKind` names: keep one and drop their drawing code in `win32.rs`. |
| #135 | Correct the wiki against vibe/main | `bc65f99` | Yes (merged by the wiki thread; text only) |
| #134 | Development wiki | `3f022d8` | Yes (merged by the wiki thread; text only) |
| #133 | Mail: every inbox in one window | `735a633` | Yes (twenty-ninth pass; fixes below). Reads and searches only. Never tried with a real mailbox. |
| #132 | Browser setup: a cleaner, lighter Brave with full undo | `claude/project-thread-qdfnkx` | Yes (merged by its own thread after #133). Tried in Wine with stand-ins for WinGet and Brave only. |
| #131 | Network: one-click "Why is it slow?" window | `ec80de4` | Yes (twenty-eighth pass). Sends nothing until the button is pressed. |
| #130 | Dictation: offline push-to-talk | `2b909e0` | Yes (twenty-eighth pass). Prototype: started from the command line with local model files; not in the pack or Setup. |
| #129 | Preview: find and copy text in PDFs | `0b4f121` | Yes (twenty-eighth pass; one test conflict with #127, both kept) |
| #128 | Screenshot: pin, step markers, colour picker | `3f97cc8` | Yes (twenty-eighth pass; Helper regression fixed on vibe/main) |
| #127 | 13 app ideas and bug hunt fixes | `25ae889` | Yes (merged by its own thread) |
| #126 | Control Centre: new layout | `ff67525` | Yes (merged by its own thread) |
| #125 | Helper, Control Centre, typing in Notepad, closed-app reminders, opt-in clipboard recording | `38ece24` | Yes (twenty-seventh pass). Clipboard recording is off by default and asks first. |
| #124 | Whole-system check: app clashes, one-command pack, first-day checklist | `736ce12` | Yes (twenty-sixth pass) |
| #123 | Security review: safety gaps in Echo, JARVIS and the notes vault | `9398aa7` | Yes (twenty-fifth pass). Browsers can't connect to Echo; risky names, Return and Space ask first in Background and Drive; on-screen names stay off Mistral by default. |
| #122 | Shared native UI kit and motion | `748b1cd` | Yes (twenty-fifth pass). New drawing helpers in `design-tokens`; no app uses them yet. |
| #121 | Desktop Agent: streaming planner | `586a73b` | Yes (twenty-fifth pass; the PR branch itself was rebuilt on top of #123) |
| #120 | Desktop Agent phase 6: instant commands, macros and local history | `00ecf8e` | Yes (twenty-fifth pass; the PR branch itself was rebuilt on top of #123 and #121). Macros are plain JSON on the PC and can hold typed text. |
| #119 | Daily follow-ups | `6d9876d` | Yes (twenty-fifth pass) |
| #118 | Media: library, quick edit and subtitles | `8429b6e` | Yes (twenty-fifth pass; one Windows lint fixed on vibe/main) |
| #117 | Echo acting indicator (pill and outline) | `102f10a` | Yes (twenty-fifth pass) |
| #116 | JARVIS vault memory and morning brief | `500bc49` | Yes (twenty-fifth pass). Memory writes always ask, even in Full Access. |
| #115 | JARVIS host: Desktop Agent voice tool always confirms (my fix) | `a31071a` | Yes (twenty-fourth pass) |
| #114 | Desktop Agent phases 4 and 5: vision fallback and voice tasks | `ea72c49` | Yes (twenty-fourth pass). Screenshots off by default and only to a loopback vision endpoint; voice always Guide mode. |
| #113 | JARVIS: hand screen tasks to Echo in Guide mode | `c602b12` | Yes (twenty-third pass). Always confirms (even with Full Access), always sends `mode: guide`, never starts Echo or changes Drive by itself. |
| #112 | Daily: split into Calculator, Clock, Notes and Calendar over `daily-core` | `63887fb` | Yes (twenty-third pass) |
| #111 | Desktop Agent phase 3: connect Echo Rust session | `12b99bf` | Yes (twenty-second pass). Drive off by default (`echo.drive_enabled` = false) and also needs per-session consent. MSVC check not runnable on Linux (`ring`). |
| #110 | Local checks: allow Echo's pinned git source and find the gate fixture (my fix) | `a0229ff` | Yes (twenty-first pass) |
| #109 | UI: finish shared app look (Media and Clipboard use the shared theme) | `a37c947` | Yes (twenty-first pass). Clipboard's own licence validator still stops on `design-tokens` having no licence (parked). |
| #108 | UI: shiori signature and owner-drawn Daily buttons (ribbon never covers text) | `5027b06` | Yes (twenty-first pass) |
| #107 | Sketch: bump zip to 9.10.0, RUSTSEC-2026-0548 (my fix) | `df3317a` | Yes (twenty-first pass) |
| #106 | UI: shared app look (fonts, spacing, dark inputs) | `79d2dd0` | Yes (twenty-first pass) |
| #105 | Desktop Agent: Echo brain in Rust, local and Mistral planners | `0f6a8e2` | Yes (twenty-first pass). MSVC check not runnable on Linux (`ring` needs the Windows SDK). |
| #104 | JARVIS host: app commands and read-aloud notes | `6f2fdf5` | Yes (twenty-first pass) |
| #103 | Add Sketch painting app (Phase A) | `53a1ba3` | Yes (twenty-first pass) |
| #102 | Preview: highlighted previews and Open in handoffs | `6fd799c` | Yes (twenty-first pass) |
| #101 | Workspaces: optional Echo desktop-agent step | `e159a5d` | Yes (twenty-first pass) |
| #100 | JARVIS: read-only vault search | `0384715` | Yes (twenty-first pass) |
| #99 | Screenshot: opt-in annotation and Notepad vault export | `d9b5c39` | Yes (twenty-first pass; Settings conflict with #98, both kept) |
| #98 | Vault MCP: share the notes vault with any AI app | `fe0df8e` | Yes (twenty-first pass) |
| #97 | Notepad: settings, recent files and command palette | `6021905` | Yes (twentieth pass) |
| #96 | Daily calendar, reminders, ICS, and Launcher today results | `ab93354` | Yes (twentieth pass; conflicted with #95 in 12 Launcher files, both kept) |
| #95 | Add Launcher quick actions and JARVIS confirmations | `6e83412` | Yes (twentieth pass) |
| #94 | Media: playlist, video resume, slideshow, and safe media keys | `b81d09d` | Yes (twentieth pass) |
| #93 | Add Media image viewer and Media Foundation player | `2c888fe` | Yes (nineteenth pass) |
| #92 | Add optional search-first Launcher | `be9dade` | Yes (nineteenth pass) |
| #91 | Daily: calculator, persistent clock and sticky notes | `b950802` | Yes (nineteenth pass) |
| #90 | Notepad: graph, image attachments, and Clipboard Inbox | `09e960c` | Yes (nineteenth pass) |
| #89 | Screenshot: capture history and offline OCR | `ae2c345` | Yes (eighteenth pass) |
| #88 | JARVIS host: confirmed app commands and push-to-talk hotkey | `8653578` | Yes (eighteenth pass; the earlier head `7fda918` failed the Windows build) |
| #86 | Clipboard: shared history config, Notepad vault export (base vibe/main) | `1b28053` | Yes (seventeenth pass) |
| #84 | JARVIS: opt-in Full Access mode (rebased on #81) | `b95dc96` | Yes (eighteenth pass). Off by default and forced off whenever Core is built; turns on only after the Settings disclaimer and the exact typed reply `I understand`. Builds on #81's PendingAction/confirm flow; protected categories still need a separate confirmation every time. |
| #75 | Setup: Bloom startup as a 3D ASCII rose (base vibe/main) | `1c45df7` | Yes (seventeenth pass) |
| #74 | JARVIS: language, memory recall and timeout checks (base vibe/main) | `59a7622` | Yes (seventeenth pass; real recall test adapted to #81's confirm step) |
| #73 | Updater: delta updates and connection-cost safety in the runtime (base vibe/main) | `ab9a83e` | Yes (seventeenth pass) |
| #72 | Preview: clear too-large, blocked and unsupported messages (base vibe/main) | `36281d8` | Yes (seventeenth pass) |
| #87 | JARVIS host: fix the Windows build and clippy (base vibe/main, follow-up to #83) | `51982c3` | Yes (seventeenth pass) |
| #85 | Screenshot: local capture, Settings and Notifications integration (base vibe/main) | `0ad87de` | Yes (seventeenth pass) |
| #83 | JARVIS Voice host, opt-in (base vibe/main) | `e787b97` | Yes (seventeenth pass; Windows build fixed by #87) |
| #82 | Notepad: headless editor core and local notes vault (base vibe/main) | `5886f93` | Yes (seventeenth pass) |
| #81 | JARVIS Core: confirm before acting, action log (base vibe/main) | `326e26c` | Yes (seventeenth pass) |
| (no PR) | Branch `vibe/polish-clipboard-archive-64f74d`: Clipboard `clear-all`, Archive progress, cancel and overwrite confirmation, owner PC runbook (pushed without a PR to avoid billed CI) | `f403dd0` | Yes (sixteenth pass) |
| #80 | Connect Voice events to the JARVIS wake pill: push-to-talk event, pill forwarding, three Settings toggles (base vibe/main) | `527c791` | Yes (sixteenth pass) |
| #79 | JARVIS wake pill: state model, animation timeline, painter, Windows overlay (base vibe/main) | `457ec23` | Yes (sixteenth pass) |
| #78 | Network: opt-in health history, "was my connection bad at time X?" queries, Monitor lines (base vibe/main) | `883f6b1` | Yes (sixteenth pass) |
| #77 | Terminal: confirmed Windows agent runner, agent-ask/agent-explain, copy last output, search scrollback (base vibe/main) | `1b295fa` | Yes (sixteenth pass) |
| #76 | Network: opt-in health history (first version, base vibe/main) | `1e0817e` | **No.** Superseded by #78, the same feature from another chat with more hardening (fail-closed writer, strict record format, history CLI, 49 tests vs 44) and no new crate dependencies. Merging both would add two history stores. |
| #71 | Setup: rose welcome, update-everything screen, pack as update media (base vibe/main) | `05157a0` | Yes (sixteenth pass) |
| #70 | Preview: clear the 15 dependency vulnerabilities (base vibe/main) | `4134e94` | Yes (sixteenth pass) |
| #69 | Setup: smooth install/uninstall, checker, `setup.exe` and the one-installer pack (base vibe/main) | `3f3e452` | Yes (fifteenth pass) |
| #68 | Setup bug hunt: never adopt foreign app folders, seal torn journals, re-check plans (base vibe/main) | `0063c04` | Yes (fifteenth pass) |
| #67 | Sandbox: recover an audit log whose last line was cut off (base vibe/main) | `69aeb66` | Yes (fifteenth pass) |
| #66 | Setup core (P5): modular per-user install/uninstall, reversible shell integration, stable per-app launcher (base vibe/main) | `f0764c1` | Yes (fifteenth pass) |
| #65 | Syntax colours: token scopes, `crates/syntax-highlight`, terminal schemes (base vibe/main) | `1862279` | Yes (fifteenth pass) |
| #64 | Bug hunt: 10 fixes across Packages, JARVIS, Voice, Notifications, Archive, Recovery, Settings, Sandbox (base vibe/main) | `3621363` | Yes (fifteenth pass) |
| #63 | Voice: in-tree wake-word matcher replaces Rustpotter (base vibe/main) | `fd1c2d6` | Yes (fifteenth pass) |
| #50 | Updater delta updates and safety controls (base vibe/main) | `8c2fbd0` | Yes (fifteenth pass; open since 18:12 and missed in the tenth pass, which only checked #36/#37) |
| #62 | Terminal round 3: saved splits, history and prediction, safety check, error explainer, agent pane, startup line (base vibe/main, builds on #57) | `ffd41e7` | Yes (fourteenth pass) |
| #61 | Notifications formatting fix (base vibe/main) | `8003d38` | Yes (fourteenth pass) |
| #60 | Notifications: shared core crate and design (base vibe/main) | `e2fa82c` | Yes (fourteenth pass) |
| #58 | Local checks script, `deny.toml`, cross-crate smoke test, `docs/TEST-REPORT.md` (base vibe/main) | `6a20379` | Yes (twelfth pass) |
| #57 | Terminal: WezTerm/Alacritty hosts and command palette (base vibe/main) | `0045ab6` | Yes (twelfth pass) |
| #56 | Voice: `serde_json` 1.0.157, RustSec fixes (base vibe/main) | `5b3502e` | Yes (twelfth pass) |
| #55 | Archive: `zip` 9.10 and `sevenz-rust2` 0.28, RustSec fixes (base vibe/main) | `f665ad4` | Yes (twelfth pass) |
| #59 | Workspaces round 3: game-safe mode, smart zones, context switch, headless desktop (base vibe/main) | `6bd36ac` | Yes (same files as `08a1350`, merged in the thirteenth pass) |
| #54 | Workspaces round 2: auto-switch, undo, capture, rescue, projects (base vibe/main) | `b9e0b72` | Yes (twelfth pass) |
| #53 | Terminal alternatives research, docs (base vibe/main) | `65ba6e6` | Yes (twelfth pass) |
| #52 | Align Automation/Sandbox serde pins (base vibe/main) | `4359087` | Yes (twelfth pass) |
| #51 | Workspaces core: multi-monitor layouts (base vibe/main) | `f5b0d28` | Yes (eleventh pass; its own checks were green first) |
| #49 | Gaming ping monitor: network-diagnostics gaming core, Resource Engine network adapter, Automation network trigger (base vibe/main) | `041ae01` | Yes (ninth pass) |
| #48 | CI cost cut: no push or schedule runs, changed crates only on PRs, manual full run (base vibe/main) | `9889ab6` | Yes |
| #47 | Sandbox core and agent tools (base vibe/main) | `e6d84c5` | Yes |
| #46 | JARVIS turn latency: prompt cache reuse, GBNF intent decoding, timing telemetry (stacked on PR #13) | `93c8b55` | Yes |
| #45 | Settings reset_to_default and Recovery repair of invalid settings | `6063975` | Yes. Same branch as PR #43 (two new commits on top), merged as the PR #43 update |
| #44 | Terminal profile and project session core (C++17), startup and agent helper cores | `aee10f9` | Yes. vibe/main's `apps/terminal` now matches PR #44 exactly; the vibe/main-only script change was dropped |
| #43 | Recovery core: verified repair and rollback | `6063975` | Yes (based on vibe/main, plus a build fix, see conflict 14) |
| #42 | Read-only Windows network diagnostics core | `3151ad7` | Yes |
| #41 | Audio core mixer backends | `079c479` | Yes (supported-only by default; meeting mode added in `079c479`) |
| #40 | Sandbox architecture and verification plan (docs) | `30cf553` | Yes |
| #39 | Isolated automation workers, signed recipe libraries and idea cores | `1bc0d9e` | Yes. Only its own commits; its cherry-picked copy of the Automation core was dropped for the identical vibe/main copy |
| #38 | Settings providers and per-user config | `87b87a8` | Yes. Only its own commit `87b87a8`; its cherry-picked copies of the Settings core and design tokens were dropped for the identical vibe/main copies |
| #37 | Windows updater swap backend and signing runbooks | `a3cf79f` | Yes |
| #36 | Signed updater core with verified rollback | `e74e9de` | Yes |
| #35 | Connect Resource Engine to JARVIS residency | `959cca9` | Yes (based on vibe/main; merged last) |
| #34 | Constrained automation core | `4fcadc1` | Yes |
| #33 | Reversible Settings core and specification | `93e5265` | Yes |
| #32 | Packages performance deep-dive and read-only benchmark | `d9e7836` | Yes |
| #31 | Resource Engine record and replay bench | `ad1ff94` | Yes, without its vendored copy of the core (see below) |
| #30 | Explorer, Search and Storage performance research | `b6b7849` | Yes |
| #29 | Resource Engine policy core | `397c18b` | Yes |
| #28 | Packages update checks and dry-run plans | `7601f26` | Yes (its cherry-picked copies of PR #25 kept once) |
| #27 | JARVIS turn-time research | `f1fc144` | Yes |
| #26 | Resource Engine design | `5576fce` | Yes |
| #25 | Packages source core and refresh cache | `f8967d5` | Yes |
| #24 | UI framework evaluation | `d41979b` | Yes |
| #23 | Preview: design, isolated workers, Office/SVG, PDF, Windows sandbox, egui window | `fc7d338` | Yes (sixteenth pass). Windows CI green on this head ([run 50662131386](https://github.com/heylyfe/LyfeOS/actions/runs/50662131386): self-test 1/1, worker 66/66, UI 77/77, 0 ignored). Merged after reverting the old revert `78d4b08`. Its 15 dependency vulnerabilities are fixed by #70. |
| #22 | Clipboard popup, pins, shared theming | `17ce9ff` | Yes |
| #21 | Packages spec | `cc2dd93` | Yes |
| #20 | Storage/Search/Explorer review fixes | `195272a` | Yes |
| #19 | Archive crate | `1de4926` | Yes |
| #18 | Design tokens | `af1105c` | Yes |
| #17 | Full ROADMAP | `61a0929` | Yes |
| #16 | JARVIS Core to Voice bridge | `a220eb1` | Yes |
| #15 | CI workflow (with the CI cost cut since `c956e56`) | `c956e56` | Yes (vibe/main keeps its PR #48 version of the workflow) |
| #14 | Voice | `d0d3c21` | Yes (includes the flaky interrupt-timeout test fix) |
| #13 | JARVIS Core | `409a001` | Yes. The Core language fix has not been pushed to PR #13 yet, so it is not in vibe/main. |
| #9 | Desktop workflows (ROADMAP additions) | `bcb93fc` | Yes (fifteenth pass, merged by hand; see below) |

## What was merged, in order

### First pass

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 1 | PR #15 CI | `claude/project-thread-1b0zvk` | `d6ecd8d` | `9cec9d4` | `.github/workflows/rust.yml` |
| 2 | PR #17 ROADMAP | `claude/project-thread-gkb5km` | `61a0929` | `7f780c4` | Full roadmap in `ROADMAP.md` |
| 3 | PR #18 design tokens | `vibe/design-tokens-298350` | `af1105c` | `ed27ee4` | `crates/design-tokens`, `docs/design/` |
| 4 | PR #19 Archive | `vibe/archive-crate-ffbcc0` | `1de4926` | `71ba17d` | `apps/archive` |
| 5 | PR #21 Packages spec | `vibe/packages-spec-c2378f` | `cc2dd93` | `86e2884` | `docs/packages/SPEC.md` |
| 6 | PR #24 UI framework evaluation | `vibe/ui-framework-evaluation-c12998` | `d41979b` | `b808752` | `docs/design/UI-FRAMEWORK-EVALUATION.md` |
| 7 | Explorer, Search, Storage | `feature/storage-search-live` | `dc87098` | `eb42e84` | `apps/explorer`, `apps/search`, `apps/storage` |
| 8 | PR #20 review fixes | `vibe/review-storage-search-live-af5ee4` | `195272a` | `6579be3` | GUI test lock fix, dead code removal |
| 9 | PR #13 JARVIS Core | `vibe/jarvis-7c32a2` | **`409a001`** | `e8dd4cf` | `apps/jarvis`, `docs/jarvis/` |
| 10 | PR #14 Voice | `vibe/jarvis-voice-ab58a0` | `434bd43` | `a2686a9` | `services/voice`, `services/voice-espeak`, `services/voice-tinyasr` |
| 11 | PR #16 Core to Voice bridge | `claude/project-thread-mfo6so` | `a220eb1` | `916a4a0` | `apps/jarvis-voice-bridge` |
| 12 | PR #22 Clipboard | `vibe/clipboard-64f74d` | `0a7ebcd` | `4ba9975` | `apps/clipboard` |
| 13 | PR #23 Preview | `vibe/preview-crate-b9d737` | `4f643de` | `ce3821c` | `apps/preview` |
| 14 | PR #25 Packages core | `vibe/packages-core-c2378f` | `b68045d` | `33133f2` | `apps/packages` |
| 15 | PR #15 update | `claude/project-thread-1b0zvk` | `e99ac05` | `40f8cbc` | Bridge and Packages CI entries (superseded, see below) |

### Second pass

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 16 | PR #22 update | `vibe/clipboard-64f74d` | `17ce9ff` | `02f175d` | Clipboard popup, pins, theming, `docs/clipboard/DESIGN.md` |
| 17 | PR #25 update | `vibe/packages-core-c2378f` | `f8967d5` | `f35a8f4` | Packages refresh cache, `docs/packages/RESEARCH.md` |
| 18 | PR #26 | `vibe/resource-engine-design-62ac8b` | `5576fce` | `5bb9ac9` | `docs/resource-engine/DESIGN.md` |
| 19 | PR #27 | `vibe/speed-research-7c32a2` | `f1fc144` | `a1f16f2` | `docs/jarvis/SPEED-RESEARCH.md` |
| 20 | PR #14 update | `vibe/jarvis-voice-ab58a0` | `d0d3c21` | `1eb8554` | Unwind-safe interrupt timeout test |
| 21 | PR #28 | `vibe/packages-update-check-c2378f` | `7601f26` | `c01b5a0` | Packages update checks and dry-run plans |
| 22 | PR #29 | `vibe/resource-engine-core-62ac8b` | `397c18b` | `e24702a` | `apps/resource-engine`, its own `resource-engine.yml` workflow |

PR #13 and PR #15 had no new commits since the first pass. PR #23's new heads (`0866cb8`, then `f654a96`) were skipped (see the table above).

### Third pass

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 23 | PR #31 | `vibe/resource-engine-bench-62ac8b` | `ad1ff94` | `8fd9135` | `apps/resource-engine-bench`, its own `resource-engine-bench.yml` workflow |
| 24 | PR #30 | `vibe/storage-performance-research-7c32a2` | `b6b7849` | `463749b` | `docs/performance/EXPLORER-SEARCH-STORAGE-RESEARCH.md` |

| 25 | PR #23 | `vibe/preview-crate-b9d737` | `0187885` | `d84a53e` | Preview PDF and Windows worker sandbox. **Reverted** in `78d4b08`, see the status table |
| 26 | PR #32 | `vibe/packages-performance-deep-dive-c2378f` | `d9e7836` | `d415d97` | `apps/packages-bench`, `docs/packages/BENCHMARK-RUNBOOK.md`, `docs/packages/PERFORMANCE-DEEP-DIVE.md` |

Follow-up commit `e808be3` removes PR #31's vendored core (see conflict 10), and `dd5bbeb` adds the Packages bench to the CI matrix. PR #32 is a separate crate (`apps/packages-bench`) that does not copy `apps/packages`, so nothing was de-duplicated there.

Because `78d4b08` reverts a merge, git treats PR #23's earlier commits as already merged. When the Preview fix lands, first revert `78d4b08` (`git revert 78d4b08`) and then merge `vibe/preview-crate-b9d737` again, or the SVG, PDF and sandbox code will not come back.

### Fourth pass

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 27 | PR #33 | `vibe/settings-core-82bd84` | `93e5265` | `934f2df` | `apps/settings`, `docs/settings/SPEC.md` |
| 28 | PR #34 | `vibe/automation-core-d8da91` | `4fcadc1` | `ec4ce6d` | `apps/automation`, `docs/automation/DESIGN.md` |
| 29 | PR #36 | `vibe/updater-core-56ff59` | `e74e9de` | `c796041` | `apps/updater`, `docs/updates/DESIGN.md`, `*.pem`/`*.pub` in `.gitignore` |
| 30 | PR #35 | `vibe/resource-engine-jarvis-62ac8b` | `959cca9` | `e3ed61f` | `apps/resource-engine-jarvis` (uses `apps/jarvis`, `apps/resource-engine` and `apps/resource-engine-bench` by path, no copies), its own workflow, CI matrix entry |

No conflicts. Commit `e6dc66c` adds Settings, Automation and Updater to the CI matrix (PR #35 added its own entry). Preview was left out again (see the status table).

### Fifth pass

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 31 | PR #38 | `vibe/settings-providers-82bd84` | `87b87a8` | `858e9c5` | Settings theme and Clipboard providers, per-user config backend, `crates/clipboard-config` |
| 32 | PR #37 | `vibe/updater-win32-signing-56ff59` | `fad4d82` | `fdbd9f9` | `apps/updater/swap` (Windows swap backend), `docs/updates/RUNBOOK.md`, `docs/updates/SIGNING.md` |

Commit `987bb77` adds the Updater swap backend and Clipboard config to the CI matrix. The Recovery PR (base vibe/main) had not been opened yet, so it is for the next pass.

### Sixth pass

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 33 | PR #39 | `vibe/automation-workers-d8da91` | `a54b718` | `0931f3e` | Isolated automation workers and built-in actions |
| 34 | PR #40 | `claude/project-thread-nb54zv` | `30cf553` | `c20895b` | `docs/sandbox/ARCHITECTURE.md` |
| 35 | PR #41 | `vibe/audio-core-a34902` | `701b8a2` | `e1124cd` | `apps/audio`, `docs/audio/DESIGN.md` |
| 36 | PR #42 | `vibe/network-diagnostics-9016cf` | `544c8c4` | `d7fca35` | `apps/network`, `docs/network/DESIGN.md` |
| 37 | PR #43 | `claude/project-thread-bkmuao` | `1a9a572` | `fb9fd0f` | `apps/recovery`, `docs/recovery/` |
| 38 | PR #43 update / PR #45 | `claude/project-thread-bkmuao` | `6063975` | `bfdba49` | Settings `reset_to_default`, Recovery repair of invalid settings through it |
| 39 | PR #44 | `vibe/terminal-core-69c7a8` | `d40dfd1` | `aad2ce8` | `apps/terminal` (C++17, CMake), `docs/terminal/DESIGN.md`, `.github/workflows/terminal.yml` |

Commit `717a42c` fixes the Recovery build (conflict 14); `31445b9` and `16ac8b0` fix the Terminal MSVC build (conflict 15). The PR #43 update adds commits to `apps/settings` (owned by PR #33/#38): it was based on vibe/main, so it merged cleanly.

### Seventh pass

PRs #37, #39, #41, #42 and #44 got new commits from their chats after the sixth pass, and PR #46 is new.

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 40 | PR #39 update | `vibe/automation-workers-d8da91` | `66fa163` | `7d0ba6a` | Automation research recipes, safety validation, `automation.yml` |
| 41 | PR #41 update | `vibe/audio-core-a34902` | `1def476` | `d5a99a2` | Audio owner-testing checklist, volume stepping |
| 42 | PR #42 update | `vibe/network-diagnostics-9016cf` | `7e74b8c` | `bcdfacb` | PDH sampling hardening, diagnostics inspector, Windows owner checklist, `network.yml` |
| 43 | PR #37 update | `vibe/updater-win32-signing-56ff59` | `a3cf79f` | `fcaefc8` | Updater swap hardening, owner test checklist, `updater-swap.yml` |
| 44 | PR #44 update | `vibe/terminal-core-69c7a8` | `a6c127e` | `5175901` | `/utf-8`, a test tweak for MSVC, MSVC job pinned to `windows-2022` |
| 45 | PR #46 | `vibe/jarvis-speed-lowrisk-7c32a2` | `93c8b55` | `7c8f28b` | JARVIS prompt-cache reuse, type-first GBNF decoding, opt-in timing telemetry, residency measurement, `jarvis.yml` |
| 46 | PR #39 update | `vibe/automation-workers-d8da91` | `06dfaac` | `ae20a2c` | Automation CI evidence |
| 47 | PR #44 update | `vibe/terminal-core-69c7a8` | `1ca4709` | `27e5b83` | WSL hardening, offline config validator, owner checklist; takes PR #44's MSVC script |
| 48 | PR #41 update | `vibe/audio-core-a34902` | `5d890e7` | `2c3a95f` | Audio research, supported-only default, output favourites and session presets (16 tests) |
| 49 | PR #42 update | `vibe/network-diagnostics-9016cf` | `3151ad7` | `756bb01` | Network research, latency/timeout graphs, per-app usage reconciliation |
| 50 | PR #47 | `claude/project-thread-nb54zv-sandbox-core` | `e6d84c5` | `e7243f0` | `apps/sandbox` (policy model, launcher trait, audit log, Job Object backend), `sandbox.yml`, sandbox docs |
| 51 | PR #41 update (eighth pass) | `vibe/audio-core-a34902` | `079c479` | `b01d888` | Audio meeting mode: capture all outputs, mute or cap every app except the call app, restore (24 tests) |
| 52 | PR #48 | `claude/project-thread-1b0zvk-ci-cost` | `9889ab6` | `d9daef2` | `rust.yml` runs only on PRs (changed crates and their path dependencies) or by hand (`crates: all` or a list); other per-app workflows lose their push triggers |

### Ninth pass

PR #39, #44 and #15 got new heads and PR #49 is new.

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 53 | PR #39 update | `vibe/automation-workers-d8da91` | `1bc0d9e` | `0bd14b4` | Shareable recipe libraries with optional Ed25519 signatures (`ed25519-dalek` 2.2.0, BSD-3-Clause, recorded in `docs/THIRD_PARTY.md`), six idea cores with fakes (48 tests) |
| 54 | PR #44 update | `vibe/terminal-core-69c7a8` | `aee10f9` | `49bf071` | Terminal startup and agent helper cores |
| 55 | PR #15 update | `claude/project-thread-1b0zvk` | `c956e56` | `b1cf863` | PR #15's own copy of the CI cost cut; vibe/main keeps its PR #48 `rust.yml` (conflict 17) |
| 56 | PR #49 | `vibe/gaming-ping-9016cf` | `041ae01` | `35bb65e` | Gaming ping monitor in `apps/network` (fake good/unstable/bad scenarios), optional `network-adapter` in Resource Engine, optional `network-trigger` in Automation |

### Eleventh pass

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 57 | PR #51 | `claude/project-thread-ln9gz0` | `f5b0d28` | `31b2d14` | `apps/workspaces` (layout engine, TOML workspaces, verified apply, Windows backend), its `rust.yml` entry (27 crates), workspaces docs. No conflicts |

### Twelfth pass (no CI: Actions minutes used up)

Checked locally only, as described in [TEST-REPORT.md](TEST-REPORT.md): tests with default and all features, clippy and compile checks for Linux and both Windows targets, `cargo deny`, `cargo audit`, Miri, AddressSanitizer, and a new cross-crate smoke test. Terminal (C++) was checked with GCC `-Werror`, CTest, and ASan+UBSan. PRs #52, #55, #56 and #58 came out of that sweep.

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 58 | PR #52 | `claude/project-thread-i4q6vq-dep-pins` | `4359087` | `ae51b62` | Automation and Sandbox use the same `serde`/`serde_json`/`sha2` pins as the rest, so they can link with Resource Engine/JARVIS (and drop 3 `serde_json` advisories) |
| 59 | PR #55 | `claude/project-thread-i4q6vq-archive-deps` | `f665ad4` | `f0e5e45` | Archive on `zip` 9.10 and `sevenz-rust2` 0.28 (8 advisories gone) |
| 60 | PR #56 | `claude/project-thread-i4q6vq-voice-json` | `5b3502e` | `20eb9a4` | `serde_json` 1.0.157 in Voice, both workers and the bridge |
| 61 | PR #53 | `claude/project-thread-2ya4zf` | `65ba6e6` | `5448a05` | `docs/terminal/ALTERNATIVES.md` |
| 62 | PR #54 | `claude/project-thread-ln9gz0` | `b9e0b72` | `4465edc` | Workspaces round 2 (43 tests) |
| 63 | PR #57 | `claude/project-thread-2ya4zf-hosts` | `0045ab6` | `73addc7` | Terminal WezTerm/Alacritty hosts and command palette (7 CTest suites) |
| 64 | PR #58 | `claude/project-thread-i4q6vq-local-checks` | `6a20379` | `d150ab0` | `scripts/local-checks.sh`, `deny.toml`, `tests/cross-crate-smoke` (28th crate in CRATES), `docs/TEST-REPORT.md` |

PRs #198 to #213 (2026-12-26): sixteen fixes and redesigns from the first day on the real PC, after Marie said "Check PRs and merge em". No conflicts. All of them were tested together on GitHub's Windows before the merge: [run 51984244537](https://github.com/heylyfe/LyfeOS/actions/runs/51984244537), every crate passed except the new song test of #205. That test needs a sound output and GitHub's machine has none, so on vibe/main it leaves out the songs on such a machine and still plays the videos. That run also showed that a video opened straight after another could fail (the two shared one window), fixed on vibe/main. Most of it is not yet tried on the real PC; each PR says what is left.

PR #180 (2026-12-24, no CI): voice control opens things while the person still talks and waits for something on the screen, after Marie said to merge everything if it is all good. No conflicts with #179 and #181 to #184 except in this file. After the merge all tests passed in desktop-agent, jarvis-host, jarvis-pill and services/voice, and JARVIS's host compiles for Windows. Still to try on Windows: `docs/desktop-agent/VOICE-CONTROL.md`, "Try it on the PC", steps 10 and 11.

PR #170 (2026-12-23, no CI): the menu that picks an engine and then a model, the DFlash2 switch and the look for newer AI engines, after Marie said to merge it. Still to try on Windows: `docs/jarvis/HOST.md`, step 9, points 6 and 7, and the menu in Settings, JARVIS, AI models, with a real engine.

PR #171 (2026-12-23, all checks passed on `f7cb99d`): the full startup list, the switch for Store apps in the background and the way to remove Edge, after Marie said to add them and merge. Still to try on Windows: `docs/setup/OWNER-TEST.md`, Part H, steps 9 to 11.

PR #169 (2026-12-23, 55 of 55 checks passed on `d3348b0`): Windows tracking off and extras removed, after Marie said to merge it. It also fixes four older Windows test failures (Session, Media, Notepad, the line endings of the ASCII pictures). Still to try on Windows: `docs/setup/OWNER-TEST.md`, Part H.

PR #168 (2026-12-23, no CI): voice control reads and plans at each pause, before the talk key is released, after Marie said to merge it. `vibe/main` had not moved since the branch, so there was nothing to combine. All tests passed in services/voice, desktop-agent, jarvis-host and jarvis-voice-bridge. Still to try on Windows: `docs/desktop-agent/VOICE-CONTROL.md`.

PR #166 (2026-12-23, no CI): Packages as an app store, after Marie said to add more from GitHub and merge it. No conflicts with #167. All tests passed in packages/app, game-library, backgrounds and design-tokens. Still to try on Windows: `docs/packages/OWNER-TEST.md`.

PR #167 (2026-12-23, no CI): changing a voice task midway, "undo that", "watch me do ..." and Claude Code or Codex asking to use the PC, after Marie said to merge it. `vibe/main` had not moved since the branch, so there was nothing to combine. All tests passed in desktop-agent, jarvis-host, jarvis, settings, settings/app and automation/macros. Still to try on Windows: `docs/desktop-agent/VOICE-CONTROL.md`.

PR #165 (2026-12-23, no CI): Game Library, after Marie said to merge it once the covers are real. All tests passed in game-library, design-tokens and Session's game check. Still to try on Windows: `docs/game-library/OWNER-TEST.md`.

PR #163 (2026-12-23, no CI): (`b37ba49`), the choice of model for voice control, the live loop and the model menu, after Marie said to merge it. No conflicts with #161. After the merge all tests passed in ai-cli, desktop-agent, jarvis-host, settings, settings/app, design-tokens, widgets and weather. Still to try on Windows, with a real account: `docs/desktop-agent/VOICE-CONTROL.md`.

PR #161 (2026-12-23, no CI): (`6ef2307`), desktop widgets, after Marie said to merge it. It conflicted with #164 in lists only (CI, roadmap, first day, third party, logos); both sides kept. After the merge all tests passed in widgets, weather and design-tokens. Still to try on Windows: `docs/widgets/OWNER-TEST.md`.

PR #164 (2026-12-23, no CI): (`c37eda3`), the new Settings, after Marie said to merge it. It contains PR #162, whose Backgrounds app is now a library behind the Wallpaper page. vibe/main had not moved, so there were no conflicts, and the PR's own local checks hold. Still to try on Windows: `docs/setup/OWNER-TEST.md`, Parts F and G.

PR #156 (2026-12-23, no CI): (`381546e`), voice control of the PC, after Marie said to merge it. It conflicted with #160 in `apps/settings` (both added settings; all 42 kept). After the merge all tests passed in settings, the Settings app, jarvis, jarvis-pill, jarvis-host, desktop-agent, services/voice and setup's command line. Still to try on Windows: `docs/desktop-agent/VOICE-CONTROL.md` (Try it on the PC) and `docs/jarvis/HOST.md`, step 9.

PR #160 (2026-12-23, no CI): (`922be86`), a pixel companion in the JARVIS pill, after Marie said to merge it. The PR's own local checks hold. Still to try on Windows: `docs/setup/OWNER-TEST.md`, Part C, step 3, and Tern's own `tern plugin test apps/tern-agents` with the eleventh pet.

Thirty-seventh pass (2026-12-23, no CI): #159 (`57ac048`), ideas from WinRust, after Marie said to merge it. vibe/main had not moved, so there were no conflicts, and the PR's own local checks hold. Still to try on Windows: a trial (`docs/setup/OWNER-TEST.md`, Part E), and the app sizes of a real pack build.

Thirty-sixth pass (2026-12-23, no CI): #158 (`16a6c12`), after Marie said to merge it. vibe/main had not moved, so there were no conflicts, and the PR's own local checks hold. Still to try on Windows: `docs/notepad/OWNER-TEST.md`, test 14, step 5.

Thirty-fifth pass (2026-12-23, no CI): #157 (`cc9a9b9`), stage 2 of the OS plan, after Marie said to merge it. vibe/main had not moved, so there were no conflicts and no code changes, and the PR's own local checks hold. #156 is not in it. Still to try on Windows: updating apps that are open (`docs/setup/OWNER-TEST.md`, Part D).

Thirty-fourth pass (2026-12-23, no CI): #155 (`09a96b4`), after Marie said to merge it. Its author had already merged the thirty-third pass, so there were no conflicts and no code changes. Checked locally: the tests of all changed apps, and that the ten windowed apps it reaches link for `x86_64-pc-windows-gnu`. Still to try on Windows: a real game, anti-cheat and borderless mode (`docs/session/OWNER-TEST.md`, steps 10 to 16).

Thirty-third pass (2026-12-23, no CI): #154 (`bad5065`), after Marie said to merge it. No conflicts with #152, and no code changes were needed. Only the wiki's decision 0009 now says that it is merged.

Used in Wine with the real programs: Helper and Launcher came back after being killed; an open Weather window took a new theme, both from the settings file through Session and from Control Centre with Session stopped; both apps connected again after Session was stopped and started. Still to try on Windows: lock, sleep, sign-out, a second user on the same PC, memory and idle CPU, and a game with anti-cheat (`docs/session/OWNER-TEST.md`). Good to know: an app ended in Task Manager looks like a crash, so Session starts it again. Use the app's own Exit.

Thirty-second pass (2026-12-23, no CI): #152 (`5352a78`), after Marie said to merge it. Its author had already merged the thirty-first pass, so there were no conflicts. Direct fixes:

- `apps/calculator`: two Calculators with the sums page open would have saved over each other's sums. The second one now brings the open page forward.
- `apps/media`: song words in UTF-16 or with older Windows punctuation are read like subtitles are.
- `apps/clipboard`: "Copied the changed text" was replaced at once by another message, so it could not be read.

Used in Wine: the sums page, Change text, the flashcards, and the first pages of Mail and Control Centre. Still to try on Windows: the brightness slider with a real monitor, copying a table (Ctrl+Alt+T, Shift on release), song words, W and the sleep timer with real playback, and New senders in Mail with a real mailbox.

Thirty-first pass (2026-12-23, no CI): #153 (`9e186cd`). No conflicts. Direct fixes:

- `apps/notepad`: when the list of open tabs could not be read at all, for example while a virus scanner held it, Notepad started empty, and the first new tab could overwrite the unsaved text of an old one. It now reopens the unsaved texts, as it does for a damaged list.
- `apps/launcher`: `1,000*2` answered `2.000`. A comma before exactly three digits can mean two things, so there is no answer now. `3,5+2` still gives 5.5.
- `apps/clipboard`: started from the Start menu it was an empty black window until Ctrl+Alt+V. It now opens at once and closing it still keeps the hotkey. The window is also taller (700 by 640), because the history had room for less than one row.

Used in Wine: Archive with a `.gz`, Calculator, Clipboard (a real paste into Notepad, the hotkey), Notepad (Find, and a start after a crash with a torn list of tabs), Network, Control Centre, Media and Sketch. Calendar opens there but can't start, because Wine has no Windows notifications, so its Delete button was only tested in code. Choices of #153 to know about: Clipboard keeps pictures of up to 16 megapixels as PNG, which an older build can't read back; music plays on when Media is minimised; deleted calendar events go to `.trash`.

Thirtieth pass (2026-12-23, no CI): #148 (`b43b287`), #138 (`fe71818`), #151 (`f398cef`) and #150 (`ff27978`). One conflict, the app list in `scripts/build-pack.ps1` (Weather and Workspaces; both kept). Lock files refreshed for `apps/daily-core`, `apps/notes`, `apps/screenshot` and `apps/vault-mcp`, which were out of date since the merges by other threads. Direct fixes:

- `apps/workspaces/app`: reopening a chat runs `cmd` in the project's folder, and `cmd` looks there first for `claude` or `codex`. A downloaded project could have put its own program under that name. `NoDefaultCurrentDirectoryInExePath` now switches that off.
- `apps/notepad`: the board's text box took the theme of all apps instead of Notepad's own, so it was a black box in a light Notepad on a dark PC.
- `apps/mail`: the first page no longer says that Outlook and Hotmail work while they are off.
- `apps/tern-agents`: the README installs from `vibe/main`.

Used in Wine: a setup with one app that starts and one that is gone, a "needs you" card from the hook, Review with a real changed folder (through a stand-in for Git for Windows), the Notepad board, and Mail with stand-in servers (a refused address, a sent letter, a reply). Still open: Review's four safety tests print `NOT PROVEN` where Git itself refuses the planted programs, as it does in the container. Run `CI=1 cargo test` in `apps/review` once on a normal PC.

After the twenty-ninth pass (2026-12-22, no CI): #132 (Browser setup) went in from its own thread, on top of #133. One conflict, two new icons in `crates/design-tokens/src/ui/components.rs`; both kept. Local checks on `apps/browser-setup`: 4 tests, fmt, clippy, deny, audit and a linked `x86_64-pc-windows-gnu` build.

Twenty-ninth pass (2026-12-22, no CI): #133 (`735a633`). No conflicts. #132 (Browser setup) is merged by its own thread. Direct fixes in `apps/mail`:

- After a pause in which more than 50 letters came, the ones between the new page and the old ones were never shown. The older pages are now asked again when the two do not meet.
- An old letter moved back into the inbox made "Show older mail" repeat the same page. Pages now follow the order of arrival, not the date.
- Letters with a photo between the words (iPhone) lost the words after it, and the photo could not be saved. Small pictures that the text itself shows, such as logos, no longer count as files.
- The warning for links that name another website missed links that are partly bold, and full addresses inside a sentence.
- A quote mark in a link is now sent to Windows as `%22`, so that it cannot end the quotes around the address.
- "Saved in Downloads" stays readable when the mouse moves over the letter. `Tom & Jerry &amp; co` reads correctly. Letters of the same second show newest first.

Tried in Wine with a fake mail server and the encryption taken out of a throwaway copy, so the encrypted connection itself was not tried in this pass.

Twenty-eighth pass (2026-12-22, no CI): #128 (`3f97cc8`), #131 (`ec80de4`), #130 (`2b909e0`) and #129 (`70e73a7`), in that order. The only conflict was in `apps/preview/src/ui/mod.rs`, where #127 and #129 added tests at the same place; both are kept. Direct fixes:

- **Preview:** PDFs saved from Chrome came out as "The of / fice af / firms", so find missed common words. Text is now joined by its position on the page, missing spaces are restored, the page on screen gets its text first, and running out of time shortens the text instead of failing the preview.
- **Screenshot:** #128 had removed the one-capture mode that #125 added, so Print Screen through Helper would have failed. Restored. Pinned captures now fill their window.
- **Network:** no console behind the window, and the cable is checked before Wi-Fi when both are connected.
- **Shared UI:** Calculator, Calendar, Clock, Notes and Network had no window title; long text in boxes was cut off; line breaks written as LF would run together in Windows edit boxes.
- **Calendar:** the days stayed empty until the next full minute after opening.
- **Dictation:** the new Clipboard and Screenshot hotkeys are reserved. The README no longer says that unknown fields are refused: UI Automation reports "not a password" by default.
- Nine `Cargo.lock` files left stale by #127 were refreshed without version changes; `build-pack.ps1` uses `--locked` and would have stopped.

Local checks: 42 changed or dependent crates, only the known failures. Preview 77 default and 102 UI tests, Screenshot 65, Network 70, Dictation 15. The 21 packed apps, Setup, its launcher and Dictation link for `x86_64-pc-windows-gnu`. Tried in Wine: the colour picker, pin, step markers, Screenshot with Helper open, and the Network, Notes, Clock, Calculator and Calendar windows. Nothing ran on Windows. **Known problem, not fixed:** Preview is expected to refuse every file on a normal Windows account, see `docs/preview/WINDOWS_SANDBOX.md`. #129's later head `0b4f121` only merges `vibe/main` and changed no files here. #76 stays out, and #132 (Browser setup) arrived after the checks and has not been reviewed.

Twenty-seventh pass (2026-12-21, no CI): #125 (`38ece24`) merged without conflicts; it contains #124. New crates `apps/helper` and `apps/control-centre` (52 in rust.yml). Checked in the code: `helper.record_clipboard` defaults to off, falls back to off when settings cannot be read, is read again before every recorded copy, and is only turned on after a Yes/No question that defaults to No; Helper never reads the clipboard itself. Notepad asks before replacing a file another program changed and keeps unsaved text on close. Two direct fixes: Clipboard now also honours a zero in `CanIncludeInClipboardHistory` (documented by Microsoft next to `ExcludeClipboardContentFromMonitorProcessing`, the only marker it honoured before), because recording can now run in the background; and rustfmt in Network. Local checks: 34 changed or dependent crates, only the known failures. Notepad 181 tests, daily-core 74, Clipboard 58, Helper 3, Control Centre 3, Settings 39, Setup 39. The 15 packed apps, Setup and its launcher link for `x86_64-pc-windows-gnu`. Nothing ran on Windows. Only #76 stays out.

Twenty-sixth pass (2026-12-21, no CI): #124 whole-system check (`736ce12`), approved by Marie, merged without conflicts. The shared settings file now keeps keys that belong to other apps and is reloaded before every save; Notes' quick capture moved to Ctrl+Alt+M (Screenshot keeps Ctrl+Alt+N); Notepad imports its drag-and-drop functions from shell32, so it links; the windowed apps have Setup component files; Setup registers the notification id; `scripts/build-pack.ps1` and `docs/FIRST-DAY.md` are new. Local checks: the 26 crates that changed or depend on a changed one, only the known failures (JARVIS fmt, and the MSVC checks of Desktop Agent and JARVIS host that stop at `ring`). Settings 39 tests, Setup 38, Recovery 50, JARVIS host 39, Clipboard 57. New this pass: a real link for Windows (`cargo build --target x86_64-pc-windows-gnu`, debug) of the 13 packed apps, Setup and its launcher. All link; Explorer needed a hand-made import library because mingw-w64 has no `uiautomationcore` (the Windows SDK does). `cargo check` never links, so repeat this when a PR adds Windows imports. Nothing ran on Windows. Only #76 of the PRs up to #124 stays out.

Twenty-fifth pass (2026-12-21, no CI): eight draft PRs merged. #116 JARVIS vault memory and morning brief (`500bc49`), #117 Echo acting indicator (`102f10a`), #118 Media library, quick edit and subtitles (`8429b6e`), #119 Daily follow-ups (`6d9876d`) and #122 shared UI kit (`748b1cd`) merged without conflicts. Then the overlapping Echo PRs, in the order the security review asked for: #123 (`9398aa7`), #121 streaming planner (`586a73b`), #120 instant commands, macros and history (`00ecf8e`). Their first heads (`3cb93ef`, `d12e207`) conflicted with #117, #123 and each other; the security thread resolved that on the PR branches, so all three merged cleanly here. How they fit together: the session first asks the planner for a `local_directive` (instant command or macro replay, no model); only model replies stream. Every line, local or streamed, goes through `drive_queue` and its per-task gate, and a refusal wins over a macro's own confirm. Mistral's streaming path hides on-screen text like the normal one.

Direct fixes on vibe/main: lock files refreshed for JARVIS's and `design-tokens`' new dependencies, and one lint each in Media (`div_ceil`) and `design-tokens` (`motion.rs`). Local checks: Desktop Agent 84 tests (session and security tests 60 of 60 runs each), JARVIS 168, JARVIS host 39, Vault MCP 25, Notepad 177, Media 43, daily-core 68, design-tokens 39, cross-crate smoke 1. Every crate that changed or depends on a changed one was checked; only the known failures remain. Nothing ran on Windows. Only #76 stays out (superseded by #78).

Twenty-fourth pass (2026-12-21, no CI): #114 Desktop Agent phases 4 and 5 (`ea72c49`) merged without conflicts. Checked in the code: `send_screenshots` defaults to `false`; with a vision endpoint configured, the primary planner stays text-only unless `primary_send_screenshots` is also set; the vision URL must pass the same loopback-only check as the local planner. The voice path always sends `mode: "guide"` to the existing control port, and the host's `desktop_agent` tool needs Core confirmation. That tool used `ActionClass::Launch`, which Core stops confirming once Full Access is on (latent: the host does not wire Full Access yet), so my PR #115 switches it to #113's always-confirm `ActionClass::Echo`, with a unit test. Local checks: Desktop Agent 39, JARVIS host 38, pill 23, JARVIS 156; clippy, fmt (except JARVIS's known diffs), GNU, deny and audit pass. New limits: jarvis-host now links `desktop-agent` and so `ureq`/rustls/`ring`, so its MSVC check can't run here either (follow-up idea: put Desktop Agent's HTTP planners behind a feature so the host only gets the control client); `jarvis-host/tests/desktop_risky.rs` fails about 1 run in 20 at `brain.join()` with `"peer gone"` after all its safety assertions (in-memory session treats a client drop at shutdown as an error). Only #76 stays out.

Twenty-third pass (2026-12-21, no CI): #112 Daily split (`63887fb`) and #113 JARVIS to Echo handoff (`c602b12`) merged without conflicts. #112 moves `apps/daily` to the headless `apps/daily-core` and adds four Win32 apps (`apps/calculator`, `apps/clock`, `apps/notes`, `apps/calendar`); the old combined Daily window is removed and data paths are unchanged. rust.yml lists all 50 crates and launcher.yml stays PR-only. #113's `screen_task` and `start_echo` tools use a new `ActionClass::Echo` that always needs confirmation, even in Full Access; the handoff always sends `mode: "guide"`, a not-running Echo produces a separate confirmed start offer with no automatic retry, and nothing in JARVIS can enable Drive. Local checks: daily-core 52 tests, Launcher 20 (quick actions included), Setup 37, design-tokens 30, the four new apps 1 CLI test each, all nine checks green except design-tokens' known lints; JARVIS 156, JARVIS host 29, voice bridge 13, pill 22, cross-crate smoke 1, all green except JARVIS's known fmt diffs (same 24 files as before). Only #76 stays out.

Twenty-second pass (2026-12-21, no CI): #111 Desktop Agent phase 3 (`12b99bf`) merged without conflicts. It adds the Settings key `echo.drive_enabled` (boolean, default `false`; a missing value reads as `false`), and Drive starts only when that setting is on **and** the session asks with explicit consent. Guide never posts input, and confirmations are never auto-approved (Echo's timeout denies). Local checks: Desktop Agent 28 tests, Settings 37 (registry count updated by the PR), Workspaces 61, Echo gate 44, all with clippy, fmt, GNU check, deny and audit passing; Desktop Agent's MSVC check still can't run here (`ring` needs the Windows SDK). Every crate that depends on Settings still passes its tests (Updater 48, Notepad 176, Screenshot 59, JARVIS host 29, Notifications 23, Sketch 59, JARVIS pill 22, Vault MCP 21, Recovery 50, Setup 36, Launcher 20, Daily 46, cross-crate smoke 1). Only #76 stays out.

Twenty-first pass (2026-12-21, no CI): thirteen draft PRs merged, in two pushes (`25c240e` and `3180f22` went out early because other work was waiting on #106 and #108). #98 Vault MCP (new crate `apps/vault-mcp`), #99 Screenshot annotation and vault export, #100 JARVIS read-only vault search, #101 Workspaces Echo step, #102 Preview highlighting and Open in handoffs, #103 Sketch (new crate `apps/sketch`), #104 JARVIS host app and note commands, #105 Desktop Agent (new crates `apps/desktop-agent` and vendored `third_party/echo-gate`, both added to rust.yml CRATES on vibe/main, now 46 crates), #106 and #108 shared UI look (latest head with the ribbon that never covers text), #109 Media and Clipboard on the shared theme. Conflicts: #99 vs #98 in Settings (re-export union; provider count 27 = #98's three plus #99's one) and #105 vs #101 in THIRD_PARTY.md (both Echo sections kept). Fixes found by the sweep: Sketch pinned `zip` 9.0.0 with RUSTSEC-2026-0548, fixed by my PR #107 (zip 9.10.0, SBOM/NOTICES/THIRD_PARTY updated); Desktop Agent's git dependencies failed `cargo deny` and 11 Echo gate tests needed an out-of-Git fixture, fixed by my PR #110. Not checkable here: Desktop Agent's MSVC build (`ring` needs the Windows SDK). Known and left: Echo gate fmt (vendored code), Clipboard's licence validator vs undeclared `design-tokens` licence (parked). Everything else: no new failures. The Voice chat's `vibe/jarvis-host-ab58a0` branch still has only the superseded `7fda918`; its new work is #104. Only #76 stays out (superseded by #78).

Twentieth pass (2026-12-21, no CI): four follow-up draft PRs merged: #94 Media playlist, resume, slideshow and media keys (`b81d09d`), #97 Notepad settings, recent files and command palette (`6021905`), #95 Launcher quick actions and JARVIS confirmations (`6e83412`) and #96 Daily calendar, reminders, ICS and Launcher today results (`ab93354`). #94, #97 and #95 merged cleanly. #96 conflicted with #95 in 12 Launcher files (both branched from the nineteenth-pass Launcher); resolved by keeping both sides: twelve item kinds and icons, `actions`/`pending_jarvis` plus `today` fields and builders, Windows startup wiring both the action backend and the Daily today provider, docs and THIRD_PARTY text combined, #96's fuller SBOM plus a `jarvis-core` row, Cargo.lock refreshed with `cargo update -w` (additions only). Two follow-on fixes in the merge: `daily` stays a normal dependency because #95's quick actions use it, so `daily-adapter` now gates only the today results; and `lib.rs` imports `::daily::clock` because #96's local `daily` module shadowed the crate (E0432). #95 had also dropped the H1 heading of four Launcher docs; restored. Separately, #97 gave Notepad a `settings` dependency, so `apps/daily/Cargo.lock` (Daily depends on Notepad by path) needed a one-line refresh, committed on vibe/main. #94 and #95's head commits lack `[skip ci]`; GitHub does not start runs while billing is blocked. Full local sweep: no new failures. All nine checks pass for Launcher 20 tests (also with `--no-default-features`: 19), Daily 46, Media 30, Notepad 175. Every `Cargo.toml` is in CRATES (42 crates). Only #76 stays out (superseded by #78).

Nineteenth pass (2026-12-21, no CI): four new draft PRs merged without conflicts: #90 Notepad follow-ups (`09e960c`), #91 Daily (`b950802`, new crate `apps/daily`), #92 Launcher (`be9dade`, new crate `apps/launcher`, plus a PR-only `launcher.yml` workflow) and #93 Media (`2c888fe`, new crate `apps/media`). rust.yml, ROADMAP.md and THIRD_PARTY.md auto-merged; every `Cargo.toml` is in CRATES (42 Rust crates). #92 and #93's head commits lack `[skip ci]`, so opening them queued CI runs; GitHub does not start runs while billing is blocked. Full local sweep: no new failures. New crates pass all nine checks: Daily 32 tests, Launcher 10, Media 22; Notepad 164, Clipboard 57.

Eighteenth pass (2026-12-21, no CI): Marie's chats updated their PRs. A scan of every open PR and every remote branch found three with new commits: #88 (JARVIS host follow-ups, `8653578`, now including the Windows format-string fix), #84 (Full Access, rebased onto vibe/main with #81, `b95dc96`) and the new #89 (Screenshot history and OCR, `ae2c345`). All three merged without conflicts (#89 auto-merged ROADMAP.md). The other chats' follow-ups had no new commits on any branch. Branch `vibe/jarvis-host-ab58a0` at `7fda918` is an older copy of #88's first commit and was not merged. Full local sweep: no new failures. JARVIS 138 tests, JARVIS host 23, pill 22, Settings 37, Screenshot 53, and every other crate as before.

Seventeenth pass (2026-12-21, no CI): merged PR #81 (`5ca1609`), #83 (`fb9030d`), #82 (`03471c9`) and #85 (`468dcce`). #81, #83 and #82 merged cleanly (rust.yml auto-merged). #85 (Screenshot) conflicted with PR #80's JARVIS pill settings in six places (rust.yml CRATES, Settings `providers/mod.rs`, `lib.rs` re-exports, README, SPEC and the registry count); every one kept both sides. Every `Cargo.toml` is in CRATES and every CRATES entry exists (40 Rust crates).
The full local sweep found three problems, all fixed: (1) both Settings registry-count tests needed 22 (12 base + 3 pill + 7 Screenshot), fixed in `d50d55e`; (2) the JARVIS host lock lacked `screenshot-config`, which Settings now pulls in, fixed in `d50d55e` (lock addition only); (3) the JARVIS host did not build for Windows (wrong import path for `WindowsSensorSource`) and failed clippy and fmt, because its author had no Windows target, rustfmt or clippy. Fixed in draft PR #87 (`51982c3`), merged as `d949d57`. After that, every crate has the same results as before, except the new ones: Notepad 150 tests, Screenshot 42, screenshot-config 7, JARVIS host 13, all nine checks ok; JARVIS Core 124 and Settings 33 tests. Results: [TEST-REPORT.md](TEST-REPORT.md).

Later in the seventeenth pass, six more open draft PRs were found that had not been merged. Five went in: #72 (`81c93e9`, clean), #74 (`c10006e`; one conflict in `docs/jarvis/VERIFICATION.md`: kept #81's header and added #74's language and memory section under it), #75 (`477c4d7`, clean), #86 (`0ae5679`, clean) and #73 (`c3dfcc8`, clean). #84 (Full Access) was not merged: see its row. A second full sweep found one break: #74's new real-inference memory test called `remember()` the old way, and #81 now requires a confirm step, so the JARVIS test target did not compile. Fixed on vibe/main in `51787f6` (the test confirms the pending write first). After that, every crate has the same results as before: JARVIS 124 tests, Clipboard 56, Notepad 150, Preview 70 (84 with UI), Settings 35, Updater 48, Network 52, Setup 35.

Sixteenth pass (2026-12-21, no CI): PR #23 Preview `fc7d338` went in. Its own Windows CI run [50662131386](https://github.com/heylyfe/LyfeOS/actions/runs/50662131386) (started before the minutes ran out) passed: self-test 1/1, worker-only 66/66, UI 77/77, 0 ignored. Because vibe/main had reverted the earlier Preview merge (`78d4b08`), that revert was reverted first (`de35b62`), then `fc7d338` merged as `5741c1a`. One conflict, in `docs/THIRD_PARTY.md`: took PR #23's new Preview line and kept every vibe/main section. `apps/preview` now matches PR #23 exactly. Its new workflow `preview-windows.yml` runs only on pull requests and by hand, so pushes start nothing. Local checks found 15 dependency vulnerabilities still in Preview (`zip` 2.2.0, `tar` 0.4.43, `serde_json` 1.0.132, `quick-xml` 0.37.5, `sevenz-rust` 0.6.1) and one new clippy lint, so I fixed them in draft PR #70 (`4134e94`, merged as `118c5ef`). Preview now passes all nine checks: 70 tests (81 with the UI feature). PR #50 (Updater delta updates) was already in from the fifteenth pass. The new dependency set has not run on Windows. During this pass the local build cache filled the disk and was cleared. Then PR #71 (Setup round: ASCII rose welcome, update-everything screen, the pack as update media; `05157a0`) merged without conflicts as `7cd94c6`: Setup 34 tests, setup command 6, launcher 3, pack builder 1, all nine checks ok. Network history arrived twice, as PR #76 and PR #78; only #78 went in (see the #76 row). PR #78 `883f6b1` merged as `d9b5b43` and PR #77 `1b295fa` as `337a9e7`, both without conflicts and with no lock changes needed. Local checks: Network 49 tests, and every crate that reaches Network by path still passes all nine checks; Terminal 10/10 CTest suites (GCC strict and ASan+UBSan). PR #78's head has no `[skip ci]`, so opening it queued CI runs, but GitHub refused to start them for billing, so no minutes were used. Then PR #79 (JARVIS wake pill, `apps/jarvis-pill`, `457ec23`) merged without conflicts as `f5b42c9`; it is the 35th crate in CRATES and passes all nine checks with 12 tests (Windows overlay compile-checked only). PR #80 (`527c791`) then merged without conflicts as `ec21b83`. Its author had no rustfmt or clippy, so both ran here: clippy (Linux and MSVC) is clean for the pill, and `cargo fmt` found formatting differences in three pill files, fixed on vibe/main only in `3650a4d` (formatting only). Voice's clippy and fmt results are unchanged from before (the same 20 older lints and formatting differences; none in PR #80's new lines). Local tests: Voice 76 (77 with all features), Settings 29, pill 20, Notifications 19, Voice bridge 13, Recovery 50, Updater 37, the four Setup crates, the smoke test and Automation all pass. Then branch `vibe/polish-clipboard-archive-64f74d` (`f403dd0`; no PR, to avoid billed CI) merged without conflicts as `558f808`: Clipboard 46 tests and all nine checks ok; Archive 48 tests, MSVC/GNU check, deny and audit ok. Archive's clippy still stops on the same older lint (`src/path.rs:93`, `unnecessary_to_owned`), and its fmt check still fails as before; `error.rs` now shows a few more differences only because the new multi-line error variant changes how rustfmt wants the existing one-line variants laid out. Nothing was reformatted.

Fifteenth pass (no CI): merged PR #50 `8c2fbd0` (`a388b6b`), PR #63 `fd1c2d6` (`331d1be`), PR #64 `3621363` (`fee02ec`) and PR #65 `1862279` (`aa4de5c`), all without conflicts; `crates/syntax-highlight` is the 30th crate in CRATES. The full local sweep found that Recovery no longer built with `--locked`: PR #50 gave `updater-core` path dependencies on Resource Engine and Network, and Recovery reaches `updater-core` by path. Fixed on vibe/main only in `7bacc96` (lock additions only). Results: [TEST-REPORT.md](TEST-REPORT.md). A check of every branch and commit message found no Setup work before PR #66.

Later in the fifteenth pass (Marie: merge what passes local checks): PR #66 Setup `79012a5` (`36dd23b`) and PR #67 Sandbox audit log `69aeb66` (`bef1587`) merged without conflicts. Setup is the 31st crate in CRATES. Setup's lock was stale for the same reason as Recovery's (it reaches `updater-core` by path): fixed on vibe/main only in `e323964` (lock additions only). PR #9 `bcb93fc` (docs only) merged as `adb6c61` with one conflict in `ROADMAP.md`: PR #17 had rewritten the roadmap after #9 was written, so the PR #17 roadmap was kept whole and #9's two new sections (desktop workflows review #8, FlowOS research) were added before the V1 priorities; #9's one-line gates/benchmarks summary was dropped because the existing sections already cover it. Local sweep after these merges: Setup 15 tests and Sandbox 47 tests, all nine checks ok; every other result unchanged. PR #66 then moved to `f0764c1` (stable per-app `launch.exe` so shortcuts survive updates; `apps/setup/launcher` is the 32nd crate in CRATES): merged without conflicts as `b232b6e`, then a one-line Setup lock fix (`bdf15c1`). Then the Setup bug-hunt commit `3b02184` (never adopt foreign app folders, seal torn journals, re-check plans before applying) merged without conflicts as `fe3c03b`; no lock change needed. The Setup thread then moved that commit into its own draft PR #68 (`0063c04`, the same patch rebased onto vibe/main); merging it changed no code and only records the PR. Setup 22 tests and launcher 3 tests, all nine checks ok. On 2026-12-21, PR #69 `3f3e452` (keep people's files, cancel, checker and cleanup, `setup.exe` with no admin prompt, pack builder, `docs/setup/PACK.md`, plus its own bug hunt) merged without conflicts as `2212641`. `apps/setup/cli` and `apps/setup/pack` are the 33rd and 34th crates in CRATES. No lock fix needed. Local checks: Setup 31 tests, launcher 3, setup command 3, pack builder 1, all nine checks ok; no secrets in the diff (the pack's signing key is generated on the build machine and never committed; `setup.exe` takes only the public key at build time). Still out: PR #23 Preview (see its row).

Fourteenth pass: PR #62 (Terminal round 3, `ffd41e7`, on top of #57) merged with no conflicts; Terminal builds with GCC `-Wall -Wextra -Werror` and passes all 8 CTest suites, also under ASan+UBSan. PR #60 (notifications core, `apps/notifications`, 17 tests) merged with one conflict in `rust.yml`'s CRATES list (kept both the smoke test and Notifications; 29 crates). Local checks: tests, clippy for Linux and MSVC, MSVC/GNU check, deny and audit pass; `cargo fmt --check` reported one import-order difference in `tests/notifier.rs`, fixed by PR #61 (`8003d38`, merged right after; Notifications is now fmt-clean).

Thirteenth pass: Workspaces round 3 `08a1350` (57 tests) merged as `253de51`, no conflicts. The Workspaces chat then moved round 3 into its own PR #59 (`6bd36ac`, the same commit rebased onto vibe/main, identical Workspaces files); merging it changed no files and only records the PR. All nine local checks pass for Workspaces (tests, clippy on Linux and MSVC, fmt, MSVC/GNU check, deny, audit).

No conflicts. On the merged tree, every crate passes `cargo test` (Linux) and the MSVC check, except the expected ones: Storage, Search and Explorer build only on Windows; Voice's optional wake-word feature and vibe/main's old Preview still carry advisories with no fix on vibe/main (see TEST-REPORT notes 4 and 5).

The vibe/main-only Recovery fix (`717a42c`) is kept. The vibe/main-only Terminal script change (`31445b9`) was dropped in `27e5b83`: PR #44 now fixes the same problem itself (UTF-8, `windows-2022` runner with Visual Studio 2022), so `apps/terminal` matches PR #44 exactly. PR #46 is based on PR #13's head `409a001`, which vibe/main already had. Preview's newest head was tested on a side branch (`claude/project-thread-i4q6vq`, Preview job only) before merging, and failed, so vibe/main was not touched.

In the first pass, PR #25, Clipboard and Preview were requested after the first merges were done, so they were merged on top instead of rewriting history. They touch only their own folders (plus one line in `docs/THIRD_PARTY.md`), so the order makes no difference to the result.

The JARVIS Core merged is PR #13 head **`409a001`**. If the Core chat pushes its language fix after that, merge `vibe/jarvis-7c32a2` into `vibe/main` again (and then `claude/project-thread-mfo6so` if PR #16 is refreshed).

## Merge conflicts and how they were resolved

1. **`docs/DESIGN.md`** (feature/storage-search-live vs PR #18). Main said "Proposed palette cobalt, sky, paper, lilac, ink ... Three Explorer concepts before approval"; the branch replaced that with the owner-approved Explorer palette (2026-12-19) and approved layout. Kept the branch text, since the palette was approved after the proposal, and kept PR #18's link to the tokens package at the top.
2. **`ROADMAP.md`** (PR #13 vs PR #17). PR #13 said JARVIS was an isolated Core prototype pending the gate; PR #17 says JARVIS is active by owner decision (2026-12-20). Kept PR #17's newer wording and added PR #13's pointers to `apps/jarvis` and `docs/jarvis/`.
3. **`docs/THIRD_PARTY.md`** (PR #13 vs PR #19). Both added a section. Kept both (Archive, then JARVIS).
4. **`docs/THIRD_PARTY.md`** (PR #23 vs the above). Kept all sections and added Preview's "App audits" entry after them.
5. **`.gitignore`** (PR #14, then PR #16). Each added `!…/src/bin/` exceptions so `bin/` does not hide Rust binary sources. Kept every exception (JARVIS, Voice, bridge) next to the `bin/` rule and dropped a duplicate `target/` line.
6. **`.github/workflows/rust.yml`** (PR #15 update `e99ac05`). Kept the `vibe/main` version described below, which already covers the bridge and Packages crates.

7. **PR #28 vs PR #25** (9 add/add conflicts in `apps/packages`). PR #28 carries cherry-picked copies of PR #25's three commits plus one new commit (`7601f26`). PR #28's parent tree is identical to PR #25's head `f8967d5`, so the resolution takes `apps/packages` from `7601f26`: PR #25's code once, plus the update-check commit. `docs/packages/SPEC.md` from PR #21 is kept.
8. **`docs/THIRD_PARTY.md`** (PR #29). Kept every section and added the Resource Engine CI actions review after them.

9. **`docs/THIRD_PARTY.md`** (PR #31). Git interleaved PR #29's and PR #31's CI-action tables. Kept PR #29's sections whole and added PR #31's bench provenance and bench CI sections after them.
10. **Duplicate resource-engine core** (PR #31). PR #31 was branched from `main`, where PR #29 is not merged, so it carried an exact copy of `apps/resource-engine` (commit `397c18b`) under `apps/resource-engine-bench/vendor/resource-engine`. `diff -r` showed the copy identical to PR #29's crate. Decision: keep PR #29's crate as the single copy. Commit `e808be3` deletes the vendored folder, points the bench at `resource-engine = { path = "../resource-engine" }` (`Cargo.lock` unchanged), updates the bench's own workflow, README, fixture notes, `VENDORED-CORE.md` and `docs/THIRD_PARTY.md` to match, and adds the bench to the `rust.yml` matrix.

11. **PR #38 vs PR #33 and PR #18** (8 add/add conflicts in `apps/settings` and `docs/settings/SPEC.md`, plus `docs/DESIGN.md`). PR #38 was branched from `main` and carries cherry-picked snapshots of the Settings core (`a12ffea`, same patch as PR #33's `93e5265`) and the design tokens (`cb9efde`, same patch as PR #18's `af1105c`). Its parent tree matches vibe/main exactly for `apps/settings`, `crates/design-tokens` and `docs/settings`. Decision: keep the vibe/main copies and apply only PR #38's own commit `87b87a8` on top, recorded as a normal merge commit (`858e9c5`, parents vibe/main and `87b87a8`).
12. **`crates/clipboard-config`** (PR #38). This is a new crate, not a copy of the Clipboard app: it extracts `HistoryConfig` and the hotkey setting from PR #22 at `17ce9ff`, so Settings can read Clipboard policy without depending on the Clipboard UI. `apps/clipboard` still has its own `HistoryConfig`, so that policy is defined twice for now. Decision: keep vibe/main's Clipboard code identical to PR #22, so later PR #22 updates merge cleanly. The follow-up belongs in PR #22: make `apps/clipboard` use `clipboard-config` and delete its own copy.

13. **PR #39 vs PR #34** (Automation core). PR #39 carries a cherry-picked copy of the Automation core (`3c37182`, same patch as PR #34's `4fcadc1`); its parent tree matches vibe/main exactly. Kept the vibe/main copy and applied only `a54b718` (merge commit `0931f3e`). `docs/THIRD_PARTY.md`: kept every section and appended the Automation dependency review.
14. **PR #40 `docs/ARCHITECTURE.md`**: kept both the Sandbox design link and the JARVIS Core prototype section. **PR #43 `rust.yml`**: kept every matrix entry from both sides and added Audio and Network. **PR #43 build fix** (`717a42c`): PR #43 was written before PR #38 changed Settings, so on vibe/main its `Cargo.lock` was stale and `SettingValue::StringList` was not handled. Added `Value::TextList` to Recovery's value model, mapped it both ways with a round-trip test, and refreshed `apps/recovery/Cargo.lock` (adds only the `clipboard-config` and `design-tokens` path crates). Recovery tests pass with default and no features.

15. **PR #44 MSVC check** (`31445b9`). PR #44's own CI failed before compiling anything: `msvc-compile-check.bat` hard-codes the `Visual Studio 17 2022` CMake generator, and the `windows-latest` runner no longer has Visual Studio 2022 ("could not find any instance of Visual Studio"). Its Linux job passed. It was merged and fixed on vibe/main in two steps. `31445b9` drops `-G` so CMake picks the newest Visual Studio on the runner (Visual Studio 18 2026). That exposed a real build error: the tests use UTF-8 string literals, and MSVC on the runner's code page 1252 turned warning C4566 into an error under `/WX`. `16ac8b0` adds `/utf-8` to every MSVC target in `apps/terminal/CMakeLists.txt`, since the core treats all strings as UTF-8. PR #44 later fixed both itself (seventh pass), and vibe/main now uses PR #44's version. Terminal is C++, so it is not in the Rust matrix; its own `terminal.yml` (Linux CMake tests and the MSVC job) runs on vibe/main pushes that touch `apps/terminal`. 

16. **`docs/jarvis/ARCHITECTURE.md`** (PR #46 vs PR #35). PR #46 rewrote the telemetry paragraph; PR #35 had added that GPU Auto mode is refused because the provider does not yet consume worker-hosted VRAM telemetry from the DXGI exporter. Kept PR #46's new prompt-cache and telemetry text with PR #35's GPU Auto sentence.

17. **PR #15 update `rust.yml`** (ninth pass). Kept vibe/main's PR #48 workflow.
18. **PR #49** (ninth pass). `automation.yml` and `resource-engine.yml`: PR #49 put back `push:` triggers; kept vibe/main's pull-request-only triggers (PR #48 cost rule) and added PR #49's new `apps/network/**` and `docs/network/**` paths. `apps/automation/Cargo.lock`: took vibe/main's lock (with `ed25519-dalek` from PR #39) and let Cargo add PR #49's entries; the diff only adds `network-diagnostics` and the `windows` 0.58 crates. `docs/automation/DESIGN.md`: kept PR #39's 48-test paragraph and added PR #49's three fake-backed `network-trigger` tests.

## CI minutes

**Windows CI is paused (2026-12-20, 18:27 UTC).** Marie's GitHub Actions allowance reached 100%. Until she says otherwise, no CI run is started on vibe/main or on the side branch, by hand or otherwise. Later passes are checked locally only: `cargo test --locked`, `cargo clippy --all-targets`, and `cargo check --target x86_64-pc-windows-msvc` where the crate allows it. That is a compile check, not a Windows test result. Each later pass's table says which checks ran. Preview (PR #23) can't be merged while CI is paused, because its failures only show up on Windows.

Marie's GitHub Actions allowance reached 90% on 2026-12-20. From the eighth pass on, vibe/main gets one full CI run per pass, after the last merge; documentation-only commits use `[skip ci]`, and heads that have not changed are not re-tested. Since PR #48, pushes to vibe/main start no workflow at all; the end-of-pass run is started by hand with `workflow_dispatch` on `rust.yml` and `crates: all` (about 55 billed minutes), plus the per-app workflows only for crates that changed in that pass. New crates go into the `CRATES` JSON list in `rust.yml`; the hygiene job fails if one is missing. A crate entry can also carry `"features"`: the job then runs a second `cargo test --features ...` step. Since the ninth pass, Automation runs with `test-workers,network-trigger` and Resource Engine with `network-adapter`, so the one full run also covers PR #49's optional features. Network's gaming scenarios are plain tests, so they need no extra step.

## Changes made only on vibe/main

- **CI workflow.** On `vibe/main` every crate is in the tree, so the "build from the feature branch if missing" fallback was removed and each job builds from the current ref. The matrix now covers all 27 crates (Workspaces added by PR #51; Sandbox added by PR #47; Recovery, Audio and Network added in `fb9fd0f`; Updater swap backend and Clipboard config added in `987bb77`; Resource Engine added in the PR #29 merge commit, Resource Engine bench in `e808be3`, Packages bench in `dd5bbeb`, Resource Engine JARVIS adapter by PR #35, Settings, Automation and Updater in `e6dc66c`). Per-app workflows from the PRs are kept (`resource-engine*.yml`, `terminal.yml`, `automation.yml`, `network.yml`, `updater-swap.yml`, `jarvis.yml`). Since PR #48 (eighth pass) none of them runs on pushes: they run on pull requests, and on vibe/main only when started by hand (see "CI minutes").
- **New CI job "Matrix covers every crate, no binaries or secrets".** Fails if any tracked `Cargo.toml` has no matrix entry, or if a binary, model, disk image, audio file, key or `.env` file is tracked.
- **`services/voice-tinyasr/tests/cli_args.rs`.** The TinyASR worker's only test needs real models and is ignored, so CI's "no tests ran" check failed it. Added five model-free tests of the worker's command line (missing arguments, unknown flags, bad values, missing model files). They run the real binary and need no assets.
- **`ROADMAP.md`.** Added a "Code on the vibe/main branch" section with what exists per app and its phase.

## Not merged, and why

- **`feature/monitor-argus-launcher`** (Argus audit, launcher scripts, fork records, 13 commits). Not part of the requested list and has no Rust crate; the Monitor app itself lives on Marie's PC. Can be merged later with no expected conflicts beyond `ROADMAP.md`.
- **PR #9 `docs/desktop-workflows`** (ROADMAP additions). Not a vibe PR and not in the list; PR #17 rewrote the same roadmap, so it needs a manual merge.
- **`feature/explorer-p0p1`, `feature/search`, `feature/storage-engine`, `dev`.** Already contained in `vibe/main` (via `feature/storage-search-live`), either as ancestors or as identical patches.

## Checks

- No binaries, models, secrets or Windows media: the hygiene job passes, and a scan for common key and token patterns found nothing. The largest tracked files are source and JSON benchmark results (under 240 KB).
- Supported APIs: `apps/audio` (PR #41) can set the default output device through `IPolicyConfig`, a user-mode Core Audio COM interface that Microsoft does not formally document. Since `5d890e7` the default backend is supported-only and hands off to Windows Settings instead; the `IPolicyConfig` path needs an explicitly named opt-in constructor and is an optional owner test only.
- GPL: the eSpeak worker (`services/voice-espeak`) stays a separate worker process, as decided. CI only builds and tests it.

### Local tests (ninth pass)

Network (35 tests, gaming included), Resource Engine default (16) and with `network-adapter` (18), Automation default (44) and with `test-workers,network-trigger` (51), Resource Engine bench and Resource Engine JARVIS adapter all passed `cargo test --locked` on Linux.

### Local tests (Linux, cargo 1.97)

Every crate that builds on Linux passed `cargo test --locked`: design tokens, Archive, Voice, JARVIS Core, Voice TinyASR worker, Voice eSpeak worker, bridge, Clipboard, Preview, Packages (including the PR #28 update checks), Resource Engine, Resource Engine bench (against the canonical core), Packages bench, in the fourth pass Settings, Automation, Updater and the Resource Engine JARVIS adapter, in the fifth pass Settings with providers, Clipboard config and Updater swap, and in the sixth pass Automation workers, Audio, Network and Recovery. Explorer, Search and Storage use Windows APIs and are tested in CI only.

### GitHub Actions (windows-latest)

| Run | Commit | Result |
|---|---|---|
| [50637431944](https://github.com/heylyfe/LyfeOS/actions/runs/50637431944) | `89c5a4a` | 12 of 13 crates passed; Voice TinyASR worker failed "No tests ran" (fixed next) |
| [50637547751](https://github.com/heylyfe/LyfeOS/actions/runs/50637547751) | `92ec409` | All 12 crate jobs and the hygiene job passed |
| [50638147147](https://github.com/heylyfe/LyfeOS/actions/runs/50638147147) | `beed810` | All 13 crate jobs (Packages included) and the hygiene job passed |
| [50641012903](https://github.com/heylyfe/LyfeOS/actions/runs/50641012903) | `1eb8554` | Second pass (Clipboard, Packages, PR #26, #27, Voice fix): all 13 crate jobs and the hygiene job passed |
| [50641957191](https://github.com/heylyfe/LyfeOS/actions/runs/50641957191) | `e24702a` | Second pass final (plus PR #28 and #29): all 14 crate jobs and the hygiene job passed. PR #29's own workflow also passed on its head (Linux and MSVC). |
| [50645123240](https://github.com/heylyfe/LyfeOS/actions/runs/50645123240) | `463749b` | Third pass (PR #31 without the vendored core, PR #30): all 15 crate jobs, Resource Engine bench included, and the hygiene job passed |
| [50645557935](https://github.com/heylyfe/LyfeOS/actions/runs/50645557935) | `d84a53e` | Preview `0187885` failed (SVG, PDF worker and sandbox tests); every other job passed |
| [50645586493](https://github.com/heylyfe/LyfeOS/actions/runs/50645586493) | `dd5bbeb` | Same Preview failure; Packages bench and every other job passed. Preview merge reverted next |
| [50646453717](https://github.com/heylyfe/LyfeOS/actions/runs/50646453717) | `78d4b08` | Third pass final (Preview back at `4f643de`): all 16 crate jobs and the hygiene job passed |
| [50647618363](https://github.com/heylyfe/LyfeOS/actions/runs/50647618363) | `e6dc66c` | Fourth pass (PR #33, #34, #35, #36): all 20 crate jobs and the hygiene job passed. PR #35's own `resource-engine-jarvis` workflow also passed on vibe/main ([run 50647618317](https://github.com/heylyfe/LyfeOS/actions/runs/50647618317)) |
| [50648840361](https://github.com/heylyfe/LyfeOS/actions/runs/50648840361) | `987bb77` | Fifth pass (PR #38 de-duplicated, PR #37): all 22 crate jobs and the hygiene job passed |
| [50650296638](https://github.com/heylyfe/LyfeOS/actions/runs/50650296638) | `717a42c` | Sixth pass (PR #39 to #43 plus the Recovery fix): all 25 crate jobs and the hygiene job passed |
| [50650636164](https://github.com/heylyfe/LyfeOS/actions/runs/50650636164) | `31445b9` | Rust after PR #43 update/#45 and PR #44: all 25 crate jobs and the hygiene job passed |
| [50650636132](https://github.com/heylyfe/LyfeOS/actions/runs/50650636132) (Terminal) | `31445b9` | Linux tests passed; MSVC failed on C4566 (UTF-8 literals), fixed next |
| [50650916627](https://github.com/heylyfe/LyfeOS/actions/runs/50650916627) (Terminal) | `16ac8b0` | Linux CMake tests and MSVC build and tests (Visual Studio 18 2026) passed |
| [50652160644](https://github.com/heylyfe/LyfeOS/actions/runs/50652160644) | `7c8f28b` | Seventh pass, first half (PR #37, #39, #41, #42, #44 updates, PR #46): all 25 crate jobs and the hygiene job passed. Terminal, RE-JARVIS, and the per-app Automation, Network, Updater swap and JARVIS Core workflows (started by hand on vibe/main) all passed too |
| [50653868268](https://github.com/heylyfe/LyfeOS/actions/runs/50653868268) | `e7243f0` | Seventh pass final (plus PR #39/#44 final heads, PR #41/#42 research updates, PR #47): all 26 crate jobs (Audio: 16 tests, Sandbox included) and the hygiene job passed. Sandbox, Terminal (Linux and MSVC) and Automation workflows passed too |
| [50653895212](https://github.com/heylyfe/LyfeOS/actions/runs/50653895212) | side branch | Preview `9bc3c71` tested alone: failed, so it was not merged (the hygiene failure in that run is expected, since that test branch lists only Preview) |
| [50655441483](https://github.com/heylyfe/LyfeOS/actions/runs/50655441483) | `b01d888` | Eighth pass (PR #41 meeting mode): all 26 crate jobs (Audio: 24 tests) and the hygiene job passed |
| [50657280910](https://github.com/heylyfe/LyfeOS/actions/runs/50657280910) | `35bb65e` | Ninth pass, one manual run with `crates: all` (PR #39, #44, #15 updates, PR #49): all 26 crate jobs and the hygiene job passed, including the new feature-enabled test steps for Automation (`test-workers,network-trigger`) and Resource Engine (`network-adapter`) |
| [50657283155](https://github.com/heylyfe/LyfeOS/actions/runs/50657283155) (Terminal) | `35bb65e` | Ninth pass, started by hand for the PR #44 update: Linux CMake tests and MSVC build and tests passed |
| [50661508636](https://github.com/heylyfe/LyfeOS/actions/runs/50661508636) | side branch | Tenth pass: Preview `7f34858` alone failed (6 tests), so it was not merged. Updater PRs #36 and #37 had no new commits, so vibe/main did not change and no full run was needed |
| [50662620269](https://github.com/heylyfe/LyfeOS/actions/runs/50662620269) | `31b2d14` | Eleventh pass (PR #51 Workspaces), one manual run with `crates: all`: all 27 crate jobs and the hygiene job passed |

`rustfmt` and `clippy -D warnings` are report-only. In the `92ec409` run, rustfmt reported differences in Archive, Design tokens, Explorer, JARVIS Core, Search, Storage and all three Voice crates; clippy reported lints in Archive, Design tokens, Explorer, Search, Storage and all three Voice crates. Clipboard, Preview and the bridge are clean.

None of this is a Windows, GPU or anti-cheat result on real hardware. Physical testing on Marie's PC is still needed.
