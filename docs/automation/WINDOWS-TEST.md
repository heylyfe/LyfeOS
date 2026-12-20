# Windows owner test checklist

Applies to draft PR [#39](https://github.com/heylyfe/LyfeOS/pull/39), branch `vibe/automation-workers-d8da91`. Do not check out or update `main`.

## Safety and prerequisites

- Use Windows 11 x64, a non-elevated PowerShell, and a disposable plain `.txt` file. Do not use a document with macros, a work file, a game folder, or an anti-cheat process.
- The open test can launch the default application and any application add-ins. Close important applications first. There is no automatic undo for application-side changes.
- Install Rust with the MSVC host toolchain, Git, and access to `heylyfe/LyfeOS`. Do not run these steps as Administrator.

## 1. Select the draft branch and verify the toolchain

```powershell
git status --short --branch
git fetch origin vibe/automation-workers-d8da91
git checkout vibe/automation-workers-d8da91
git pull --ff-only origin vibe/automation-workers-d8da91
rustup default stable
rustup component add clippy rustfmt
rustc -vV
cd apps\automation
```

Expected:

- Git reports `vibe/automation-workers-d8da91`, not `main`, and no unexpected local changes.
- `rustc -vV` reports `host: x86_64-pc-windows-msvc`.
- No elevation prompt or Windows security setting change occurs.

## 2. Run the focused Job Object termination test

```powershell
cargo test --locked --features test-workers --test process_workers emergency_stop_kills_the_worker_job_object -- --exact --nocapture
```

Expected:

- `emergency_stop_kills_the_worker_job_object` reports `1 passed; 0 failed`.
- The test starts `automation-fake-worker.exe` and a test-started `ping.exe`, activates emergency stop, and verifies that both processes exit.
- No new test-started worker or `ping.exe` remains in Task Manager. Do not end unrelated processes with those names.

If this fails, record the full error and any test PIDs shown by the test. End only those identified test processes in Task Manager; do not retry the open test.

## 3. Run the complete Windows suite

```powershell
cargo fmt -- --check
cargo test --locked --features test-workers -- --test-threads=1
cargo clippy --locked --features test-workers --all-targets -- -D warnings
```

Expected:

- Formatting reports no differences.
- Across the integration suites, **48 tests pass, 0 fail, and 1 is ignored**. The ignored test is `owner_open_default_app`.
- `process_worker_executes_a_typed_request`, `process_worker_failure_is_returned_to_the_engine`, and `process_worker_without_a_response_fails_safely` pass.
- `copy_runs_in_the_real_worker_without_changing_the_source` and `move_runs_in_the_real_worker_without_overwriting` pass using temporary files and the real worker, including SHA-256 receipt verification.
- Changed-content and recreated-source undo verification tests stop without modifying either file.
- Recipe round-trip, oversize, envelope-tamper, and permission-tamper tests pass without execution.
- All five example-library imports produce dry runs and read-aloud summaries with zero worker launches; unsigned warnings, manifest permission drift, safe paths, Ed25519 verification, unknown-field rejection, and signature-tamper rejection pass. Test keys are deterministic test data, not owner credentials.
- Gaming, project-open, alert, JARVIS, end-of-day, and backup tests pass with fakes. Backup tests prove default-off settings, exact retention previews, and hash-mismatch stop-before-prune behavior. Logical-policy tests reject escalated capabilities, misleading prose, and protected gaming jobs.
- No real game, sensor, scheduler, terminal, workspace, audio device, or Resource Engine/Settings adapter is contacted by these tests.
- All built-in dry-run, exact-permission, no-overwrite, and text-rendering tests pass.
- Clippy finishes with no warnings. The open test is compiled but not run in this step.

## 4. Opt in to the real default-application test

Run this only if the previous steps passed and you accept that a default application will open.

```powershell
$testFile = Join-Path $env:TEMP "automation-owner-test.txt"
Set-Content -LiteralPath $testFile -Value "Automation owner test" -Encoding ASCII
Get-FileHash -LiteralPath $testFile -Algorithm SHA256
$env:AUTOMATION_OWNER_OPEN_FILE = $testFile
cargo test --locked --features test-workers --test builtins owner_open_default_app -- --ignored --exact --nocapture
```

Expected:

- The default application for `.txt` opens `automation-owner-test.txt`.
- `owner_open_default_app` reports `1 passed; 0 failed` and a `Succeeded` run status.
- The test does not close the application for you. Close it manually and do not save or change the file.

Verify that the file was not changed and clean up:

```powershell
Get-FileHash -LiteralPath $testFile -Algorithm SHA256
Remove-Item -LiteralPath $testFile
Remove-Item Env:AUTOMATION_OWNER_OPEN_FILE
git status --short --branch
```

Expected:

- The second SHA-256 hash exactly matches the first.
- The temporary file and environment variable are removed.
- Git still reports only `vibe/automation-workers-d8da91` with no test-generated repository changes.

## 5. Record the result

Record Windows build, Rust version, each command, actual test counts, the before/after hashes, and any error text in the PR. A compile-only MSVC check is not a substitute for these steps. Do not mark the PR ready for review until the focused Job Object test and full suite pass; the real open test remains an explicit owner choice.
