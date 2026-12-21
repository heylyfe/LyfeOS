# Terminal design

## Status and scope

P3 core prototype. Terminal provides profile and project-session configuration plus a native launch adapter for Windows 11. It is not a terminal emulator, shell, or replacement for Windows Terminal.

In scope:

- PowerShell, Command Prompt, discovered WSL distributions, and custom console commands.
- Versioned JSON configuration shared by every launch path.
- Named projects containing named sessions. A session stores a profile ID, an absolute working directory, and environment overrides; an optional startup session supports one-call project opening.
- Read-only import of existing Windows Terminal profiles into new custom profiles and an imported project.
- A capped, explicitly clearable recent-session list and injectable launch-timing hooks.
- Windows Terminal launch through `wt.exe`, with a conhost-backed console fallback, plus optional WezTerm or Alacritty hosts.
- A command-palette model that lists and fuzzy-filters launch and scrollback actions.
- Saved per-project layouts (tabs and split panes) opened in one Windows Terminal window.
- Local, capped, redacted command/output history with search and next-command prediction.
- A warn-and-ask safety check for risky commands, applied to predictions and agent suggestions.
- A quick agent pane and an error explainer over the existing agent helper, with a default-disabled, explicitly confirmed Win32 `AgentRunner` and local LFM first.
- An optional text-only startup line.
- An explicit-trigger agent-helper core with selectable/redacted context, headless provider argv, local provider entries, and metadata-only logs.
- A platform-independent C++17 core, fake-platform Linux tests, and an MSVC compile/test job.

Out of scope:

- Writing a shell, parsing shell scripts, implementing terminal emulation, or forking/modifying Windows Terminal.
- Running commands through `cmd.exe /c`, PowerShell `-Command`, `system`, or another command-string interpreter.
- Drawing tabs or panes ourselves, rendering, key bindings, theming, elevating processes, or changing Windows Terminal settings. Layouts only ask Windows Terminal to open its own tabs and panes.
- Direct network access in the core, automatic execution of suggested commands, or unattended context disclosure. Provider software may have its own network and tool permissions, which must be separately confined.
- Storing credentials. Environment values are plaintext configuration and must not contain secrets.

## Components

```text
apps/terminal/
  include/terminal/       Public model, configuration, platform, and launch APIs
  src/                    Pure core, JSON/file storage, config tool, and Win32 adapter
  examples/               Owner configuration template
  tests/                  Linux tests, fake platform, fixtures, and owner probe
  tools/                  Repeatable MSVC compile-check entry point
```

The platform-independent launch, import, history, timing, scrollback, and agent-preparation logic has no process-creation or network dependency. `Platform` supplies executable discovery, directory checks, WSL distribution names, inherited environment lookup, the Windows Terminal path, and the bootstrap executable path. Linux tests supply a fake; Windows supplies a Win32 implementation. Configuration storage uses `MoveFileExW` only in its `_WIN32` file-replacement branch. Session and agent process creation, and clipboard access, remain in Win32 adapters.

`terminal_config` is a cross-platform offline validator. It checks syntax, schema, and session references without launching processes or claiming that machine-local paths and programs exist.

`terminal_launcher.exe` contains the Win32 adapters:

1. `launch`, `open`, and `layout` resolve saved sessions and create the selected host process.
2. `agent-ask` and `agent-explain` require `runner_enabled=true` and `--confirm` on every invocation before starting a provider.
3. `copy-last-output` copies the newest captured output to the Windows clipboard as UTF-8.
4. `--bootstrap` runs inside a host tab, restores the resolved request, and starts the requested console program attached to that tab's console.

The bootstrap is a process launcher, not a shell. It does not interpret command text.

## Profiles and projects

The default configuration contains:

| ID | Profile | Command | Windows Terminal profile |
| --- | --- | --- | --- |
| `builtin.powershell` | PowerShell | `powershell.exe` | `Windows PowerShell` |
| `builtin.cmd` | Command Prompt | `cmd.exe` | `Command Prompt` |

