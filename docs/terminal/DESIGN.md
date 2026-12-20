# Terminal design

## Status and scope

P3 core prototype. Terminal provides profile and project-session configuration plus a native launch adapter for Windows 11. It is not a terminal emulator, shell, or replacement for Windows Terminal.

In scope:

- PowerShell, Command Prompt, discovered WSL distributions, and custom console commands.
- Versioned JSON configuration shared by every launch path.
- Named projects containing named sessions. A session stores a profile ID, an absolute working directory, and environment overrides.
- Windows Terminal launch through `wt.exe`, with a conhost-backed console fallback.
- A platform-independent C++17 core, fake-platform Linux tests, and an MSVC compile/test job.

Out of scope:

- Writing a shell, parsing shell scripts, implementing terminal emulation, or forking/modifying Windows Terminal.
- Running commands through `cmd.exe /c`, PowerShell `-Command`, `system`, or another command-string interpreter.
- Tabs, panes, rendering, key bindings, theming, elevating processes, or changing Windows Terminal settings.
- Storing credentials. Environment values are plaintext configuration and must not contain secrets.

## Components

```text
apps/terminal/
  include/terminal/       Public model, configuration, platform, and launch APIs
  src/                    Pure core, JSON/file storage, and Win32 adapter
  tests/                  Linux tests and fake platform
  tools/                  Repeatable MSVC compile-check entry point
```

`terminal_core` has no Windows header or process-creation dependency. `Platform` supplies executable discovery, directory checks, WSL distribution names, the Windows Terminal path, and the bootstrap executable path. Linux tests supply a fake; Windows supplies a Win32 implementation.

`terminal_launcher.exe` contains the Win32 adapter. It has two entry modes:

1. `launch` loads configuration, resolves a project session, and creates the selected host process.
2. `--bootstrap` runs inside a Windows Terminal tab, restores the resolved request, and starts the requested console program attached to that tab's console.

The bootstrap is a process launcher, not a shell. It does not interpret command text.

## Profiles and projects

The default configuration contains:

| ID | Profile | Command | Windows Terminal profile |
| --- | --- | --- | --- |
| `builtin.powershell` | PowerShell | `powershell.exe` | `PowerShell` |
| `builtin.cmd` | Command Prompt | `cmd.exe` | `Command Prompt` |

The Win32 adapter resolves these known executables under the Windows system directory rather than searching a user-writable directory first. Custom commands use `SearchPathW` or an absolute executable path. WSL uses the system `wsl.exe` with `--distribution <name>`; distribution names come from `wsl.exe --list --quiet` and are generated at load time rather than duplicated into saved configuration.

A custom profile stores an argument vector, including the executable as element zero. For example, `["C:\\Tools With Spaces\\tool.exe", "--label", "a value with \"quotes\""]` is data, not a command line to be evaluated. Profile names map to existing Windows Terminal profiles for appearance and defaults; the explicit bootstrap command remains authoritative for the executable and arguments.

Projects have stable unique IDs and an absolute root path. Sessions have stable unique IDs within the project. Both project roots and session working directories must be absolute Windows drive or UNC paths. Relative paths, drive-relative paths such as `C:work`, device paths, and missing directories are rejected. WSL sessions use a Windows path or a `\\wsl$\...`/`\\wsl.localhost\...` UNC path so the same directory rule works in both hosts.

Environment overrides merge in this order, with later values winning case-insensitively:

1. Global `settings.environment`.
2. Profile `environment`.
3. Session `environment`.

## Configuration

The default per-user location is `%LOCALAPPDATA%\LyfeOS\Terminal\config.json`. This is small per-user state, not a shared cache or model artifact. A caller can supply another path explicitly. Writes use a sibling temporary file and atomic replacement; the current format permits one writer at a time.

Example:

```json
{
  "version": 1,
  "settings": {
    "prefer_windows_terminal": true,
    "windows_terminal_executable": "",
    "environment": {
      "PROJECT_NAME": "Example"
    }
  },
  "profiles": [
    {
      "id": "builtin.powershell",
      "name": "PowerShell",
      "kind": "powershell",
      "command": ["powershell.exe"],
      "windows_terminal_profile": "PowerShell",
      "environment": {}
    },
    {
      "id": "builtin.cmd",
      "name": "Command Prompt",
      "kind": "cmd",
      "command": ["cmd.exe"],
      "windows_terminal_profile": "Command Prompt",
      "environment": {}
    },
    {
      "id": "custom.build",
      "name": "Build shell",
      "kind": "custom",
      "command": [
        "C:\\Tools With Spaces\\build-shell.exe",
        "--project",
        "Lyfe OS"
      ],
      "windows_terminal_profile": "",
      "environment": {
        "BUILD_CONFIG": "Debug"
      }
    }
  ],
  "projects": [
    {
      "id": "lyfeos",
      "name": "LyfeOS",
      "root": "D:\\Source Code\\LyfeOS",
      "sessions": [
        {
          "id": "core",
          "name": "Core development",
          "profile_id": "builtin.powershell",
          "working_directory": "D:\\Source Code\\LyfeOS\\apps\\terminal",
          "environment": {
            "BUILD_CONFIG": "RelWithDebInfo"
          }
        }
      ]
    }
  ]
}
```

