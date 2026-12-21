# Desktop Agent phase 3: owner test (Windows)

**Nothing ran on Windows for this branch.** The automated tests ran on Linux with fake capture, UI Automation, input, planner, and loopback WebSocket backends. They did not use a real model, a real desktop, or a cloud API. The steps below are for you to run explicitly on your PC; they are not a claim that the RX 9060 XT/Vulkan path or real Windows input has been verified.

Use a normal, non-elevated user terminal throughout. No administrator rights, Windows service, Python runtime, or additional background service is needed. `desktop-agent serve` holds both the existing control listener and the Echo session listener in one process. Close any older Echo/Python brain first so it cannot hold the control file or port.

## Build and start the local planner

1. Build the agent:

   ```bat
   cargo build --release --manifest-path apps\desktop-agent\Cargo.toml
   ```

2. Supply your own pinned, Vulkan-capable `llama-server.exe` and LFM 3 1.7B GGUF. The agent never downloads a model, runtime, or server. Keep them outside Git, for example in `D:\LyfeOS\models`, check free space first, and review the model's license. Do not commit the GGUF, server binary, or other binaries.
3. Run `llama-server.exe --list-devices` and identify the RX 9060 XT entry. Do not assume that `Vulkan0` is correct after a driver or hardware change. Start the server in the same user session, replacing the model path and device with the verified values:

   ```bat
   llama-server.exe --model "D:\LyfeOS\models\LFM3-1.7B-Q4_K_M.gguf" --host 127.0.0.1 --port 8080 --device "Vulkan0" --gpu-layers 99 --ctx-size 4096 --parallel 1 --no-webui
   ```

   This is loopback-only and uses an unprivileged port. If the selected Vulkan device or an LFM operation is unsupported, stop and use the CPU fallback (`--device none --gpu-layers 0`) rather than elevating or changing drivers. Record the selected device and any errors; no VRAM or performance result is assumed.
4. Create `%USERPROFILE%\.freefall\desktop-agent.json` with a text editor:

   ```json
   {
     "planner": "local",
     "llama_url": "http://127.0.0.1:8080/v1/chat/completions",
     "llama_model": "LFM 3 1.7B",
     "timeout_ms": 30000,
     "send_screenshots": false
   }
   ```

   `llama_url` may instead be the server base URL `http://127.0.0.1:8080`; the agent appends `/v1/chat/completions`. Set `llama_model` to the name reported by your server if it differs. The URL is validated as `127.0.0.1` only and redirects are disabled. Environment overrides are `DESKTOP_AGENT_PLANNER`, `DESKTOP_AGENT_LLAMA_URL`, `DESKTOP_AGENT_LLAMA_MODEL`, `DESKTOP_AGENT_TIMEOUT_MS`, and `DESKTOP_AGENT_SEND_SCREENSHOTS`.

   LFM 3 1.7B is a **text-only** model, so `send_screenshots` defaults to `false`. Phase 3 sends frame metadata and the validated UIA table as text; capture still supplies the frame references used by Echo's executor. Only set `send_screenshots` to `true` (or `DESKTOP_AGENT_SEND_SCREENSHOTS=true`) when the selected planner explicitly accepts OpenAI `image_url` content. The separate vision fallback is a later phase, not something this branch downloads or starts.

## Run a typed task through Echo's Rust client

1. Start the brain:

   ```bat
   apps\desktop-agent\target\release\desktop-agent.exe serve --config "%USERPROFILE%\.freefall\desktop-agent.json"
   ```

   It prints the existing `%USERPROFILE%\.freefall\control-8765.json` endpoint and listens for Echo sessions at `ws://127.0.0.1:8765/v1/session`. The control endpoint still contains only the same `port` and per-run `token` fields used by Workspaces PR #101.
2. Start the existing Echo Rust Windows client/bar from the pinned Echo commit used by this project (`e0195b65d5f128a620db471ea1a7adeadbde3153`) and connect it to that session URL. The client supplies screen capture, UI Automation, click/type input, the overlay, and confirmation UI; the agent does not download or bundle a client binary. Select **Guide** explicitly if the client offers a mode choice. Guide is the safe default: Echo points and says what to do, and you click.
3. Read and accept the client's screen-sharing disclosure only if you intentionally want to share the screen with this local brain. Type `open my inbox`. Watch for the **Echo is acting** indicator. In Guide, no acting line is posted to the app. Confirm and Deny verdicts always require your explicit answer; they are never auto-approved.
4. Press **Esc twice** to kill the session and release held input. The client also stops on your takeover where its mode rules allow it. If an elevated window prevents the hook from receiving Esc, click a normal-user window first or close the client terminal; do not elevate the agent to bypass this.
5. Stop the client, agent, and llama-server with Ctrl+C. Check that no model, server binary, screenshot, or other binary was written into the repository.

## Optional Drive mode (explicit Settings consent required)

Drive is off by default and is not enabled by a task, a WebSocket `drive_consent` field alone, or an environment variable. While the agent is stopped, open the shared Settings file at `%LOCALAPPDATA%\LyfeOS\Settings\config.json` and add or change only this entry, preserving every other Settings value:

```json
{
  "version": 2,
  "values": {
    "echo.drive_enabled": { "type": "boolean", "value": true }
  }
}
```

If the file already exists, edit its existing `values` object rather than replacing it with this example. Set the value back to `false` to revoke Drive. Restart `desktop-agent serve` after changing it. The Echo client must also explicitly request Drive consent; the brain refuses the session when either choice is missing. Echo's own launcher may additionally require its owner-token proof before it will start a Drive client; follow that launcher's normal per-user process and never put the token in source, logs, or Git.

Drive lets Echo move the mouse and type. Use it only after the Guide test passes and you understand the sharing disclosure. Risky lines still ask, user takeover and Esc-twice still stop, and setting `echo.drive_enabled` does not auto-approve any confirmation.

## Workspaces compatibility check

With the Echo Rust client connected in the same mode as the Workspaces request, activate a project containing, for example:

```toml
agent_task = "open my inbox"
```

Workspaces still reads `%USERPROFILE%\.freefall\control-8765.json` and sends the same token-authenticated JSON-lines `run_task` request as PR #101. The response keeps the existing `value`/`error`, `task_id`, `state`, `notes`, `origin`, and `outcome` shape. `task_status`, `tasks`, and `stop` are forwarded to the connected session. If no Echo client is connected, or its mode differs from the request, the control request fails instead of claiming that input ran. Guide requests remain Guide; they never escalate to Drive.

## Optional Mistral planner

Mistral is off unless `"planner": "mistral"` is selected (or `DESKTOP_AGENT_PLANNER=mistral` is set). `mistral_model` defaults to `mistral-small-latest`. Set `MISTRAL_API_KEY` only in the current process environment, for example with PowerShell's `Read-Host`, and never put it in `desktop-agent.json`, source, logs, or a commit. The client uses `https://api.mistral.ai/v1/chat/completions`; no cloud request was made by the tests. Image upload is independently opt-in with `send_screenshots` and only for a model that supports it.

The default config path can be overridden with `--config PATH` or `DESKTOP_AGENT_CONFIG`. The shared Settings path can be overridden for a test with `--settings PATH`. Unknown planner JSON fields are rejected. See `docs/THIRD_PARTY.md` for the Echo prompt attribution and dependency licenses.

**Again: nothing ran on Windows. Real capture, UIA, Vulkan inference, click/type input, the overlay, and the physical Esc hook remain owner-verification steps.**
