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

Activation order: layout, terminal, folders, audio, then Echo. Each step reports on its own. In game-safe mode nothing runs, Echo included.

`EchoAgent` sends one `run_task` line to Echo's own loopback control port (`%USERPROFILE%\.freefall\control-8765.json` holds the port and a per-run token), the same call Echo's MCP server makes. If Echo is not running, the step fails with "Echo is not running" and nothing else happens.

Echo's overlay windows (`Echo.exe`, `freefall-windows.exe`) are on the Workspaces deny list, so a layout never moves the orb or the companion cursor.

## Defaults chosen

- Mode **Guide**: Echo points and says what to click; you click. `Background` and `DryRun` are available. `Drive` (Echo takes the mouse) is not offered: only Echo's own app can grant it.
- Echo stays a separate app you install yourself (`EchoSetup.exe`, per-user, no admin). Nothing of Echo is linked, bundled or downloaded by LyfeOS.

## Limits (be honest)

- Echo needs its own embedded Python runtime and a cloud planner key (Anthropic, OpenAI or DeepSeek) for multi-step tasks; it sends a downscaled, password-masked screenshot to that planner. This breaks the LyfeOS "no Python, no mandatory cloud" rule, so Echo is optional and off unless a project names `agent_task`.
- Echo's local vision model wants 8+ GB VRAM over Vulkan (fits the RX 9060 XT 16 GB on paper; not tested).
- Nothing here ran on Windows. Tested on Linux against a fake Echo control port.

## Owner test (when back at the PC)

1. Install Echo from its Releases page and open it once.
2. Add `agent_task` to a project and activate it.
3. Check Echo shows the task in Guide mode and the orb did not move.
