# Windows worker sandbox and owner verification

## Status

The Windows backend is implemented behind `ProcessRenderer`, compile-checked for `x86_64-pc-windows-msvc`, and was exercised by the PR-local `windows-latest` workflow. PR #23 records those historical CI results. **Nothing in the syntax-highlighting and Open in change ran on Windows.** Neither compile-checks nor historical CI is a substitute for security validation on the owner's physical Windows 11 PC. The owner must complete the runbook below before Preview opens untrusted files there.

Any API, privilege, job-assignment, AppContainer, token, or self-test failure returns `SandboxUnavailable` or a worker error. Preview must fail closed; do not add an unsandboxed fallback and do not run the whole app elevated as a workaround.

## Implemented lockdown

Each open or page navigation creates a fresh worker using the existing protocol v3 stdin/stdout channel.

1. The parent canonicalizes the dedicated `preview-worker.exe` path, checks that the Windows Firewall service is running (it installs the rules that keep AppContainers offline), and opens a per-user **AppContainer** profile, `LyfeOS.Preview.Worker`, with **no capabilities**. Windows then blocks internet, private network and loopback traffic. None of this needs administrator rights. One read-and-run entry for that container is added to the permissions of `preview-worker.exe`, and to no other file.
2. The parent creates a kill-on-close **Job Object** with:
   - 512 MiB job and per-process memory limits by default;
   - five-second job and per-process user-mode CPU limits by default, with terminate-at-end-of-job;
   - one active process, preventing child processes;
   - kill-on-close and die-on-unhandled-exception;
   - no breakaway or silent-breakaway permission;
   - desktop, display-setting, exit-Windows, global-atom, handle, clipboard, and system-parameter UI restrictions.
3. The parent creates a restricted/LUA token with `DISABLE_MAX_PRIVILEGE | LUA_TOKEN` and marks the built-in Administrators SID deny-only where present. It does **not** use `SANDBOX_INERT` or bypass AppLocker.
4. `CreateProcessAsUserW` starts the worker **suspended** with the restricted primary token, the AppContainer supplied through `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES`, the Job Object supplied through `PROC_THREAD_ATTRIBUTE_JOB_LIST`, and `PROCESS_CREATION_CHILD_PROCESS_RESTRICTED`. It has no console, and runs on its own desktop that is never shown, created for that one worker and closed with it. This restricted token plus AppContainer plus separate desktop is the combination [Chromium documents](https://chromium.googlesource.com/chromium/src/+/HEAD/docs/design/sandbox.md).
5. `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` allows exactly three inherited handles: worker stdin, worker stdout, and `NUL` for stderr. No Explorer pipe, user-file handle, job handle, token handle, or arbitrary inheritable handle is included. The environment contains only `SYSTEMROOT`; the working directory is the worker's install directory.
6. Before the first resume, the parent verifies job membership and queries the exact memory, CPU, active-process, and UI limits. The worker then re-queries its current job and token, checks that it is not elevated, preloads a bounded core set of trusted in-memory fonts for SVG requests only, and applies child-process and extension-point-disable mitigations before reading untrusted input.
7. The existing parent wall-clock timeout terminates and reaps the whole job. Closing the parent handles also kills the job and removes the worker's desktop.

Unsafe Win32 FFI is confined to `src/windows_sandbox/`; the rest of the crate denies unsafe code. `windows-sys` 0.52.0 is exact-pinned under MIT OR Apache-2.0.

## Deliberate limits

- **The AppContainer can still read shared program files.** It cannot open the owner's documents, but Windows lets every AppContainer read most of the Windows and Program Files folders, and anything else whose permissions name `ALL APPLICATION PACKAGES`. The stricter "less privileged" AppContainer would close this, at the risk of system DLLs not loading.
- The worker's desktop lives in the owner's window station, so station-wide objects such as the clipboard are held back by the Job Object's UI limits, not by the desktop.
- Microsoft documents that `PROCESS_CREATION_CHILD_PROCESS_RESTRICTED` is only fully effective in sandboxed applications that cannot access privileged process handles. The one-process Job Object limit and lack of breakaway are the primary child-process boundary; the creation policy is defense in depth.
- **What changed when the firewall filters went (2026-12-22).** The old filters also refused opening and binding a socket at all. An AppContainer may be able to open one, but Windows blocks its traffic. The block is now Windows' own standing rule instead of ours, so an administrator could exempt this container from the loopback part. Preview refuses to start a worker if the firewall service is stopped.
- The profile leaves an empty folder under `%LOCALAPPDATA%\Packages` and a registry entry. `preview-worker.exe --remove-profile` removes both; the next preview recreates them.
- **The admin-rights problem this replaced.** Preview used to add Windows Filtering Platform filters for each worker. Microsoft's [default access rules](https://learn.microsoft.com/en-us/windows/win32/fwp/access-control) only let administrators, network configuration operators and a few services do that, so every file would have been refused on a normal account. The Windows CI runner is an administrator, so CI could not show it. **The AppContainer replacement has not run on Windows yet.**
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

Use a normal PowerShell window, **not** "Run as administrator": an administrator window would hide the problem this design fixes.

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

- the firewall service is running and the AppContainer profile opens without administrator rights;
- restricted-token AppContainer process creation, the worker's own desktop, and explicit three-handle inheritance work;
- the parent verifies job assignment and exact default limits before resume;
- the worker re-queries its job and confirms a non-elevated AppContainer token with no capabilities;
- the worker cannot read a private file the parent just made;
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
- closing Preview removes the worker;
- the parent remains responsive and shows the fallback after a crash or timeout.

For a deliberate exhaustion test, use a disposable VM or a non-production account and a known hostile PDF/decompression fixture from the test suite. Verify that the worker alone dies, the parent survives, no output file is created, and no network connection is observed in Resource Monitor. Do not run a decompression bomb on the owner's only workstation without a snapshot and a way to stop it.

### 5. Record the result before integration

Record the Windows build, worker SHA-256, exact commands, test counts, self-test output, observed memory/CPU behavior, and any errors in the PR. Explorer hooking and production use remain blocked until this runbook passes. Re-run it after changing the worker path, token/job/AppContainer code, dependency versions, endpoint-security policy, or Windows version.

For syntax colors, read-only rendering, Open in handoffs, default-app preservation, accessibility, and Sketch availability, also complete [OWNER-TEST.md](OWNER-TEST.md). Those steps are unrun acceptance tests, not reported results.
