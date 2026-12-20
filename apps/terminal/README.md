# Terminal core

Native C++17 profile and project-session launcher for Windows 11. It uses Windows Terminal when available and a new conhost-backed console otherwise. It does not contain a shell or terminal emulator.

See [the design](../../docs/terminal/DESIGN.md) for the configuration format, launch sequences, security boundaries, and remaining physical-Windows verification. See the [third-party audit](THIRD_PARTY.md) for dependency and CI provenance.

## Linux build and test

```sh
cmake -S apps/terminal -B build/terminal-linux -DBUILD_TESTING=ON
cmake --build build/terminal-linux --parallel 2
ctest --test-dir build/terminal-linux --output-on-failure
```

The tests use a fake platform and do not start processes or require Windows.

## MSVC compile-check

On a machine with Visual Studio 2022 and CMake:

```cmd
apps\terminal\tools\msvc-compile-check.bat
```

This builds `terminal_core`, `terminal_tests`, and `terminal_launcher` as x64 with `/W4 /WX /permissive- /utf-8`, then runs the tests. The GitHub Actions workflow runs the same script on Windows.

## Launcher

Create a new per-user configuration, then edit its profiles and project sessions:

```cmd
terminal_launcher.exe init --config "%LOCALAPPDATA%\LyfeOS\Terminal\config.json"
terminal_launcher.exe launch --config "%LOCALAPPDATA%\LyfeOS\Terminal\config.json" --project lyfeos --session core
```

`init` refuses to overwrite an existing file. `launch` resolves the saved session and starts Windows Terminal or the conhost fallback. `--bootstrap` is reserved for the launcher's Windows Terminal child mode and is not a user command.

Custom profile commands are JSON argument arrays, not command strings. Paths and arguments are raw values; do not add shell quotes or `cmd.exe /c`. Environment values are plaintext and must not contain credentials.

## Current limits

- Working directories must be absolute Windows drive or UNC paths that exist at launch.
- WSL distributions are discovered on demand; discovery failure produces no generated WSL profiles and does not block other profiles.
- Windows Terminal must be discoverable as `wt.exe`, or set `settings.windows_terminal_executable` to its absolute path.
- Bootstrap requests over 16,000 base64url characters are rejected.
- Configuration has one writer at a time and no credential storage.
- Store/unpackaged Windows Terminal discovery, WSL behavior, console Ctrl+C handling, and actual conhost fallback still require a physical Windows 11 verification pass.
