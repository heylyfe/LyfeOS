# Terminal owner test checklist

Status: **nothing in this change has run on Windows**. Every result below is an expected result, not an observation. Run on a Windows 11 PC and record the actual result. Stop at the first mismatch and report the command, expected result, and actual result; do not change OS, Defender, WSL, or Windows Terminal settings to make a test pass.

## 1. Prerequisites and build

Required: Visual Studio 2022 with the C++ workload, CMake, and the repository at any path. Windows Terminal and one WSL distribution are optional; mark their cases blocked if absent rather than installing anything during this test.

From the repository root in PowerShell:

```powershell
apps\terminal\tools\msvc-compile-check.bat
$root = (Get-Location).Path
$build = Join-Path $root 'build\terminal-msvc\Debug'
$launcher = Join-Path $build 'terminal_launcher.exe'
$configTool = Join-Path $build 'terminal_config.exe'
```

Expected:

- `terminal_core`, `terminal_config`, `terminal_tests`, `terminal_extension_tests`, `terminal_agent_tests`, `terminal_host_palette_tests`, `terminal_picks_tests`, `terminal_scrollback_tests`, `terminal_launcher`, `terminal_owner_probe`, and `terminal_agent_provider_probe` compile with MSVC `/W4 /WX`.
- CTest reports `100% tests passed, 0 tests failed out of 10`. The agent provider probe is built but not run by CTest.
- `$launcher`, `$configTool`, `$build\terminal_owner_probe.exe`, and `$build\terminal_agent_provider_probe.exe` exist.

Actual: ______  Result: ______

## 2. Create isolated test inputs

```powershell
$testRoot = 'D:\Terminal Owner Tests'
$project = 'D:\Terminal Owner Tests\project ; one'
New-Item -ItemType Directory -Force -Path $project | Out-Null
Copy-Item (Join-Path $build 'terminal_owner_probe.exe') (Join-Path $testRoot 'terminal_owner_probe.exe') -Force
$config = Join-Path $env:LOCALAPPDATA 'LyfeOS\Terminal\owner-config.json'
New-Item -ItemType Directory -Force -Path (Split-Path $config) | Out-Null
Copy-Item (Join-Path $root 'apps\terminal\examples\owner-config.json') $config -Force
```

If `D:` is unavailable, use another existing drive and replace `D:` consistently in the configuration’s project root, every non-WSL working directory, and the probe executable path.

Expected: the project directory with spaces and a semicolon exists, the probe is at `D:\Terminal Owner Tests\terminal_owner_probe.exe`, and the copied configuration is `%LOCALAPPDATA%\LyfeOS\Terminal\owner-config.json`.

Actual: ______  Result: ______

## 3. Select the installed WSL distribution

Skip this section and mark both WSL cases blocked if `wsl.exe` or a distribution is unavailable.

```powershell
wsl.exe --list --quiet
```

Expected: at least one distribution name. Choose one and substitute its exact name for `<distro>` below.

```powershell
wsl.exe --distribution <distro> --cd '~' pwd
```

Expected: the distribution’s Linux home directory, such as `/home/owner`.

Open `$config` in Notepad. In the session whose `id` is `wsl` only:

1. Replace `"profile_id": "wsl:Ubuntu"` with `"profile_id": "wsl:<distro>"`.
2. Replace `"working_directory": "\\\\wsl$\\Ubuntu\\home\\owner"` with the JSON-escaped UNC form of the home path from the previous command. For `/home/owner` on `Ubuntu`, the value is `"\\\\wsl$\\Ubuntu\\home\\owner"`.
3. Save the file.

Expected: the WSL profile ID exactly matches `wsl --list --quiet`, and the working directory points to the selected Linux home. Section 10 verifies the actual launch directory.

Actual distro/home: ______  Result: ______

## 4. Validate configuration offline

```powershell
& $configTool validate --config $config
$LASTEXITCODE
```

Expected output and exit code:

```text
OK: saved_profiles=3 projects=1 sessions=4
0
```

