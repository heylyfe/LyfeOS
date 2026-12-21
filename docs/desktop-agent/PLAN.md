# Desktop Agent: Echo in Rust, no Python

Goal: everything Echo (https://github.com/deegolol/echo, MIT, commit `e0195b6`) does, with no Python runtime. Local model first (LFM 3 1.7B), cloud optional.

## What Echo is today

| Part | Language | Lines (approx.) | Port plan |
|---|---|---|---|
| Windows client: screen capture, UI Automation, mouse/keyboard input, overlay orb, companion cursor, Echo.exe bar | Rust (`clients/windows`, `clients/core`, `clients/protocol`) | ~25k | **Reuse as is.** Already Rust. |
| Brain safety gate and command-line parser | Rust (`clients/brain/gate`, `lines`, `pycompat`) | ~6k | **Reuse.** Gate vendored in `third_party/echo-gate` (upstream misses `agent.rs`; LyfeOS wrote it, parity-tested). |
| Brain: session, planner loop, prompts, UIA resolver, replay, instant commands, early start | Python (`src/freefall`) | ~35k | **Port** (phases 1 to 6). |
| Bridge, service manager, first run, updater | Python (`bridge/`) | ~2.5k | Replace with LyfeOS Setup and Updater. |
| Speech: Parakeet v3 STT, Kokoro TTS | Python (`local-ai/`) | ~1k | Reuse LyfeOS JARVIS voice instead. |
| Benchmarks, CLI, macOS client | Python / Swift | ~5k | Not needed for Windows. |

## Phases

1. **Brain service (phase 1, retained).** `apps/desktop-agent`: Echo's control port (same endpoint file, token and JSON lines, so Workspaces' Echo step and Echo's MCP clients work with either brain), task list, modes (Guide default, Drive refused), every line parsed and safety-gated. Nothing is sent to the screen yet.
2. **Planner (completed).** `lines` remains the default; `local` calls llama-server (OpenAI-compatible, 127.0.0.1 only, LFM 3 1.7B by default), and `mistral` is optional with an environment-only key. The Windows prompt is ported from Echo's `src/freefall/brain/prompt.py`; replies go through `LineParser` and the same safety gate. Fake HTTP servers on loopback cover good, risky, timeout, and malformed-JSON replies.
3. **Talk to Echo's Rust client (this PR).** Serve Echo's session protocol (`ws://127.0.0.1:8765/v1/session`, types in `freefall-protocol`) so Echo's own Windows client and bar connect to this brain. That gives capture, UIA, input and the orb without new Windows code. Safe lines execute sequentially with frame/table references; Confirm waits for an explicit reply, Deny stops, and cancellation invalidates late planner replies. Guide remains non-posting, Drive requires the shared Settings choice plus session consent, and Esc-twice remains the kill hook. The existing control port forwards Workspaces tasks to the connected session without changing its JSON-lines wire. LFM 3 1.7B is text-only, so JPEG upload is opt-in; frame metadata and UIA text are the default context.
4. **Vision fallback.** Echo Vision 1 GGUF (Apache-2.0) on llama-server as a separate process; port `live/resolve.py` (UIA first, vision second).
5. **Voice.** Use the JARVIS voice stack (wake word, STT, TTS) in place of Parakeet/Kokoro Python.
6. **Speed features.** Instant commands, Experience Replay workflows, early start and lookahead (`instant.py`, `live/workflows.py`, `early_start.py`, `live/lookahead.py`).

After phase 3 Echo runs with no Python for typed tasks; after phase 5 for voice too.

## Rules kept

- Separate per-user process, loopback only, token on every request.
- Safety gate on every line; confirm and deny verdicts are never auto-approved.
- Drive mode (the agent takes the mouse) only with the stored `echo.drive_enabled` Settings choice and explicit session consent; Confirm/Deny are never auto-approved.
- MIT notices kept (`apps/desktop-agent/ECHO-LICENSE`, `third_party/echo-gate/LICENSE`, docs/THIRD_PARTY.md).
- Nothing tested on Windows yet.