The Win32 adapter resolves these known executables under the Windows system directory rather than searching a user-writable directory first. Custom commands use `SearchPathW` or an absolute executable path. WSL uses the system `wsl.exe` with `--distribution <name>` and an explicit `--cd <working-directory>`; distribution names come from `wsl.exe --list --quiet` and are generated at load time rather than duplicated into saved configuration. Discovery reads stdout separately from stderr and drains the pipe while the process runs.

A custom profile stores an argument vector, including the executable as element zero. For example, `["C:\\Tools With Spaces\\tool.exe", "--label", "a value with \"quotes\""]` is data, not a command line to be evaluated. Profile names map to existing Windows Terminal profiles for appearance and defaults; the explicit bootstrap command remains authoritative for the executable and arguments.

Projects have stable unique IDs and an absolute root path. Sessions have stable unique IDs within the project. Both project roots and session working directories must be absolute Windows drive or UNC paths. Relative paths, drive-relative paths such as `C:work`, device paths, and missing directories are rejected. WSL sessions use a Windows path or a `\\wsl$\...`/`\\wsl.localhost\...` UNC path so the same directory rule works in both hosts.

`startup_session_id` is optional and must reference a session in the same project. `open_project()` resolves that session's profile, absolute executable, argv, working directory, and merged environment in one call. It never chooses an arbitrary default shell; a missing startup ID fails explicitly. `Launcher::open_project()` then applies the same host selection as an explicit `launch`.

Environment overrides merge in this order, with later values winning case-insensitively:

1. Global `settings.environment`.
2. Profile `environment`.
3. Session `environment`.

Environment names are ASCII so the core's case-insensitive merge has deterministic behavior. WSL sessions additionally require names matching `[A-Za-z_][A-Za-z0-9_]*`. The planner appends those names to `WSLENV`, preserving existing entries and flags and suppressing duplicates case-insensitively. Values never become `WSLENV` syntax. This is required because arbitrary Windows environment variables do not reach Linux by default.

## Configuration

`%LOCALAPPDATA%\LyfeOS\Terminal\config.json` is the documented per-user example, not an implicit default; every CLI caller supplies `--config` explicitly. This is small per-user state, not a shared cache or model artifact. Writes use a sibling temporary file and atomic replacement; the current format permits one writer at a time.

Example:

```json
{
  "version": 1,
  "settings": {
    "prefer_windows_terminal": true,
    "windows_terminal_executable": "",
    "host": "auto",
    "host_executable": "",
    "startup_line": "off",
    "environment": {
      "PROJECT_NAME": "Example"
    },
    "recent_session_limit": 20
  },
  "profiles": [
    {
      "id": "builtin.powershell",
      "name": "PowerShell",
      "kind": "powershell",
      "command": ["powershell.exe"],
      "windows_terminal_profile": "Windows PowerShell",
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
      "startup_session_id": "core",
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
  ],
  "recent_sessions": [],
  "agent_helper": {
    "selected_provider": "",
    "providers": []
  }
}
```

The parser accepts one leading UTF-8 BOM and rejects unsupported versions, unknown fields, duplicate IDs, dangling non-WSL profile references, invalid environment names, malformed JSON, and invalid path shapes instead of silently applying a partial configuration. WSL references are checked against discovered distributions only at launch. Serialization is deterministic and omits the BOM. Environment names may not be empty, contain `=`, use non-ASCII characters, or use the reserved bootstrap variable `TERMINAL_CORE_BOOTSTRAP_V1`. IDs are unique and resolved case-insensitively. `recent_session_limit` must be an integer from 0 through 100 before conversion to `size_t`; agent provider IDs and `selected_provider` references are validated, and disabled providers may have an empty executable.

## Project startup sessions

Set a project's `startup_session_id` to one of its session IDs, then run:

```text
terminal_launcher.exe open --config <path> --project <id>
```

The Linux-testable `open_project()` resolver returns the saved shell argv, working directory, and environment together. The Win32 `open` command turns that result into the normal Windows Terminal or conhost launch plan. It does not infer a shell from the project contents.

## Read-only Windows Terminal import