Then verify rejection of the supplied dangling profile reference:

```powershell
& $configTool validate --config (Join-Path $root 'apps\terminal\tests\invalid-config.json')
$LASTEXITCODE
```

Expected output and exit code:

```text
terminal_config: profile not found: missing
1
```

Actual: ______  Result: ______

## 5. Probe Windows Terminal argv, cwd, and environment

```powershell
Get-Command wt.exe -ErrorAction Stop | Select-Object -ExpandProperty Source
```

Expected: the path to `wt.exe`. If this fails, mark this section blocked and continue with the conhost section; do not install Windows Terminal during the test.

```powershell
& $launcher launch --config $config --project owner --session probe
$LASTEXITCODE
```

Expected:

- Exit code `0` and a new Windows Terminal window titled `Owner ; "quoted"`.
- The probe remains open at `press Enter to close...` and prints the following, except that `argv[0]` may be normalized to the actual executable path:

```text
argv[1]=
argv[2]=two words
argv[3]=say "hello"
argv[4]=C:\trailing\
argv[5]=; new-tab calc.exe & whoami
cwd=D:\Terminal Owner Tests\project ; one
TERMINAL_TEST_GLOBAL=global value
TERMINAL_TEST_PROFILE=profile value
TERMINAL_TEST_SESSION=session value
TERMINAL_TEST_SHARED=session
TERMINAL_TEST_CASE=session
press Enter to close...
```

- The semicolon argument is printed literally. No additional tab, Calculator, or `whoami` output appears.
- Press Enter in the probe tab after recording the result.

Then run:

```powershell
& $configTool recent --config $config
```

Expected: `owner/probe` followed by `OK: recent_sessions=1`. This checks host-launch history recording; it is not proof that the probe initialized correctly.

Actual launch: ______  Result: ______
Actual recent list: ______  Result: ______

## 6. Probe the conhost fallback

Open `$config` in Notepad, change `"prefer_windows_terminal": true` to `false`, and save.

```powershell
& $configTool validate --config $config
& $launcher launch --config $config --project owner --session probe
$LASTEXITCODE
```

Expected:

- Validation still reports `OK: saved_profiles=3 projects=1 sessions=4`; launch returns `0`.
- A new console window opens outside Windows Terminal. While the probe waits, Task Manager shows its console hosted by `conhost.exe`.
- Every probe line is identical to section 5, including the literal semicolon argument and environment precedence.
- Press Enter after recording the result.

Run `& $configTool recent --config $config`. Expected: the same single `owner/probe` entry and `OK: recent_sessions=1`; the second launch must not duplicate it.

Open `$config` again and restore `"prefer_windows_terminal": true` for the remaining Windows Terminal cases.

Actual launch: ______  Result: ______
Actual recent list: ______  Result: ______

## 7. Check Ctrl+C behavior

With `prefer_windows_terminal` set to `true`, launch the `probe` session again. When it prints `press Enter to close...`, press Ctrl+C in that tab.

Expected: the probe and bootstrap exit, the tab closes under the default `closeOnExit` behavior, and no Calculator or extra tab appears. Record any leftover process or tab as a mismatch.

Change `prefer_windows_terminal` to `false`, repeat the probe launch, and press Ctrl+C in the console window.

Expected: the probe and its conhost-backed console close. Restore `prefer_windows_terminal` to `true` afterward.

Actual Windows Terminal: ______  Result: ______
Actual conhost: ______  Result: ______

## 8. Launch Windows PowerShell

```powershell
& $launcher launch --config $config --project owner --session powershell
```

Expected: a new Windows Terminal window titled `Owner PowerShell`, running Windows PowerShell rather than PowerShell 7. At its prompt, run:

```powershell
Get-Location
$env:TERMINAL_TEST_SESSION
$PSVersionTable.PSVersion.Major
```

Expected, in order:

```text
D:\Terminal Owner Tests\project ; one
powershell-ok
5
```

Actual: ______  Result: ______

## 9. Launch Command Prompt

```powershell
& $launcher launch --config $config --project owner --session cmd
```

