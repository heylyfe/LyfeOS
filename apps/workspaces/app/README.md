# Workspaces window

Saves how your windows are arranged and brings them back with one click, including apps that are closed, folders, files and web pages. Built on `workspaces-core`; what it does and where files are kept is in [DESIGN.md](../../../docs/workspaces/DESIGN.md#window).

```sh
workspaces.exe                  # the window
workspaces.exe --open "Coding"  # open a setup by name
```

- `src/lib.rs`: files, notes and wording, tested on Linux.
- `src/opener.rs`: starts programs, files and web pages on Windows.
- `src/windows.rs`: the window.

No administrator rights, hooks, injection, hotkeys or background process. Included in `scripts/build-pack.ps1` as the `workspaces` component.

## Checks

```sh
cargo test
cargo clippy --target x86_64-pc-windows-gnu
```

## Not tested yet

The window was tried in Wine: saving, editing, opening closed apps, failures, minimising the rest and `--open`. It has never run on Windows. Store apps, several screens, scaling, Narrator, games and Brave are open: see [OWNER-TEST.md](../../../docs/workspaces/OWNER-TEST.md), steps 21 to 30.