`terminal_config import-wt` reads an existing settings file and writes only the separately supplied destination:

```text
terminal_config import-wt --source <settings.json> --config <destination.json> --project-root <absolute-Windows-path> [--include-hidden]
```

The source is opened read-only and limited to 1 MiB. JSONC comments and trailing commas are accepted. The CLI rejects the same source/destination file, including equivalent existing files, and comparison failures fail closed. The import API itself only returns a new `Configuration`; it never saves the source.

Only `profiles.list` is imported. Entries with a `source` field are treated as dynamic and skipped. Hidden entries, duplicates, entries without a usable `commandline`, invalid command lines, and non-absolute `startingDirectory` values are skipped with warnings; `--include-hidden` overrides only the hidden-entry rule. Imported profiles use kind `custom`, IDs `wt:<guid>`, parsed argv rather than a shell string, the original Windows Terminal profile name, and valid environment/starting-directory values. Unexpanded `%...%` command-line values produce a review warning. Valid entries are placed in a new `wt-import` project whose first session is the explicit startup session. The destination must not already contain conflicting IDs. Real Windows Terminal settings have not been imported on a physical Windows PC; review the report and destination before launching anything.

## Recent sessions

Recent entries are most-recent-first and deduplicated case-insensitively by project/session ID. The default cap is 20, configurable from 0 through 100; zero disables history. The Win32 launcher records an entry only after host process creation succeeds. If the subsequent history save fails, it warns that the process started but history was not saved, rather than suggesting a duplicate launch. This records host creation, not proof that the shell initialized successfully.

```text
terminal_config recent --config <path>
terminal_config clear-recent --config <path>
```

`recent` prints `project/session` IDs and a count. `clear-recent` explicitly empties the list and saves the same validated configuration format.

## Launch-timing hooks

`LaunchTimer` uses `steady_clock`, accepts injectable time points and an optional sink, rejects non-monotonic marks, and reports microseconds since start and since the previous mark. Tests use deterministic time points; there are no sleeps, thresholds, scores, or performance claims.

The Win32 adapter emits CSV to stderr only when `TERMINAL_BENCHMARK=1`:

```text
event,since_start_us,since_previous_us
```

The parent can mark `config_loaded`, `session_resolved`, `host_process_created`, and `recent_session_saved`. A Windows Terminal bootstrap child can separately mark `bootstrap_decoded`, `bootstrap_ready`, `child_process_created`, and `child_process_exited` in its own console. Parent and child timers are not an end-to-end measurement, and conhost launch has no bootstrap-child marks. Physical Windows timing remains unexecuted.

## Agent helper

The [agent-helper design](AGENT-HELPER.md) records provider research and the complete security boundary. The core has an `AgentProvider` trait, disabled-by-default configuration entries for Claude Code, Codex, Gemini CLI, aider, local LFM, and local JARVIS, selectable context, best-effort redaction, a 12,000-byte prompt cap, a 200-line output cap, and capped JSONL metadata logs. It prepares argv and logs metadata only; it has no network or process-execution method. Nothing is sent by this core, no cloud is mandatory, and suggested commands are never executed.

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

The encoded request is limited to 16,000 ASCII characters, leaving headroom for ordinary parent variables. The Win32 adapter also measures the complete UTF-16 environment block and rejects it above the 32,767-character system limit; larger sessions fail explicitly instead of being truncated or relying on a generic process-creation error.

### conhost fallback

If Windows Terminal is disabled or not found, the launcher starts the resolved executable directly with `CreateProcessW` and `CREATE_NEW_CONSOLE`. Windows automatically allocates and hosts that console in `conhost.exe`.

`conhost.exe` is not launched as though it were a shell and is not given the profile arguments. The fallback receives the same resolved executable, argument vector, working directory, and environment as the Windows Terminal path.

If Windows Terminal is detected but its process cannot be created, the error is reported; the launcher does not silently run a different host after an arbitrary Windows Terminal failure.

### WezTerm and Alacritty