Expected: a new Windows Terminal window titled `Owner Cmd`. At its prompt, run:

```cmd
cd
echo %TERMINAL_TEST_SESSION%
```

Expected, in order:

```text
D:\Terminal Owner Tests\project ; one
cmd-ok
```

Actual: ______  Result: ______

## 10. Launch WSL in both hosts

Run this first with `prefer_windows_terminal` set to `true`:

```powershell
& $launcher launch --config $config --project owner --session wsl
```

Expected: a new Windows Terminal window titled `Owner WSL`, using the selected distribution. At the Linux prompt, run:

```bash
pwd
printenv TERMINAL_TEST_SESSION
```

Expected, in order:

```text
<the Linux home path selected in section 3>
wsl-ok
```

Close that window, change `prefer_windows_terminal` to `false`, and repeat the launch and the two Linux commands.

Expected: the same distribution, working directory, and `wsl-ok` value in a new conhost-backed console. Restore `prefer_windows_terminal` to `true` afterward.

Actual Windows Terminal: ______  Result: ______
Actual conhost: ______  Result: ______

## 11. Open the project's startup session

The supplied owner configuration sets `startup_session_id` to `powershell`. Run:

```powershell
& $configTool clear-recent --config $config
& $launcher open --config $config --project owner
$LASTEXITCODE
& $configTool recent --config $config
```

Expected:

- Clearing reports `OK: recent_sessions=0`.
- `open` returns `0` and opens a new Windows Terminal window titled `Owner PowerShell`; no session ID is supplied on the command line.
- At its prompt, `Get-Location` prints `D:\Terminal Owner Tests\project ; one` and `$env:TERMINAL_TEST_SESSION` prints `powershell-ok`.
- The recent command prints `owner/powershell` and `OK: recent_sessions=1`.

Close the window after recording the result. If `open` reports that no startup session is configured, stop and report the mismatch rather than substituting `launch`.

Actual: ______  Result: ______

## 12. Clear recent sessions

```powershell
& $configTool clear-recent --config $config
& $configTool recent --config $config
```

Expected: the first command reports `OK: recent_sessions=0`; the second prints only `OK: recent_sessions=0`. The configured cap remains `20`. Automated fake-platform tests cover MRU ordering, case-insensitive deduplication, and cap enforcement; do not create 21 windows merely to repeat those tests manually.

Actual: ______  Result: ______

## 13. Capture opt-in launch-timing marks

Open `$config` in Notepad and change `"prefer_windows_terminal": true` to `false`. Then run:

```powershell
$env:TERMINAL_BENCHMARK = '1'
& $launcher launch --config $config --project owner --session probe
$launchExit = $LASTEXITCODE
Remove-Item Env:TERMINAL_BENCHMARK
$launchExit
```

Expected:

- Launch returns `0` and opens the probe in a conhost-backed console.
- The invoking console emits CSV with a header and these parent events in order: `config_loaded`, `session_resolved`, `host_process_created`, `recent_session_saved`.
- Each event line has three comma-separated fields: event name, microseconds since this timer started, and microseconds since the previous mark. Numeric values are machine-dependent; record them without comparing them to a threshold.
- No bootstrap-child events are expected for conhost. Press Enter in the probe after recording the result.

Restore `"prefer_windows_terminal": true` in `$config`. These are timing hooks only, not a pass/fail performance benchmark. Windows Terminal bootstrap child marks use a separate timer and console and are not an end-to-end measurement.

Actual: ______  Result: ______

## 14. Import Windows Terminal settings read-only

This section is blocked if neither common settings path exists. Do not install or reconfigure Windows Terminal to make it run.

