# Desktop Agent phase 2: owner test (Windows)

**Nothing ran on Windows for this branch.** These are owner steps, not a claim
that the RX 9060 XT/Vulkan path has been verified. Use a normal user terminal;
no administrator rights or elevated installer is needed. The only inference
process is the llama-server you start explicitly; desktop-agent adds no Windows
service. Close Echo first because both brains use the same control file.

## Build and check the existing control port

1. `cargo build --release --manifest-path apps\desktop-agent\Cargo.toml`
2. `apps\desktop-agent\target\release\desktop-agent.exe check "press ctrl+t" "press alt+f4"` should print `allow` then `confirm` (or `deny` for a denied rule).
3. With the default configuration (no config file), `apps\desktop-agent\target\release\desktop-agent.exe serve` uses the `lines` planner, prints `ready`, and creates `%USERPROFILE%\.freefall\control-8765.json`.
4. With it running, activate a Workspaces project that has `agent_task = "press ctrl+t"` (PR 101). The Echo step should start a task using the same JSON-lines control wire.
5. Ctrl+C. Nothing on screen should have changed.

## Run LFM 3 1.7B on the RX 9060 XT with Vulkan

1. Supply your own pinned, Vulkan-capable `llama-server.exe` and LFM 3 1.7B GGUF. The desktop-agent never downloads a model or runtime. Check free space and place the model in your own storage, for example `D:\LyfeOS\models`; do not commit the GGUF, server binary, or other binaries. Review the model's license before use or redistribution.
2. Run `llama-server.exe --list-devices` and identify the entry for the RX 9060 XT. Do not assume that `Vulkan0` is the right device after a driver or hardware change.
3. Start the server in the same user session, replacing the model path and device name with the verified values:

   ```bat
   llama-server.exe --model "D:\LyfeOS\models\LFM3-1.7B-Q4_K_M.gguf" --host 127.0.0.1 --port 8080 --device "Vulkan0" --gpu-layers 99 --ctx-size 4096 --parallel 1 --no-webui
   ```

   This binds only to loopback on an unprivileged port. If the selected Vulkan device or an LFM operation is unsupported, stop and use the CPU fallback (`--device none --gpu-layers 0`) rather than changing drivers or elevating. Record the selected device and any server errors; no VRAM or performance result is assumed.
4. Create `%USERPROFILE%\.freefall\desktop-agent.json` with a text editor:

   ```json
   {
     "planner": "local",
     "llama_url": "http://127.0.0.1:8080/v1/chat/completions",
     "llama_model": "LFM 3 1.7B",
     "timeout_ms": 30000
   }
   ```

   `llama_url` may instead be the server base URL `http://127.0.0.1:8080`; the agent appends `/v1/chat/completions`. Set `llama_model` to the model name reported by your server if it differs. The URL is validated as `127.0.0.1` only and redirects are disabled. Environment overrides are `DESKTOP_AGENT_PLANNER`, `DESKTOP_AGENT_LLAMA_URL`, `DESKTOP_AGENT_LLAMA_MODEL`, and `DESKTOP_AGENT_TIMEOUT_MS`.
5. Run `apps\desktop-agent\target\release\desktop-agent.exe serve --config "%USERPROFILE%\.freefall\desktop-agent.json"`. Activate a Workspaces Echo step with a plain-language task such as `agent_task = "open a new tab"`. The reply must be parsed into command lines and reported through the safety gate; `confirm` and `deny` lines require input and are never auto-approved. Phase 2 still sends nothing to the screen, mouse, or keyboard.
6. Stop the agent and llama-server with Ctrl+C. Keep the model and server outside Git.

## Optional Mistral planner

Mistral is off unless `"planner": "mistral"` is selected (or `DESKTOP_AGENT_PLANNER=mistral` is set). `mistral_model` defaults to `mistral-small-latest`. Set `MISTRAL_API_KEY` only in the current process environment, for example with PowerShell's `Read-Host`, and never put it in `desktop-agent.json`, source, logs, or a commit. The client uses `https://api.mistral.ai/v1/chat/completions`; no cloud request was made by the tests.

The default config path can be overridden with `--config PATH` or `DESKTOP_AGENT_CONFIG`. Unknown JSON fields are rejected. See `docs/THIRD_PARTY.md` for the Echo prompt attribution and HTTP dependency licenses.
