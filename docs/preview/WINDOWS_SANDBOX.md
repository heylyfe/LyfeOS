# Windows worker sandbox and owner verification

## Status

The Windows backend is implemented behind `ProcessRenderer`, compile-checked for `x86_64-pc-windows-msvc`, and was exercised by the PR-local `windows-latest` workflow. PR #23 records those historical CI results. **Nothing in the syntax-highlighting and Open in change ran on Windows.** Neither compile-checks nor historical CI is a substitute for security validation on the owner's physical Windows 11 PC. The owner must complete the runbook below before Preview opens untrusted files there.

Any API, privilege, job-assignment, WFP, token, or self-test failure returns `SandboxUnavailable` or a worker error. Preview must fail closed; do not add an unsandboxed fallback and do not run the whole app elevated as a workaround.

## Implemented lockdown

Each open or page navigation creates a fresh worker using the existing protocol v3 stdin/stdout channel.

1. The parent canonicalizes the dedicated `preview-worker.exe` path and opens a **dynamic Windows Filtering Platform session**. Eight per-application block filters cover IPv4/IPv6 connect, listen, receive/accept, and resource-assignment layers. Dynamic filters are deleted when the session closes, including error paths.
2. The parent creates a kill-on-close **Job Object** with:
   - 512 MiB job and per-process memory limits by default;
   - five-second job and per-process user-mode CPU limits by default, with terminate-at-end-of-job;
   - one active process, preventing child processes;
   - kill-on-close and die-on-unhandled-exception;
   - no breakaway or silent-breakaway permission;
   - desktop, display-setting, exit-Windows, global-atom, handle, clipboard, and system-parameter UI restrictions.
3. The parent creates a restricted/LUA token with `DISABLE_MAX_PRIVILEGE | LUA_TOKEN` and marks the built-in Administrators SID deny-only where present. It does **not** use `SANDBOX_INERT` or bypass AppLocker.
4. `CreateProcessAsUserW` starts the worker **suspended** with the restricted primary token, the Job Object supplied through `PROC_THREAD_ATTRIBUTE_JOB_LIST`, and `PROCESS_CREATION_CHILD_PROCESS_RESTRICTED`. An empty `lpDesktop` selects a noninteractive window station/desktop rather than inheriting the parent's interactive desktop and its DACL.
5. `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` allows exactly three inherited handles: worker stdin, worker stdout, and `NUL` for stderr. No Explorer pipe, user-file handle, job handle, token handle, or arbitrary inheritable handle is included. The environment contains only `SYSTEMROOT`; the working directory is the worker's install directory.
6. Before the first resume, the parent verifies job membership and queries the exact memory, CPU, active-process, and UI limits. The worker then re-queries its current job and token, checks that it is not elevated, preloads a bounded core set of trusted in-memory fonts for SVG requests only, and applies child-process and extension-point-disable mitigations before reading untrusted input.
7. The existing parent wall-clock timeout terminates and reaps the whole job. Closing the parent handles also kills the job and removes dynamic WFP rules.

Unsafe Win32 FFI is confined to `src/windows_sandbox/`; the rest of the crate denies unsafe code. `windows-sys` 0.52.0 is exact-pinned under MIT OR Apache-2.0.

## Deliberate limits

- **This is not AppContainer and not a complete filesystem sandbox.** The restricted/LUA token removes privileges but retains the owner's ordinary file permissions. Denying the user SID would also prevent Windows from loading a worker installed in her own `D:\LyfeOS` directory. Workers receive no file path, inherit no user-file handles, and current parsers have no external-file resolver, but a future parser or native-code compromise must not be assumed unable to open files. AppContainer or a separate low-privilege worker account is a later hardening option.
- The worker does not inherit the parent's interactive desktop. Empty `lpDesktop` selects a noninteractive window station/desktop associated with the restricted token, but this is not a dedicated per-worker desktop and objects may be reused for the same token. Job UI restrictions reduce window/message attack surface; the remaining object-reuse and messaging surface requires owner verification.
- Microsoft documents that `PROCESS_CREATION_CHILD_PROCESS_RESTRICTED` is only fully effective in sandboxed applications that cannot access privileged process handles. The one-process Job Object limit and lack of breakaway are the primary child-process boundary; the creation policy is defense in depth.
- WFP filters are specific to the dedicated worker executable and the listed IP layers. They are not a claim about every kernel component or broker. A normal UI executable has a different app ID; the parent-self-test uses the same binary for parent and child and creates its listener before installing filters.
- Dynamic WFP sessions can be denied by machine policy or privileges. That is a fail-closed result, not a reason to disable networking checks.
- **Expected to fail on a normal account (found 2026-12-22, not tried on Windows).** Microsoft's [default access rules](https://learn.microsoft.com/en-us/windows/win32/fwp/access-control) let everyone open a WFP session, but only administrators, network configuration operators and a few Windows services may add filters. `FwpmFilterAdd0` should therefore be refused without elevation, and Preview would then refuse every file. The Windows CI runner is an administrator, so CI could not show this. The fix to look at is an AppContainer without network capabilities, which needs no administrator rights.
- Job memory/CPU enforcement can terminate the worker rather than return a parser allocation error. The parent discards partial output and shows the fallback.
- Runtime struct layout, API availability, token privileges, nested-job behavior, filter arbitration, and actual resource exhaustion remain Windows verification items.