```powershell
$wtCandidates = @(
    (Join-Path $env:LOCALAPPDATA 'Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json'),
    (Join-Path $env:LOCALAPPDATA 'Microsoft\Windows Terminal\settings.json')
)
$wtSettings = $wtCandidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if ($null -eq $wtSettings) {
    Write-Host 'BLOCKED: Windows Terminal settings.json not found'
} else {
    $importConfig = Join-Path $testRoot 'imported.json'
    $sourceCopy = Join-Path $testRoot 'wt-settings-copy.json'
    $before = (Get-FileHash -LiteralPath $wtSettings -Algorithm SHA256).Hash
    & $configTool import-wt --source $wtSettings --config $importConfig --project-root $project
    $importExit = $LASTEXITCODE
    $after = (Get-FileHash -LiteralPath $wtSettings -Algorithm SHA256).Hash
    $before -eq $after
    $importExit
    & $configTool validate --config $importConfig
    $LASTEXITCODE

    Copy-Item -LiteralPath $wtSettings -Destination $sourceCopy
    $copyBefore = (Get-FileHash -LiteralPath $sourceCopy -Algorithm SHA256).Hash
    & $configTool import-wt --source $sourceCopy --config $sourceCopy --project-root $project
    $sameFileExit = $LASTEXITCODE
    $copyAfter = (Get-FileHash -LiteralPath $sourceCopy -Algorithm SHA256).Hash
    $copyBefore -eq $copyAfter
    $sameFileExit
}
```

Expected when a settings file is found:

- Import and validation both return `0`; import counts and warnings depend on the owner's actual profiles, so record them rather than expecting fixed counts.
- `$before -eq $after` prints `True`: the source content hash is unchanged.
- The same-file attempt against the disposable copy returns `1`, prints a source/destination error, and leaves `$copyBefore -eq $copyAfter` as `True`.
- The imported configuration contains custom profiles and a `wt-import` project. Review its warnings and argv before any launch; this checklist does not launch imported profiles.

If no settings file is found, record `Blocked`. Do not paste the settings file or any credentials into the report.

Actual: ______  Result: ______

## 15. Check agent-helper configuration without contacting agents

```powershell
& $configTool validate --config $config
$configData = Get-Content -Raw -LiteralPath $config | ConvertFrom-Json
$configData.agent_helper.providers | Select-Object id, enabled | Format-Table -AutoSize
& (Join-Path $build 'terminal_agent_tests.exe')
```

Expected:

- Validation returns `0`.
- The table lists `claude-code`, `codex`, `gemini-cli`, `aider`, `local-lfm`, and `local-jarvis`, all with `enabled=False`.
- All six agent test groups print `[PASS]` and the executable returns `0`.
- No agent CLI or local model is started, no network request is made, and no terminal context is sent. Physical provider authentication, headless flags, tool permissions, and responses require a separate owner-approved test with disposable credentials and non-sensitive fixtures.

Actual: ______  Result: ______

## 16. Launch in WezTerm and Alacritty (optional)

Mark this section blocked if neither is installed; do not install anything during the test. WezTerm and Alacritty hosts refuse a launcher path containing spaces, tabs or quotes (Alacritty passes the program to Windows unquoted), so copy the launcher to a plain path first:

```powershell
$plain = 'D:\TerminalHostTest'
New-Item -ItemType Directory -Force -Path $plain | Out-Null
Copy-Item -LiteralPath $launcher -Destination $plain
$plainLauncher = Join-Path $plain 'terminal_launcher.exe'
Get-Command wezterm.exe, alacritty.exe -ErrorAction SilentlyContinue | Select-Object Name, Source
```

For each host that was found, set it and launch the probe session. If a host is installed but not on `PATH`, also add `host_executable` with its absolute path the same way as `host`.

```powershell
$hostName = 'wezterm'   # then repeat with 'alacritty'
$data = Get-Content -Raw -LiteralPath $config | ConvertFrom-Json
$data.settings | Add-Member -NotePropertyName host -NotePropertyValue $hostName -Force
$data | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $config -Encoding utf8
& $configTool validate --config $config
& $plainLauncher launch --config $config --project owner --session probe
$LASTEXITCODE
```

Expected:

