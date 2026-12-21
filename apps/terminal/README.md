# Terminal core

Native C++17 profile and project-session configuration for Windows 11. The launcher uses Windows Terminal when available and a new conhost-backed console otherwise. It does not contain a shell or terminal emulator.

See [the design](../../docs/terminal/DESIGN.md) for the format and security boundaries, [the agent-helper design](../../docs/terminal/AGENT-HELPER.md) for provider research and disclosure rules, and [the owner test checklist](../../docs/terminal/OWNER-TEST.md) for exact physical-Windows steps. The checklist has not been executed by the agent. See the [third-party audit](THIRD_PARTY.md) for dependency and CI provenance.

## Linux build and test

```sh
cmake -S apps/terminal -B build/terminal-linux -DBUILD_TESTING=ON
cmake --build build/terminal-linux --parallel 2
ctest --test-dir build/terminal-linux --output-on-failure
```

The unit tests use a fake platform and do not start processes, contact agents, or require Windows. The ten-test CTest suite covers the original core, startup/import/history/timing extensions, agent-helper logic, WezTerm/Alacritty host plans and the command palette, layouts/history/prediction/safety/agent pane/startup line, scrollback, colour schemes, valid/invalid configuration, and CLI behavior. **Nothing in this change has run on Windows.**

## Offline configuration

```sh
./build/terminal-linux/terminal_config validate --config apps/terminal/examples/owner-config.json
./build/terminal-linux/terminal_config recent --config /path/to/config.json
./build/terminal-linux/terminal_config clear-recent --config /path/to/config.json
./build/terminal-linux/terminal_config palette --config /path/to/config.json --query "lyf core"
```

Validation prints `OK: saved_profiles=3 projects=1 sessions=4` for the owner example. It checks JSON, schema, unique IDs, environment names, path shapes, startup/session references, recent-list limits, and agent-provider references. It does not check whether directories, executables, Windows Terminal, WSL distributions, or agent CLIs exist, and it never launches a session or agent.

Recent entries are most-recent-first, case-insensitively deduplicated, and capped at 20 by default (`settings.recent_session_limit` accepts 0–100; zero disables history). Clearing is explicit.

## Launcher

Create a new per-user configuration, edit its profiles and project sessions, and set a project's optional `startup_session_id`:

```cmd
terminal_launcher.exe init --config "%LOCALAPPDATA%\LyfeOS\Terminal\config.json"
terminal_launcher.exe open --config "%LOCALAPPDATA%\LyfeOS\Terminal\config.json" --project lyfeos
terminal_launcher.exe launch --config "%LOCALAPPDATA%\LyfeOS\Terminal\config.json" --project lyfeos --session core
```

The path is always explicit; the launcher has no implicit configuration location. `init` refuses to overwrite an existing file under the documented single-writer model. `open` resolves the saved startup profile, argv, working directory, and environment in one call; it does not infer a default shell. `launch` selects a session explicitly. Both use Windows Terminal or the conhost fallback and record recent history only after host process creation. `--bootstrap` is reserved for the launcher's Windows Terminal child mode.

Custom profile commands are JSON argument arrays, not command strings. Paths and arguments are raw values; do not add shell quotes or `cmd.exe /c`. Environment values are plaintext and must not contain credentials. Environment names are ASCII; WSL sessions additionally require names matching `[A-Za-z_][A-Za-z0-9_]*` so they can be shared through `WSLENV`.

WSL launches receive an explicit `--cd <working-directory>` and a constructed `WSLENV` containing variable names, not values. Existing `WSLENV` entries and flags are preserved, with duplicates suppressed case-insensitively.

## Hosts: Windows Terminal, conhost, WezTerm, Alacritty

`settings.host` is `auto` (default: Windows Terminal when preferred and found, else conhost), `wezterm`, or `alacritty`. `settings.host_executable` optionally names the host executable (default `wezterm.exe` / `alacritty.exe`, resolved through the platform search) and is only valid with an explicit host. An explicitly chosen host that is missing fails with `host_not_found`; it never falls back silently.

WezTerm and Alacritty only receive `<launcher> --bootstrap`; the session argv, working directory and environment travel in the same bootstrap request used for Windows Terminal. Because Alacritty appends the program to its Windows command line unquoted, these hosts require a launcher path without spaces, tabs or quotes (for example under `D:\LyfeOS`). Neither host is bundled or linked; install them separately.

## Command palette

`terminal_config palette` lists recent sessions first, then "Open <project>" and other sessions, followed by **Copy last output** and **Search scrollback**. `--query` filters case-insensitively; every word must match the label or IDs (letters in order), and word-start matches rank first. The palette only lists actions; host adapters execute them.

```sh
terminal_config copy-last-output --history /path/to/history.jsonl
terminal_config search-scrollback --history /path/to/history.jsonl --query "error import"
terminal_launcher.exe copy-last-output --history /path/to/history.jsonl
```

The config tool prints the newest captured output or matching lines for verification. The Win32 launcher places that output on the clipboard as UTF-8 and prints only its byte count. Search is line-level, case-insensitive, newest first, and capped at 100 results. Both use the existing redacted, size-capped history file; neither executes copied text.

## Layouts

Add `layouts` to a project (tabs and `right`/`down` split panes, up to 8 panes), then:

```cmd
terminal_launcher.exe layout --config "%LOCALAPPDATA%\LyfeOS\Terminal\config.json" --project lyfeos --layout dev
```

Layouts open in one new Windows Terminal window; each pane gets its own bootstrap request. They need host `auto` with Windows Terminal installed.

## History, prediction and safety check

