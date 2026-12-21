# Echo in Workspaces

Echo (https://github.com/deegolol/echo) is a free, open-source voice desktop agent for Windows, like Skydive: it sees the screen, clicks through Windows UI Automation with a local vision model as fallback, and stops the moment you touch the mouse.

## What this adds

A Workspaces project can end with one task for Echo:

```toml
[[projects]]
name = "Morning"
workspace = "Coding"
folders = ['D:\LyfeOS']
agent_task = "open my inbox and show me unread mail"
```

A project can instead name a macro saved through the Desktop Agent CLI:

```toml
agent_task = "macro:morning"
```

Activation order: layout, terminal, folders, audio, then Echo. Each step reports on its own. In game-safe mode nothing runs, Echo included.

`EchoAgent` sends one `run_task` line to Echo's loopback control port (`%USERPROFILE%\.freefall\control-8765.json` holds the port and a per-run token), the same call Echo's MCP server makes. If Echo is not running, the step fails with "Echo is not running" and nothing else happens. With the desktop-agent, a connected Echo Rust session executes the task and `task_status`, `tasks`, and `stop` use that same control wire; a missing client or a mode mismatch is an error, not a false success. A macro request adds `macro: "morning"` alongside `text: "macro:morning"`; ordinary requests keep the exact PR #101 shape. Macro replay still revalidates every step, screen, element, and required confirmation.

**JARVIS is the general assistant; Echo is the screen assistant.** JARVIS Core uses this same wire for confirmed `screen_task` intents, hardcoded to Guide mode, and logs only "handed to Echo" rather than claiming screen completion. Echo keeps its own Guide default, Drive-off-by-default consent, safety confirmations and Esc-twice kill; JARVIS cannot enable Drive or auto-start Echo. A not-running report offers a separate confirmed per-user start and never retries the task automatically. Nothing ran on Windows.

Echo's overlay windows (`Echo.exe`, `freefall-windows.exe`) are on the Workspaces deny list, so a layout never moves the orb or the companion cursor.

## Defaults chosen

- Mode **Guide**: Echo points and says what to click; you click. `Background` and `DryRun` are available. Workspaces does not offer `Drive`; Echo's own client and the stored `echo.drive_enabled` Settings choice must both explicitly allow it.
- The upstream Echo app remains a separate per-user install. The LyfeOS desktop-agent reuses Echo's pinned MIT Rust core/protocol crates and speaks its session protocol; it does not bundle Echo's Python runtime, download a client, or start another service.

## Limits (be honest)

- The upstream Echo Python distribution still has its own embedded Python runtime and cloud-planner requirements. The LyfeOS desktop-agent path is Rust only: local llama-server is the default planner, Mistral is optional with an environment-only key, and LFM 3 1.7B is text-only so JPEG upload is opt-in. Echo remains optional and off unless a project names `agent_task`.
- The optional local vision fallback's VRAM needs and the RX 9060 XT 16 GB fit are not tested here. Instant commands and macro hits do not call the model; macro JSON and Echo history remain in the per-user `.freefall` folder.
- Nothing here ran on Windows. Tests used Linux fake control-port, capture, UIA, input, planner, and loopback session backends; no real model or desktop was used.

## Owner test (when back at the PC)

1. Follow [the desktop-agent owner test](../desktop-agent/OWNER-TEST.md) for the no-admin Rust brain, local LFM 3/Vulkan setup, Guide/Drive consent, and kill hotkey.
2. Add a plain-language `agent_task` or a saved `agent_task = "macro:morning"` to a project and activate it with the Echo Rust client connected in the same mode.
3. Check Echo shows the task in Guide mode, the orb did not move unexpectedly, and Confirm/Deny still requires your answer. For a macro, also change the screen and verify that replay stops. Press Esc twice to stop.
