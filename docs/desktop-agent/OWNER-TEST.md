# Desktop Agent phase 1: owner test (Windows)

Read-only, no admin. Close Echo first (both use the same control file).

1. `cargo build --release --manifest-path apps\desktop-agent\Cargo.toml`
2. `apps\desktop-agent\target\release\desktop-agent.exe check "press ctrl+t" "press alt+f4"` should print `allow` then `confirm`.
3. `apps\desktop-agent\target\release\desktop-agent.exe serve` should print `ready` and create `%USERPROFILE%\.freefall\control-8765.json`.
4. With it running, activate a Workspaces project that has `agent_task = "press ctrl+t"` (PR 101). The Echo step should say it started a task.
5. Ctrl+C. Nothing on screen should have changed.