- Validation returns `0`; the launch exit code is `0`.
- A new WezTerm (or Alacritty) window opens at `D:\Terminal Owner Tests\project ; one` and the probe prints exactly the same `argv`, `cwd` and `TERMINAL_TEST_*` lines as section 5. No extra tab, Calculator or `whoami` output.
- With WezTerm already open before the launch, a separate WezTerm process still opens and the environment lines are still present (this checks `--always-new-process`).
- Running the original `$launcher` (path with spaces) instead prints `bootstrap_path_needs_quoting` and starts nothing.

Finally set `host` back to `auto`, then run `& $configTool palette --config $config --query "own cmd"`. Expected first line: `launch`, `owner/cmd`, `Owner acceptance / Owner Cmd`, then `OK: matches=1`.

Actual WezTerm: ______  Result: ______
Actual Alacritty: ______  Result: ______
Actual palette: ______  Result: ______

## 17. Layout, history, prediction, safety check and startup line

Run from the same PowerShell window. Set `host` back to `auto` first if section 16 changed it.

**Layout.** The owner example has `owner-layout` (probe tab, PowerShell split right at 40%, Command Prompt split down).

```powershell
& $launcher layout --config $config --project owner --layout owner-layout
$LASTEXITCODE
```

Expected: exit code `0`; one new Windows Terminal window with three panes. The probe pane prints the same lines as section 5. In the PowerShell pane, `$env:TERMINAL_TEST_SESSION` is `powershell-ok`; in the Command Prompt pane, `echo %TERMINAL_TEST_SESSION%` prints `cmd-ok`. In every pane, `Get-ChildItem env:TERMINAL_CORE_BOOTSTRAP*` (or `set TERMINAL_CORE` in cmd) shows nothing.

**Startup line.** Set `settings.startup_line` to `unicode` the same way as `host` in section 16, launch `--session powershell`, and check that the first line is like `◇ 冬の夜 · Owner acceptance ▸ Owner PowerShell · frost on the pine`. Repeat with `ascii`, then set it back to `off`.

**History, prediction, safety (offline).**

```powershell
$history = Join-Path $testRoot 'history.jsonl'
& $configTool history-add --history $history --command 'git status' --project owner --exit 0
& $configTool history-add --history $history --command 'git pull' --project owner --exit 0
& $configTool history-add --history $history --command 'git status' --project owner --exit 0
& $configTool history-add --history $history --command ' private' --project owner
& $configTool predict --history $history --previous 'git status' --project owner
& $configTool history-search --history $history --query git
& $configTool check-command --command 'Remove-Item C:\old -Recurse -Force'
```

Expected: the private command prints `OK: stored=0`; `predict` prints `git pull` first; `history-search` prints three lines then `OK: matches=3`; `check-command` prints a `danger recursive_delete` line and `OK: warnings=1`. Nothing is deleted.

Optional prompt hook (current window only, not your profile): it records each command after it finishes.

```powershell
function global:prompt {
    $ok = $?
    $last = Get-History -Count 1
    if ($last -and $last.Id -ne $global:LyfeLastId) {
        $global:LyfeLastId = $last.Id
        & $configTool history-add --history $history --command $last.CommandLine --cwd (Get-Location).Path --project owner --exit ([int](-not $ok)) | Out-Null
    }
    "PS $($executionContext.SessionState.Path.CurrentLocation)> "
}
```

Expected: after a few commands, `history-search` finds them. Close the window to remove the hook.

**Agent runner:** continue to section 18. The fake-provider checks there are owner-driven and are not part of CTest.

Actual layout: ______  Result: ______
Actual startup line: ______  Result: ______
Actual history/predict/check: ______  Result: ______

## 18. Windows AgentRunner with a fake local provider

These steps are owner-driven; the probe is not added to CTest. Nothing in this section has run here. The fake provider is local and deterministic; do not substitute a cloud provider.

First verify the default-off gate and missing-confirmation gate:

```powershell
$agentLog = Join-Path $testRoot 'agent-log.jsonl'
Remove-Item -LiteralPath $agentLog -Force -ErrorAction SilentlyContinue
& $launcher agent-ask --config $config --log $agentLog --query 'disabled test' --confirm
$LASTEXITCODE
```

