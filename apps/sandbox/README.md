# Sandbox

A window over `sandbox-core`: pick a program and a folder, start it with limits, see what runs, stop it all. No administrator rights; nothing in the firewall, Defender or other Windows security is changed.

**It is not a full sandbox yet.** Programs run as the current user. The window says so, per protection.

| | Standard | Strict |
|---|---|---|
| Processor | 50% | 25% |
| Memory | 4 GB | 2 GB |
| Processes | 256 | 128 |

That is the only difference today. Both also keep the program from the clipboard, display settings, other desktops and signing out, and end every process in the job when Stop all is pressed or the window closes.

Not available yet: a separate account, Low integrity, file or network blocking, input isolation, GPU limits. These need the broker service in [the design](../../docs/sandbox/ARCHITECTURE.md).

## Good to know

- Store apps and some launchers hand over to a process outside the job. Such a program shows as ended here and then runs without limits; the window says this whenever a program ends.
- Console programs run without a window (`CREATE_NO_WINDOW`).
- The log is `%LOCALAPPDATA%\LyfeOS\Sandbox\audit.jsonl`, hash-chained. The window shows the last 100 events. A damaged log is renamed beside it and a new one started. It is a plain log, not a security boundary.
- Setup installs it as the per-user component `sandbox`.

## Checks

```sh
cargo test --locked --manifest-path apps/sandbox/Cargo.toml
cargo clippy --locked --manifest-path apps/sandbox/Cargo.toml --all-targets --target x86_64-pc-windows-gnu -- -D warnings
```

The window was tried in Wine 9 only. Wine has no processor limit for jobs, so a throwaway build skipped that one call there. Never run on Windows: the window, pickers, Narrator, 100 to 200% DPI, limits on a real program, and Setup install and removal.
