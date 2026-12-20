# Terminal core

Native C++17 profile and project-session configuration for Windows 11. The launcher uses Windows Terminal when available and a new conhost-backed console otherwise. It does not contain a shell or terminal emulator.

See [the design](../../docs/terminal/DESIGN.md) for the format and security boundaries. The [owner test checklist](../../docs/terminal/OWNER-TEST.md) contains exact physical-Windows steps and expected results; it has not been executed by the agent. See the [third-party audit](THIRD_PARTY.md) for dependency and CI provenance.

## Linux build and test

```sh
cmake -S apps/terminal -B build/terminal-linux -DBUILD_TESTING=ON
cmake --build build/terminal-linux --parallel 2
ctest --test-dir build/terminal-linux --output-on-failure
```

The unit tests use a fake platform and do not start processes or require Windows. CTest also runs the cross-platform configuration validator against valid and invalid files.

## Offline configuration validation

```sh
./build/terminal-linux/terminal_config validate --config apps/terminal/examples/owner-config.json
```

Expected output:

```text
OK: saved_profiles=3 projects=1 sessions=4
```

On Windows, use `terminal_config.exe` with the same arguments. Validation checks JSON, schema, unique IDs, environment names, path shapes, and session profile references. It does not check whether directories, executables, Windows Terminal, or WSL distributions exist, and it never launches a session.

## MSVC compile-check

On a machine with Visual Studio 2022 and CMake:

```cmd
apps\terminal\tools\msvc-compile-check.bat
```

This builds `terminal_core`, `terminal_config`, `terminal_tests`, `terminal_launcher`, and `terminal_owner_probe` as x64 with `/W4 /WX /permissive- /utf-8`, then runs CTest. CI pins the matching `windows-2022` runner.

## Launcher

Create a new per-user configuration, then edit its profiles and project sessions:

```cmd
terminal_launcher.exe init --config "%LOCALAPPDATA%\LyfeOS\Terminal\config.json"
terminal_launcher.exe launch --config "%LOCALAPPDATA%\LyfeOS\Terminal\config.json" --project lyfeos --session core
```

The path is always explicit; the launcher has no implicit configuration location. `init` refuses to overwrite an existing file under the documented single-writer model. `launch` resolves the saved session and starts Windows Terminal or the conhost fallback. `--bootstrap` is reserved for the launcher's Windows Terminal child mode.

Custom profile commands are JSON argument arrays, not command strings. Paths and arguments are raw values; do not add shell quotes or `cmd.exe /c`. Environment values are plaintext and must not contain credentials. Environment names are ASCII; WSL sessions additionally require names matching `[A-Za-z_][A-Za-z0-9_]*` so they can be shared through `WSLENV`.

WSL launches receive an explicit `--cd <working-directory>` and a constructed `WSLENV` containing variable names, not values. Existing `WSLENV` entries and flags are preserved, with duplicates suppressed case-insensitively.

## Current limits

- Working directories must be absolute Windows drive or UNC paths that exist at launch.
- WSL distributions are discovered on demand; discovery failure produces no generated WSL profiles and does not block other profiles.
- Windows Terminal must be discoverable as `wt.exe`, or set `settings.windows_terminal_executable` to its absolute path.
- Bootstrap requests over 16,000 base64url characters are rejected. The complete Win32 environment block is also checked against the 32,767-character system limit.
- Configuration has one writer at a time and no credential storage.
- Compilation and fake-platform tests do not prove Store/unpackaged Windows Terminal discovery, actual environment inheritance, WSL integration, console Ctrl+C behavior, or conhost behavior. Use the unexecuted owner checklist for those acceptance gates.
