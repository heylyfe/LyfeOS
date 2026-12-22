# Sandbox

A window over `sandbox-core`: pick a program and a folder, start it with limits and without your other files, see what runs, stop it all. Administrator rights are only asked for in Admin mode; nothing in the firewall, Defender or other Windows security is changed.

**It is not a full sandbox yet.** Programs run as the current user. The window says so, per protection.

| | Standard | Strict |
|---|---|---|
| Processor | 50% | 25% |
| Memory | 4 GB | 2 GB |
| Processes | 256 | 128 |

That is the only difference today. Both also keep the program from the clipboard, display settings, other desktops and signing out, and end every process in the job when Stop all is pressed or the window closes.

Not available yet: a separate account, network blocking, input isolation, GPU limits. These need the broker service in [the design](../../docs/sandbox/ARCHITECTURE.md).

## Protect my files

On by default. The program starts in a Windows AppContainer, which can only open what names it:

- The chosen folder: read, change, delete.
- The program's own folder, or only its file when that folder is Desktop, Downloads or similar: read.
- Windows and Program Files: read. Windows lets every AppContainer do that.

The entries go on when a program starts and come off when it is stopped. If Sandbox is killed first they stay; they only name a container that nothing else uses, and the next run with that folder and program removes them.

**It proves itself.** Before the first start, Sandbox starts a copy of itself in a container and has it try to read, change and delete a private file and list your home folder. If any of that works, or the copy cannot use its own folder, nothing is started. The green tick appears only after that test.

What it does not do:

- The internet, screen, keyboard and mouse stay open.
- Drives without permissions (exFAT, FAT) cannot be protected. The window names them.
- Files that you or a program opened to every app (`ALL APPLICATION PACKAGES`) can still be read.
- Many developer tools (shells, Git, Python) expect the whole profile and may not work. Turn the switch off for a program that you trust.
- A very large folder takes a while to start: Windows writes the entry on every file in it.

## Admin mode

Bottom right: red dot for "Admin off", green for "Admin on". Normal folders do not need it. Some folders let only an administrator change who may open them. With Admin on, Windows asks, and a second copy of Sandbox does that one thing, waits, and undoes it. The window and the programs in it never get administrator rights, and Sandbox refuses to start programs when it was itself opened as administrator.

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

Tried in Wine 9 only, which has no AppContainer and no processor limit for jobs. A throwaway build went around both. It showed that the self-test refuses when nothing is protected, that the administrator copy starts, waits and ends, and how the window looks. **It could not show that the protection works.** That is `tests/windows_files.rs`, on Windows, see [the owner tests](../../docs/sandbox/OWNER-TESTS.md). Never run on Windows: the file protection, Admin mode, the window, pickers, Narrator, 100 to 200% DPI, limits on a real program, and Setup install and removal.