Expected: exit code `1`, an error saying `agent_helper.runner_enabled` is false, no provider process, and no log file. The supplied configuration has `runner_enabled=false` and every provider disabled.

Enable the runner and two fake local providers. JARVIS is deliberately configured to fail, so a successful default request also proves that LFM is selected first:

```powershell
$configData = Get-Content -Raw -LiteralPath $config | ConvertFrom-Json
$configData.agent_helper.runner_enabled = $true
$probe = Join-Path $build 'terminal_agent_provider_probe.exe'
$lfm = @($configData.agent_helper.providers | Where-Object { $_.id -eq 'local-lfm' })[0]
$jarvis = @($configData.agent_helper.providers | Where-Object { $_.id -eq 'local-jarvis' })[0]
$lfm.enabled = $true
$lfm.executable = $probe
$lfm.prefix_arguments = @('--reply')
$lfm.prompt_option = ''
$jarvis.enabled = $true
$jarvis.executable = $probe
$jarvis.prefix_arguments = @('--fail')
$jarvis.prompt_option = ''
$configData | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath $config -Encoding UTF8

& $launcher agent-ask --config $config --log $agentLog --query 'confirmation test'
$LASTEXITCODE
```

Expected: the request without `--confirm` exits `1` with `confirmation_required`; no provider starts and no log is created.

Now run a quick question and the error explainer:

```powershell
& $launcher agent-ask --config $config --log $agentLog --query 'Reply to this fake test' --confirm
$LASTEXITCODE
$scrollback = Join-Path $root 'apps\terminal\tests\scrollback-history.jsonl'
& $launcher agent-explain --config $config --log $agentLog --history $scrollback --confirm
$LASTEXITCODE
```

Expected for both: exit code `0`, `The fake local provider replied.`, `$ echo copy-only`, and `OK: suggestions=1`. The echoed command is only printed; it is not executed. The successful default selection is Local LFM, not the deliberately failing JARVIS entry.

Check that the log is metadata-only:

```powershell
Select-String -LiteralPath $agentLog -Pattern '"event":"completed"'
$logText = Get-Content -Raw -LiteralPath $agentLog
$logText.Contains('Reply to this fake test')
$logText.Contains('The fake local provider replied')
$logText.Contains('error unresolved import')
```

Expected: two `completed` outcomes (one for each successful call), then `False`, `False`, `False`. Entries may contain provider name, selection flags, byte counts, redaction count, confirmation/process flags, event, exit code, and timeout state, but not the question, prompt, output, argv, cwd, or reply.

Define a temporary helper for the failure cases:

```powershell
function Set-AgentProbeMode([string]$Mode) {
    $data = Get-Content -Raw -LiteralPath $config | ConvertFrom-Json
    $provider = @($data.agent_helper.providers | Where-Object { $_.id -eq 'local-lfm' })[0]
    $provider.prefix_arguments = @($Mode)
    $data | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath $config -Encoding UTF8
}
```

Run each failure case separately and record the actual result:

```powershell
Set-AgentProbeMode '--fail'
& $launcher agent-ask --config $config --log $agentLog --query 'failure test' --confirm
$LASTEXITCODE

Set-AgentProbeMode '--timeout'
& $launcher agent-ask --config $config --log $agentLog --query 'timeout test' --confirm --timeout-ms 300
$LASTEXITCODE

Set-AgentProbeMode '--large'
& $launcher agent-ask --config $config --log $agentLog --query 'cap test' --confirm --output-cap 1024
$LASTEXITCODE
```

Expected, in order:

- Exit `1` with `agent_provider_exit` and provider code `7`; the outcome log has `event=provider_exit` and `exit_code=7`.
- Exit `1` with `agent_timeout`; `late reply` never appears and the outcome has `event=timeout`, `timed_out=true`.
- Exit `1` with `agent_output_too_large`; the 8,192-character reply is not returned and the outcome has `event=output_too_large`.

Test emergency stop while the fake provider is sleeping:

```powershell
Set-AgentProbeMode '--timeout'
& $launcher agent-ask --config $config --log $agentLog --query 'cancel test' --confirm --timeout-ms 10000
```

Press Ctrl+C while it is running. Expected: `agent_cancelled`, exit code `1`, no `late reply`, and an outcome with `event=cancelled`. Record any surviving probe process as a mismatch.

Restore the safe defaults:

```powershell
$configData = Get-Content -Raw -LiteralPath $config | ConvertFrom-Json
$configData.agent_helper.runner_enabled = $false
foreach ($provider in $configData.agent_helper.providers) {
    $provider.enabled = $false
    $provider.executable = ''
    $provider.prefix_arguments = @()
}
$configData | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath $config -Encoding UTF8
Remove-Item Function:\Set-AgentProbeMode
```

Expected: validation still succeeds and the runner is disabled again. If you already have a real local LFM CLI, separately record its exact executable, version, licence, and argv, enable only that provider and the runner, and ask one non-sensitive question with `--confirm`. Otherwise mark the real-LFM case **Blocked**; do not install anything or substitute a cloud service. Real provider tool permissions and answers are unverified until that separate test.

Actual default-off/confirmation: ______  Result: ______
Actual ask/explain/LFM-first: ______  Result: ______
Actual metadata log: ______  Result: ______
Actual fail/timeout/cap/cancel: ______  Result: ______
Actual real LFM (or Blocked): ______  Result: ______

## 19. Palette, scrollback search and clipboard

Run these steps even if section 18 was blocked:

```powershell
$scrollback = Join-Path $root 'apps\terminal\tests\scrollback-history.jsonl'
& $configTool palette --config $config --query 'copy output'
& $configTool palette --config $config --query 'scrollback'
& $configTool copy-last-output --history $scrollback
& $configTool search-scrollback --history $scrollback --query 'GIT'
```

Expected:

- The first palette query prints `copy-last-output`, an empty project/session field, `Copy last output`, then `OK: matches=1`.
- The second prints `search-scrollback`, an empty project/session field, `Search scrollback`, then `OK: matches=1`.
- Copy prints exactly `error unresolved import` and `Use git status` on separate lines. It skips the newer entry that has no captured output.
- Search prints `1:2` then `Use git status`, followed by `0:0` then `git status`, and `OK: matches=2`.

Test the actual Windows clipboard boundary:

```powershell
& $launcher copy-last-output --history $scrollback
$LASTEXITCODE
notepad.exe
```

Expected: exit code `0` and `OK: copied_bytes=` followed by the byte count. In Notepad, press Ctrl+V; the same two output lines appear. Do not press Enter or execute the pasted text. Close Notepad without saving.

Finally check fail-closed behavior:

```powershell
$emptyHistory = Join-Path $testRoot 'empty-history.jsonl'
New-Item -ItemType File -Force -Path $emptyHistory | Out-Null
& $configTool copy-last-output --history $emptyHistory
$LASTEXITCODE
& $configTool search-scrollback --history $scrollback --query ' '
$LASTEXITCODE
```

Expected: the first exits `1` with `output_unavailable`; the second exits `1` with `empty_scrollback_query`.

Actual palette: ______  Result: ______
Actual copy/search: ______  Result: ______
Actual clipboard: ______  Result: ______
Actual empty-query/output handling: ______  Result: ______

## 20. Cleanup and report

Close every window created by the checklist, then run:

```powershell
Remove-Item -LiteralPath $config -Force
Remove-Item -LiteralPath $testRoot -Recurse -Force
Remove-Item -LiteralPath 'D:\TerminalHostTest' -Recurse -Force -ErrorAction SilentlyContinue
```

Expected: only the copied configuration, `D:\Terminal Owner Tests` and `D:\TerminalHostTest` are removed; the repository and build output remain.

For any failure, include the actual output plus `wt.exe --version` when Windows Terminal is involved and `wsl.exe --status` when WSL is involved. Do not include credentials or unrelated environment values.

Actual cleanup: ______  Result: ______