## Owner runbook

### 1. Build on Windows 11 x64

Use the owner's normal, non-elevated account. From the Preview crate directory (adjust the drive/path to the checkout):

```powershell
cd D:\LyfeOS\apps\preview
rustup target add x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc --bin preview-worker
cd target\x86_64-pc-windows-msvc\release
```

Confirm the binary is the newly built `preview-worker.exe`, not an older copy elsewhere. Binaries are intentionally not committed to Git.

### 2. Run the parent/child sandbox self-test

```powershell
.\preview-worker.exe --parent-self-test
echo $LASTEXITCODE
```

Expected output and result:

```text
Preview sandbox parent self-test passed
0
```

This single command checks all of the following:

- dynamic WFP session and all eight filters can be installed;
- restricted-token process creation, noninteractive desktop initialization, and explicit three-handle inheritance work;
- the parent verifies job assignment and exact default limits before resume;
- the worker re-queries its job and confirms a non-elevated token;
- child-process creation fails;
- a loopback TCP connection fails and the parent listener receives no connection;
- the worker is reaped;
- a second locked-down worker completes a normal protocol v3 text render over stdin/stdout.

If this fails, stop and record the complete error, Windows build (`winver`), whether the account is standard or elevated, and any endpoint-security/firewall policy. Do not preview untrusted files and do not bypass the failure.

### 3. Run the real Windows worker tests

From `D:\LyfeOS\apps\preview`:

```powershell
cargo test --release --locked --target x86_64-pc-windows-msvc --test worker -- --test-threads=1
cargo test --release --locked --target x86_64-pc-windows-msvc --test pdf -- --test-threads=1
```

Expected: **5 worker tests** and **8 PDF tests** pass on Windows. The worker integration file has 7 tests in the cross-platform source, but its sandbox diagnostic and corrupt-response script test are Unix-only. Windows coverage includes parent lockdown, normal IPC, path detection, worker-side code/Markdown highlighting, wall timeout and response caps, multipage PDF navigation, active-content exclusion, malformed/huge inputs, output budgets, inline-image stack containment, huge inline images, and the locked-Kurbo dash regression.

The tests marked Linux-only are not silently presented as Windows runtime coverage. An MSVC compile-check alone is not enough; these commands must execute on Windows.

### 4. Check resource enforcement manually

The self-test queries the configured values but does not deliberately exhaust them. While running a large but valid preview, open Process Explorer or Task Manager and confirm:

- only one worker process exists in the job and no child process appears;
- worker committed memory remains below the 512 MiB job/process limits;
- a CPU- or wall-clock-expired worker is terminated within approximately five seconds and no process remains;
- closing Preview removes the worker and its dynamic filters;
- the parent remains responsive and shows the fallback after a crash or timeout.

For a deliberate exhaustion test, use a disposable VM or a non-production account and a known hostile PDF/decompression fixture from the test suite. Verify that the worker alone dies, the parent survives, no output file is created, and no network connection is observed in WFP/resource monitor. Do not run a decompression bomb on the owner's only workstation without a snapshot and a way to stop it.

### 5. Record the result before integration

Record the Windows build, worker SHA-256, exact commands, test counts, self-test output, observed memory/CPU behavior, and any errors in the PR. Explorer hooking and production use remain blocked until this runbook passes. Re-run it after changing the worker path, token/job/WFP code, dependency versions, endpoint-security policy, or Windows version.

For syntax colors, read-only rendering, Open in handoffs, default-app preservation, accessibility, and Sketch availability, also complete [OWNER-TEST.md](OWNER-TEST.md). Those steps are unrun acceptance tests, not reported results.