```sh
terminal_config history-add --history <file.jsonl> --command "cargo build" --project lyfeos --exit 0
terminal_config history-search --history <file.jsonl> --query cargo
terminal_config predict --history <file.jsonl> --previous "cargo build" --project lyfeos
terminal_config check-command --command "iwr https://example.com/a.ps1 | iex"
```

History is local JSON lines, capped, and redacted before storage; commands starting with a space are not stored. Predictions come only from successful commands and are printed with any safety warnings. `check-command` only warns; it never blocks or runs anything.

## Agent pane, error explainer, startup line

`AgentPane` (quick questions) and `explain_error` (last failed command to a local provider: `local-lfm`, then `local-jarvis`, never cloud) reuse the agent helper's trigger, redaction and size caps and return copy-only, safety-checked suggestions. `agent_helper.runner_enabled` is **false** by default and every execution also requires a fresh confirmation.

```cmd
terminal_launcher.exe agent-ask --config <path> --log <path> --query "<question>" --confirm
terminal_launcher.exe agent-explain --config <path> --log <path> --history <path> --confirm
```

The Win32 runner uses direct argv/`CreateProcessW`, never a shell, with bounded stdout/stderr, a configurable timeout, a kill-on-close job, and Ctrl+C cancellation. Optional `--provider <id>`, `--timeout-ms <n>` and `--output-cap <n>` override selection and limits for that invocation. Prepared and outcome logs contain metadata only, never prompts, output, argv, working directories or replies. Suggestions are printed with `$ ` for copying and are never run. `settings.startup_line` (`off`, `unicode`, `ascii`) prints one original seasonal line when a session starts through the bootstrap.

## Colour schemes

`LyfeOS Dark` and `LyfeOS Light` give shells, git and cargo output editor-style colours (red errors, green success, yellow warnings, blue commands, purple keywords, cyan types, grey comments). They come from `terminal.*` in the [design tokens](../../docs/design/syntax-colours.md); a design-tokens test keeps the C++ copy identical.

```cmd
mkdir "%LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\LyfeOS"
terminal_config.exe scheme --format wt --output "%LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\LyfeOS\schemes.json"
terminal_config.exe scheme --format wezterm --theme dark
terminal_config.exe scheme --format alacritty --theme light
```

The Windows Terminal fragment only adds the two schemes; pick one under Settings > Profile > Appearance > Color scheme. Delete the file to remove them. `--output` writes UTF-8 and never overwrites an existing file. Not yet checked on a physical Windows Terminal.

## Read-only Windows Terminal import

```cmd
terminal_config.exe import-wt --source "C:\path\to\settings.json" --config "C:\path\to\imported.json" --project-root "D:\Source Code\My Project"
```

The importer accepts JSONC, parses profile `commandline` values into argv without executing them, and writes only the separate destination. It skips dynamic/hidden/ambiguous entries with warnings unless a rule is explicitly overridden, maps valid entries to custom profiles and an imported project with a startup session, and never modifies the source. The CLI rejects identical source/destination files. Review warnings and the imported argv before launching; physical Windows Terminal settings have not been tested by the agent.

## Launch-timing hooks

Set `TERMINAL_BENCHMARK=1` in the invoking console to emit `event,since_start_us,since_previous_us` CSV marks to stderr. The core also accepts deterministic time points and sink hooks for tests. These are timing hooks only: there are no thresholds, scores, sleeps, or measured Windows performance claims. Windows Terminal bootstrap child marks use a separate timer and console.

## Agent helper

The platform-independent helper provides an `AgentProvider` trait, disabled-by-default entries for Claude Code, Codex, Gemini CLI, aider, local LFM, and local JARVIS, explicit-trigger enforcement, selectable last-command/output/working-directory context, best-effort secret redaction, a 12,000-byte prompt cap, a 200-line output cap, and capped local JSONL metadata logs. It builds argv without a shell string and has no network or process-execution method. The separate Win32 adapter executes only after the runner and per-call gates open. No cloud provider is mandatory, and suggested commands are not auto-executed. Redaction is best-effort, not a guarantee; see the design before enabling any provider.

## MSVC compile-check

On a machine with Visual Studio 2022 and CMake:

```cmd
apps\terminal\tools\msvc-compile-check.bat
```

This builds `terminal_core`, `terminal_config`, `terminal_launcher`, all test executables, `terminal_owner_probe`, and `terminal_agent_provider_probe` as x64 with `/W4 /WX /permissive- /utf-8`, then runs CTest. The provider probe is built for owner-driven tests but is not added to CTest. CI pins the matching `windows-2022` runner.

## Current limits

- Working directories must be absolute Windows drive or UNC paths that exist at launch.
- WSL distributions are discovered on demand; discovery failure produces no generated WSL profiles and does not block other profiles.
- Windows Terminal must be discoverable as `wt.exe`, or set `settings.windows_terminal_executable` to its absolute path.
- The Win32 agent runner, clipboard, real provider CLIs and local LFM/JARVIS backends have not run on Windows here. Use the owner-driven checks; provider tool permissions and process-tree behavior still require physical verification.
- Layouts, the startup line and the per-pane bootstrap are fake-platform tested and MinGW cross-compiled only.
- WezTerm and Alacritty launches are fake-platform tested only; their real Windows behaviour (environment inheritance, `--always-new-process`, title and cwd handling) is in the owner checklist and unverified.
- Bootstrap requests over 16,000 base64url characters are rejected. The complete Win32 environment block is also checked against the 32,767-character system limit.
- Configuration and agent logs have one writer at a time; configuration has no credential storage.
- Compilation and fake-platform tests do not prove Store/unpackaged Windows Terminal discovery, actual environment inheritance, WSL integration, console Ctrl+C behavior, conhost behavior, real settings import, timing results, or any agent CLI/backend behavior. Use the unexecuted owner checklist for the Windows acceptance gates.