The parser rejects unsupported versions, unknown fields, duplicate IDs, invalid environment names, malformed JSON, and invalid path shapes instead of silently applying a partial configuration. Serialization is deterministic. Environment names may not be empty, contain `=`, or use the reserved bootstrap variable `TERMINAL_CORE_BOOTSTRAP_V1`.

## Launch behavior

### Windows Terminal

When `prefer_windows_terminal` is true and `wt.exe` is found, the core produces a new-window `new-tab` request with these structured arguments:

```text
--window -1 new-tab
  --profile <optional Windows Terminal profile name>
  --startingDirectory <session working directory>
  --title <session name>
  --inheritEnvironment
  <absolute terminal_launcher.exe path> --bootstrap
```

The launcher starts `wt.exe` directly with `CreateProcessW`. The session environment and a base64url-encoded bootstrap request are placed in that process's environment block. `--inheritEnvironment` carries them into the new tab. The bootstrap removes its private variable, applies the saved overrides, sets the working directory, and starts the requested program with its original argument vector.

Only the fixed bootstrap path and `--bootstrap` occupy Windows Terminal's positional `commandline` field. Arbitrary profile arguments do not pass through that field because Windows Terminal reconstructs it as text and can otherwise alter embedded quotes. Option values and the bootstrap path have Windows Terminal semicolons escaped as `\;`; Windows Terminal removes that escape before use. A new window is requested rather than targeting an arbitrary existing window.

The encoded request is limited to 16,000 ASCII characters to remain below the Windows environment-block limit. Larger sessions fail explicitly instead of being truncated.

### conhost fallback

If Windows Terminal is disabled or not found, the launcher starts the resolved executable directly with `CreateProcessW` and `CREATE_NEW_CONSOLE`. Windows automatically allocates and hosts that console in `conhost.exe`.

`conhost.exe` is not launched as though it were a shell and is not given the profile arguments. The fallback receives the same resolved executable, argument vector, working directory, and environment as the Windows Terminal path.

If Windows Terminal is detected but its process cannot be created, the error is reported; the launcher does not silently run a different host after an arbitrary Windows Terminal failure.

## Path, argument, and injection safety

- Configuration stores raw values, never pre-quoted command lines.
- Every process boundary uses an executable plus an argument vector. Win32 uses `CreateProcessW` with an explicit application name.
- The core implements the MSVC/Windows command-line quoting rules for spaces, tabs, embedded quotes, empty arguments, and backslashes before quotes or closing quotes.
- Shell metacharacters such as `&`, `|`, `^`, `%`, `!`, `$`, backticks, and semicolons remain ordinary argument characters. No command interpreter evaluates them.
- Windows Terminal's separate semicolon command delimiter is escaped independently from Windows process quoting.
- Embedded quotes in arbitrary profile arguments never pass through Windows Terminal's positional command-line reconstruction; they remain inside the encoded bootstrap request.
- NUL and invalid path shapes are rejected. Windows paths containing spaces are supported; embedded quote characters are rejected in path fields because Windows file names cannot contain them.
- Executable discovery results and working directories are validated again before process creation.

## Verification and delivery gates

Linux verification uses a fake platform and real temporary configuration files. Tests cover default and WSL profiles, per-project persistence, environment precedence, host selection, missing resources, spaces, quotes, empty arguments, trailing backslashes, Unicode, shell metacharacters, Windows Terminal semicolons, bootstrap round trips, and Windows quoting round trips.

`tools/msvc-compile-check.bat` configures a Visual Studio 2022 x64 build with warnings as errors, builds the core and Win32 adapter, and runs the same tests. `.github/workflows/terminal.yml` runs both Ubuntu and Windows MSVC jobs.

A physical Windows 11 pass remains required before UI integration: verify Store and unpackaged Windows Terminal discovery, PowerShell/cmd/WSL launch, environment inheritance, paths containing semicolons and spaces, embedded-quote arguments, Ctrl+C behavior, and conhost fallback. No physical Windows result or performance benchmark is claimed by the headless core tests. Future UI work must separately satisfy keyboard, screen-reader, DPI, contrast, reduced-motion, and focus behavior gates.

## References

- [Windows Terminal command-line arguments](https://learn.microsoft.com/en-us/windows/terminal/command-line-arguments)
- [Windows Terminal general profile settings](https://learn.microsoft.com/en-us/windows/terminal/customize-settings/profile-general)
- [Windows Terminal advanced profile settings](https://learn.microsoft.com/en-us/windows/terminal/customize-settings/profile-advanced)
- [Windows Terminal FAQ: conhost behavior](https://learn.microsoft.com/en-us/windows/terminal/faq)
