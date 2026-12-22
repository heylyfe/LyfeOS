# Sandbox

Native Win32 window over `sandbox-core`, using `design_tokens::ui::win32::panel` and the shared LyfeOS logo. It runs without administrator rights, does not use Python, and does not change the firewall, Defender, or other Windows security settings.

## Use

```powershell
cargo run --locked --manifest-path apps/sandbox/Cargo.toml
```

Pick a working folder and an executable, choose Standard or Strict with the Mode button, then press Start. The confirmation says exactly which protections are missing. Refresh reads current Job Object process IDs. Stop everything hard-stops every session; closing the window also requests stop-all.

Standard uses 50% CPU, 4 GiB memory, and 256 processes. Strict uses 25% CPU, 2 GiB memory, and 128 processes. **These are the only differences in the current window.** Both modes run as the current user in the same window station, with the selected folder writable and network access unchanged.

## Protection boundary

Available through the existing `JobLauncher`:

- Hard CPU cap, committed-memory limit, active-process limit, and below-normal priority.
- Job UI restrictions, including clipboard and desktop restrictions.
- No breakaway, kill-on-close, and termination of processes inside the job.

Not implemented by that backend:

- Separate accounts, restricted tokens, Low integrity, or a non-interactive window station.
- File ACL grants, read-only source/scratch copies, firewall rules, or network rate limits.
- Input isolation, GPU assignment/limits, or sweeping processes outside the job.
- Soft stop and process-exit notifications. Refresh can show zero PIDs; Stop everything still cleans up that session.

The window and its list repeat these limits. Strict must not be read as a security boundary yet.

## Log

The app writes hash-chained JSON Lines to `%LOCALAPPDATA%\LyfeOS\Sandbox\audit.jsonl`. The list shows the latest 100 records, newest first, including session start, process start, stop, and close. This is a local app log, not a broker-owned audit boundary. The last 100 records are shown; the file itself is not truncated by the window.

## Setup

`setup-component.json` declares the independent per-user `sandbox` component and `sandbox/sandbox.exe` payload. `scripts/build-pack.ps1` builds and includes it, so Setup can install, repair, and remove it like the other windowed apps. Setup keeps user data unless removal of data is explicitly chosen.

## Verification and limits

```sh
cargo test --locked --manifest-path apps/sandbox/Cargo.toml
cargo clippy --locked --manifest-path apps/sandbox/Cargo.toml --all-targets -- -D warnings
cargo check --locked --manifest-path apps/sandbox/Cargo.toml --all-targets --target x86_64-pc-windows-msvc
cargo clippy --locked --manifest-path apps/sandbox/Cargo.toml --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo test --locked --manifest-path apps/setup/Cargo.toml --test sandbox_catalogue
```

The controller tests use the fake launcher on Linux. MSVC checks compile the Windows code but do not run it. Folder/program dialogs, Narrator, DPI changes, real process caps, child trees, natural exit, stop-all, closing with active sessions, Setup installation, and log behavior still need testing on Windows. See [the window notes and offscreen preview](../../docs/sandbox/WINDOW.md).
