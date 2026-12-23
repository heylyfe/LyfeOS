# Voice control: say it, Echo does it

LyfeOS's own take on OpenAI Skydive. Hold the talk key, say "Echo, open a new tab", let go, and Echo uses the mouse and keyboard for you. Off by default.

**Never run on Windows or with a real microphone.** Tested on Linux only, with pretend speech, screen and input around the real control port, session, safety gate and JARVIS Core (`apps/jarvis-host/tests/hands_on.rs`).

## What was there, what is new

Echo could already act in Drive mode, but voice could only start Guide mode (Echo points, you click), and JARVIS asked for a yes before every task. New: the setting `echo.voice_drive`. With it on, a spoken task starts at once in Drive.

## Rules

- **Three settings together:** `echo.drive_enabled`, `echo.voice_drive` and `echo.show_pill` (the pill shows the stop key). The Echo client must also be started in Drive with consent.
- **Talk key only.** With a wake word, voice stays in Guide, because a video could say the word.
- **Stop:** Esc twice (shown on the pill, ends the Echo session), any key or mouse movement of yours while it works, pressing the talk key again, or saying "stop", "arrête" or "annule".
- **Asks first:** sending, deleting, paying, installing, signing in, admin, shutting down and similar buttons (English and French), Return outside a search box, Alt+F4 and the rest of Echo's gate. The question is on screen, and no answer within 10 seconds means no. Voice cannot answer it.
- **Refuses** what Echo's gate denies. It cannot use windows that run as administrator, and nothing raises its rights.
- **Games and full-screen apps:** it does not start, and stops if one opens. If the sensors fail, it counts as a game. A game in a borderless window is only known if it is in the `--game-allowlist` file.
- **Voice only:** Workspaces, macros and other programs on the control port still cannot ask for Drive.

The risky-word list is exact words in two languages. A dangerous button with an unusual name, or a picture with no name, can slip through. Watch it work.

## Try it on the PC

1. Do the Guide test in [OWNER-TEST.md](OWNER-TEST.md) first, up to phase 5.
2. In Settings, turn on "Echo: may use mouse and keyboard" and "Echo: do what I say". Leave the status pill on.
3. Restart `desktop-agent serve`, then start the Echo client in Drive mode and accept its question.
4. Start `jarvis-host run --enabled ...` with your usual worker paths and no `--wake-ref`. It prints `Voice control is on`.
5. Open an empty browser window. Hold Ctrl+Alt+J, say "Echo, new tab", let go. Expected: the pill says acting with "Esc Esc to stop", and a tab opens.
6. Say "Echo, close this window". Expected: a question on screen. Let it run out: nothing closes.
7. Start a longer task and move the mouse. Expected: it stops. Repeat with Esc twice and with the talk key.
8. Turn "Echo: do what I say" off again, then restart both programs.

## Compared with Skydive

Checked 2026-12-23.

| | Skydive | This |
|---|---|---|
| Where it runs | OpenAI's servers | Your PC |
| Sees the screen as | live video | names of buttons and fields; an optional local picture model for the rest |
| Listens | all the time, you can talk over it | while you hold the key; talking again stops the task |
| Good at | long tasks across apps, drawing | short tasks: open, switch, click a named button, type |
| Speed | up to 300 clicks a minute in its Fastest mode, by OpenAI | not measured on the target PC |
| Price | paid plans, 50 credits a minute beyond them | free |
| France | Business Premium, or Business Standard during the trial to 2027-01-02; not on Plus or Pro | yes |

What is known about our speed:

- From finished transcript to first key press, for a planner that answers instantly: 41 ms median, 21 to 50 ms over 30 runs, Linux container with pretend input. This is only our own plumbing.
- On top come speech recognition, which runs after you let go and starts a fresh process each time, and the model. LFM 3 1.7B took about 1.9 s for a turn on a Linux container's CPU ([SPEED-RESEARCH.md](../jarvis/SPEED-RESEARCH.md)). The Radeon has not been tried.
- Fixed phrases such as "new tab" and "switch to ..." skip the model.

So expect short pauses between steps, and more mistakes on long tasks than Skydive. A 1.7B text model is much smaller than what Skydive uses. No local model we found claims to match it; coming close needs a cloud model that receives the screen and the microphone live. That is off the table unless Marie chooses it.

Sources: [TechCrunch](https://techcrunch.com/2026/12/14/openais-skydive-offers-high-speed-voice-controlled-computer-use/), [OpenAI help](https://help.openai.com/en/articles/20001745-using-skydive-on-mac-and-windows), [ITPro](https://www.itpro.com/artificial-intelligence/agentic-ai/everything-you-need-to-know-about-skydive-openais-new-computer-agent).

## Open-source projects like it

Ideas only, no code copied. Facts are from each project's own page, not checked by us.

| Project (commit seen) | Licence | What it is | Why not used |
|---|---|---|---|
| [localdive](https://github.com/EschatiaLabs/localdive) `cc99a8b` | Apache-2.0 | Fully local; a small model picks each action from numbered choices | Python |
| [opendive](https://github.com/elreco/opendive) `c0684e4` | MIT | Electron app, cloud or local. Reports 1.14 s for a local 2B model to find a click target, 1.31 s to first action with Gemini 4 Live, on a Mac | Electron; repeats what Echo has |
| [opensky](https://github.com/Abhishek764/opensky) `aebc0f7` | MIT | Python with an Electron window. Reports 80 to 150 ms to press a named Windows button | Python, Electron |
| [Echo](https://github.com/deegolol/echo) `e0195b6` | MIT | Already our base; its Windows client is Rust | In use |

Worth trying next: [Deixis 0.8B](https://lmstudio.ai/mertkayaai/deixis-0.8b) (Apache-2.0, 535 MB at Q4) as the local picture model in the existing `vision_url` slot. Its card reports 42 % correct clicks at Q4 on its own test and no speed.

## Not built yet

- Talking while it works to correct it ("no, the other one"). Talking stops the task for now.
- Listening without a key, and answering a question by voice.
- Keeping the speech model loaded between sentences.
- One button that starts all the parts.