`settings.host` (`auto`, `wezterm`, `alacritty`) selects the host; `auto` keeps the behavior above. An explicit host is resolved through `find_executable` (`wezterm.exe`, `alacritty.exe`, or `settings.host_executable`), must be absolute, and fails with `host_not_found` instead of falling back. The process environment carries the session environment plus the same bootstrap request as the Windows Terminal path, and the host receives only fixed arguments:

```text
wezterm.exe start --always-new-process --cwd <working directory> -- <launcher> --bootstrap
alacritty.exe --working-directory <working directory> --title <session name> -e <launcher> --bootstrap
```

`--always-new-process` stops an already-running WezTerm GUI from spawning the tab with its own environment, which would lose the bootstrap request. Alacritty's Windows PTY code appends the program to the command line without quoting ([alacritty_terminal `tty/windows/mod.rs`](https://github.com/alacritty/alacritty/blob/master/alacritty_terminal/src/tty/windows/mod.rs), read 2026-12-20, Apache-2.0, no code copied), so both hosts reject a launcher path containing spaces, tabs, or quotes with `bootstrap_path_needs_quoting`. Arbitrary session arguments never pass through either host's command-line rebuilding. Neither host is bundled, linked, or installed by LyfeOS. Ideas come from the comparison in PR #53 (`docs/terminal/ALTERNATIVES.md`).

### WSL resolution

Both hosts receive the same resolved `wsl.exe --distribution <name> --cd <working-directory>` vector and environment overrides. The explicit `--cd` avoids relying on Windows Terminal or the parent process to infer the Linux directory. The planner constructs `WSLENV` so saved variables reach Linux; existing user entries and translation flags are retained. Non-WSL profiles do not gain or lose `WSLENV` entries in the core plan, and the Win32 environment merge preserves unrelated parent variables.

## Command palette

`palette_entries()` builds actions from configuration: valid recent sessions first, then `Open <project>` for projects with a startup session, remaining sessions, and finally **Copy last output** and **Search scrollback**. `filter_palette()` lowercases ASCII, splits the query on whitespace, and keeps entries where every word matches the label or `project/session` IDs. A word scores 3 for a word-start substring, 2 for any substring, 1 for letters in order; ties keep the original order, and an optional limit caps results. The model only lists entries; host adapters execute them. `terminal_config palette --config <path> [--query <text>]` prints the result.

## Scrollback actions

`copy_last_output()` finds the newest history entry with a nonempty `output_tail`, joins its lines with newlines, and fails rather than returning an empty or over-cap result (64 KiB default). `search_scrollback()` searches the command and each output line independently, case-insensitively, with every query word required in the same line. Results are newest-entry first and capped at 100; blank queries and invalid limits fail closed. Both reuse the redacted, size-capped `CommandHistory` file rather than creating a second store.

`terminal_config copy-last-output --history <path>` prints the copy text for verification. `terminal_launcher.exe copy-last-output --history <path>` instead writes it to the clipboard as `CF_UTF8` and reports only the byte count. `terminal_config search-scrollback --history <path> --query <text>` prints `entry:line`, the matching text, and a count. None of these commands executes copied or suggested text.

## Layouts

A project may hold `layouts`. Each layout lists 1 to 8 panes as `{session_id, placement, size_percent}`; `placement` is `tab`, `right` (vertical split), or `down` (horizontal split), the first pane must be a tab, and `size_percent` (10-90) is allowed only on splits. Example:

```json
"layouts": [
  { "id": "dev", "name": "Dev", "panes": [
    { "session_id": "core", "placement": "tab" },
    { "session_id": "tests", "placement": "right", "size_percent": 40 }
  ] }
]
```

`make_layout_plan()` resolves every pane exactly like a single session and builds one `wt.exe` argument vector: `--window -1 new-tab ... ; split-pane -V|-H [--size 0.NN] ... ; ...`. The `;` delimiter is a separate, deliberately unescaped argument; every other value keeps the existing `\;` escaping. Pane *N* runs `<launcher> --bootstrap N` and reads its own request from `TERMINAL_CORE_BOOTSTRAP_V1_N`. Every name with the `TERMINAL_CORE_BOOTSTRAP_V1` prefix is reserved, and each bootstrap removes every pane's variable before starting its program. Requests are capped at 24,000 characters in total to stay under the Windows environment-block limit. Layouts need host `auto` with Windows Terminal found; other hosts fail with `layout_requires_windows_terminal` instead of opening a partial layout. Run with `terminal_launcher.exe layout --config <path> --project <id> --layout <id>`.

## Command history and prediction

`CommandHistory` stores `{command, working_directory, project_id, exit_code, output_tail, time}` locally. A command typed with a leading space is not stored. Text is capped (4 KiB command, last 50 output lines of 1 KiB each) and passed through `redact_secrets` before it is kept, so the file never holds what the redactor catches. The newest 5,000 entries are kept. `search()` returns newest first where every query word appears in the command or output. Storage is JSON lines written atomically (`save_history`, `load_history`); a corrupt line fails loudly instead of being dropped.

`predict_commands()` suggests up to three next commands from successful entries only: commands that followed the previous command score highest (more in the same project), then frequent project commands, newest first on ties, filtered by the typed prefix. Every prediction carries safety warnings. Predictions are text; nothing runs them.

CLI (local files only): `history-add`, `history-search`, `predict`, `check-command`. Recording from a shell is opt-in through a prompt hook (owner test section 17); the core does not capture terminal output itself.

## Safety check

`check_command()` matches case-insensitive patterns for recursive delete, disk format or wipe, a download piped into a shell, registry deletion, Defender/firewall/boot changes, destructive Git, recursive ownership or permission changes, shutdown, and encoded PowerShell. It returns warnings (`danger` or `caution`) and never blocks: the caller shows them and asks. It is a pattern check, not a parser, so it can miss obfuscated commands and can warn on harmless text that mentions a keyword.

## Agent pane and error explainer

`AgentPane` wraps the existing `AgentHelper` (explicit trigger, context selection, redaction, 12,000-byte prompt cap, metadata log). `ask()` adds a fixed instruction asking for `$ `-prefixed commands. `explain_error()` sends the failed command, exit code, and up to 40 output lines, and refuses entries that did not fail. Replies are capped at 16,000 bytes, redacted, and split into text plus at most 5 copy-only suggestions, each safety-checked. The transcript keeps the last 20 turns. `local_agent_provider()` picks an enabled `local-lfm`, then `local-jarvis`, and never falls back to a cloud provider; `selected_agent_provider()` uses `agent_helper.selected_provider`. Both selectors return no provider while `agent_helper.runner_enabled` is false (the default).

`AgentRunner::run()` independently requires a fresh `user_confirmed=true` and an enabled runner before calling the implementation. `AgentPane` applies the same gates before preparing or logging a call. `Win32AgentRunner` defaults to disabled and accepts only an absolute executable plus argv, quoted with the existing Windows rules and passed directly to `CreateProcessW`; no shell or command string interpreter is used. Stdin is `NUL`. Stdout and stderr are drained separately with default caps of 65,536 and 16,384 bytes. A timeout (60 seconds by default), output overflow, or `request_stop()` terminates a kill-on-close job containing the provider process. The console adapter maps Ctrl+C/Ctrl+Break to `request_stop()`.

`terminal_launcher.exe agent-ask --config <path> --log <path> --query <text> --confirm` uses the first local provider, LFM first. `agent-explain` additionally requires `--history <path>` and selects the newest failed entry. `--provider`, `--timeout-ms`, and `--output-cap` are explicit per-invocation overrides. Replies and `$ ` suggestions are printed only for the user to copy.

Prepared and outcome JSONL entries contain provider name, context-selection flags, prompt/reply byte counts, redaction count, confirmation/process flags, event, exit code, and timeout state. They never contain the question, prompt, command/output content, working directory, environment, argv, stderr, or reply. A prepared-log failure prevents execution; an outcome-log failure prevents the reply from being returned. **The Win32 runner and real providers have not run on Windows here.**

`redact_secrets` now bounds the identifier parts of its key/flag patterns to 48 characters. Before, one 16,000-character line took about 50 seconds to redact on the Linux test machine because of regex backtracking; it now takes well under a second.

## Startup line

`settings.startup_line` is `off` (default), `unicode`, or `ascii`. When on, the bootstrap request carries one original line, written to the console before the program starts, for example `◇ 冬の夜 · LyfeOS ▸ Core · frost on the pine` or `<> fuyu no yoru . LyfeOS > Core . frost on the pine`. Season and time of day come from local time; a tiny `=^..^=` appears on days of the year divisible by 29. It is text only, one line, at most 512 bytes, best-effort (a write failure never stops the session), and absent on the conhost path, which has no bootstrap.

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

Linux verification uses a fake platform and real temporary configuration files. Tests cover default and WSL profiles, per-project persistence, repeated replacement, BOM input, environment precedence, WSL `--cd` and `WSLENV`, host selection, missing resources, spaces, quotes, empty arguments, trailing backslashes, Unicode, shell metacharacters, Windows Terminal semicolons, bootstrap round trips, and exhaustive short Windows quoting round trips. Extension tests cover startup resolution, JSONC/read-only import, dynamic/hidden profile skipping, recent-list caps/clearing, and deterministic timing. Agent tests cover argv, explicit triggers, context selection, redaction, size limits, metadata-only logs, and provider configuration. Host/palette tests cover WezTerm and Alacritty argv, bootstrap round trips through those hosts, missing/relative host executables, launcher paths that would need quoting, host configuration round trips and legacy files, palette ordering, deduplication, stale recent entries, word-start ranking, multi-word and fuzzy matching, and limits. Picks tests cover layout argv and per-pane bootstrap requests, layout validation and size limits, reserved bootstrap prefixes, safety rules on risky and harmless commands, history redaction, caps, search and persistence, prediction ranking, agent reply parsing, LFM-first local selection, default-disabled/per-call runner gates, the agent pane and explainer with a fake runner, and startup lines. Scrollback tests cover newest-output copy, redaction preservation, byte caps, line-level multiword search, ordering, and result limits. The ten-test CTest suite also exercises the offline validator, CLI import source-hash preservation, same-file rejection, recent display/clearing, palette ranking and utility actions, copy/search output, and accepted/rejected outputs.

`tools/msvc-compile-check.bat` configures a Visual Studio 2022 x64 build with warnings as errors and UTF-8 source/execution encoding. It builds the core, config tool, Win32 adapters, all test executables, the owner probe, and the owner-driven agent provider probe (which is not added to CTest). `.github/workflows/terminal.yml` runs Ubuntu and matching `windows-2022` MSVC jobs. Compilation does not prove runtime integration.

The [owner test checklist](OWNER-TEST.md) provides exact physical Windows 11 steps and expected results for Store/unpackaged Windows Terminal discovery, PowerShell/cmd/WSL launch, environment inheritance, paths containing semicolons and spaces, embedded-quote arguments, conhost fallback, project opening, recent history, read-only import, opt-in timing output, scrollback/clipboard actions, and default-disabled/confirmed agent execution with a fake local provider. **Nothing in this change has run on Windows.** No physical Windows result, Ctrl+C result, real agent CLI/LFM result, clipboard result, or performance benchmark is claimed by Linux tests. Future UI work must separately satisfy keyboard, screen-reader, DPI, contrast, reduced-motion, and focus behavior gates.

## References

- [Windows Terminal command-line arguments](https://learn.microsoft.com/en-us/windows/terminal/command-line-arguments)
- [Windows Terminal general profile settings](https://learn.microsoft.com/en-us/windows/terminal/customize-settings/profile-general)
- [Windows Terminal advanced profile settings](https://learn.microsoft.com/en-us/windows/terminal/customize-settings/profile-advanced)
- [Windows Terminal FAQ: conhost behavior](https://learn.microsoft.com/en-us/windows/terminal/faq)
- [WSL interop and WSLENV](https://learn.microsoft.com/en-us/windows/dev-environment/wsl-interop)
- [WSL basic commands, including --cd](https://learn.microsoft.com/en-us/windows/wsl/basic-commands)
