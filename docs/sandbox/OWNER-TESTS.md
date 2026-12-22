# Sandbox — owner test list (Windows PC)

What to run on the owner's PC when she is back (about 2027-01-03). Nothing in the sandbox has
been run on Windows hardware yet; CI runs the Job Object tests on a GitHub Windows runner only.
**No result in any sandbox document counts as verified until it comes from this list.**

How to use it:

- Do Part A first. It changes nothing on the system and needs no administrator rights.
- Part B makes small, reversible changes and needs an administrator prompt. Only run it after
  saying yes to it in the project chat; each step has its undo command next to it.
- Part C (V-tests) waits for the broker (phase S2). It is listed so the full plan is in one place.
- Save every output under `D:\LyfeOS\sandbox\test-results\<date>\` and paste the short summary
  lines into the project chat. Glance at the files before sharing: they contain the PC name and
  user name.
- If a command says "Access denied", write that down and move on. Do not re-run it as
  administrator unless the step says so.

All commands are for **Windows PowerShell or PowerShell 7, as your normal user**, unless marked.

## Part A — read-only, no administrator (about 20 minutes)

### A0. Results folder and disk check

```powershell
$d = Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='D:'"
"{0} free of {1} GB, {2}" -f [math]::Round($d.FreeSpace/1GB,1), [math]::Round($d.Size/1GB,1), $d.FileSystem
$r = "D:\LyfeOS\sandbox\test-results\$(Get-Date -Format yyyy-MM-dd)"
New-Item -ItemType Directory -Force $r | Out-Null; $r
```

Expect: NTFS, at least 20 GB free. Undo: delete the folder.

### A1. Edition, build and security baseline (V1, answers Q1)

```powershell
$cv = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$dg = Get-CimInstance -Namespace root\Microsoft\Windows\DeviceGuard -ClassName Win32_DeviceGuard
$sb = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State' -ErrorAction SilentlyContinue
$mp = Get-MpComputerStatus
[pscustomobject]@{
  Edition            = $cv.EditionID
  Version            = $cv.DisplayVersion
  Build              = "$($cv.CurrentBuild).$($cv.UBR)"
  HypervisorPresent  = (Get-CimInstance Win32_ComputerSystem).HypervisorPresent
  VbsStatus          = $dg.VirtualizationBasedSecurityStatus   # 0 off, 1 configured, 2 running
  VbsServicesRunning = ($dg.SecurityServicesRunning -join ',') # 2 = Memory Integrity (HVCI)
  SecureBoot         = $sb.UEFISecureBootEnabled
  DefenderRealtime   = $mp.RealTimeProtectionEnabled
  DefenderService    = $mp.AMServiceEnabled
} | Tee-Object -FilePath "$r\A1-baseline.txt"
```

Expect: `Edition` says `Core` (Home) or `Professional` (Pro). This replaces the "Pro I think"
note (A-26). Keep the file: V17 compares against it later. TPM state needs administrator, so it
is in Part B.

### A2. Graphics adapters (V2, answers Q2)

```powershell
Get-CimInstance Win32_VideoController |
  Select-Object Name, DriverVersion, Status, PNPDeviceID, CurrentHorizontalResolution |
  Tee-Object -FilePath "$r\A2-adapters.txt"
```

Expect: two adapters, the RX 9060 XT and "AMD Radeon(TM) Graphics" (the Ryzen 5 9600X iGPU).
If only the RX 9060 XT is listed, the iGPU is off in the UEFI setup (A-27 is then false); note
it, and do not change UEFI settings for this test.

### A3. Optional Windows features (answers Q3, V21 starting point)

```powershell
Get-CimInstance Win32_OptionalFeature |
  Where-Object Name -in 'Containers-DisposableClientVM','Microsoft-Hyper-V-All',
                        'VirtualMachinePlatform','Microsoft-Windows-Subsystem-Linux' |
  Select-Object Name, InstallState | Tee-Object -FilePath "$r\A3-features.txt"
```

`InstallState` 1 = enabled, 2 = disabled. Nothing needs enabling: Tier 1 uses none of them.

### A4. Permissions on D:\ (answers Q5, input for V10)

```powershell
icacls D:\ | Tee-Object -FilePath "$r\A4-acl-root.txt"
if (Test-Path D:\LyfeOS) { icacls D:\LyfeOS | Tee-Object -FilePath "$r\A4-acl-lyfeos.txt" }
```

What matters: whether `BUILTIN\Users` or `Authenticated Users` can write at the root. If they
can, every standard account, including a future `sandbox-agent`, can write there too, and S2
must add a deny for the sandbox accounts.

### A5. Games with anti-cheat (answers Q4, input for V3 and V15)

Write down, in `$r\A5-games.txt`, each game you play that uses anti-cheat (for example Easy
Anti-Cheat, BattlEye, Vanguard, Ricochet) and which two games to use for the FPS baseline.

### A5b. Remaining questions (Q6, Q7, Q9, Q10)

```powershell
whoami /groups | Select-String 'S-1-5-32-544' | Tee-Object "$r\A5b-admin.txt"   # a line = your account is an administrator (Q6)
$c = Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='C:'"
"C: free {0} GB" -f [math]::Round($c.FreeSpace/1GB,1) | Tee-Object -Append "$r\A5b-admin.txt"   # Q10
```

And in `$r\A5-games.txt`: how you use T3 Code today (desktop app or `t3 serve`, which agents)
(Q7), and how many monitors you have and whether any is plugged into the motherboard (Q9).

### A6. Job Object tests on your PC (first real Windows run on your hardware)

Needs Git and the Rust MSVC toolchain, which the Explorer work already uses. A separate worktree
keeps your own checkout untouched.

```powershell
rustup show active-toolchain   # expect ...-x86_64-pc-windows-msvc
cd <your LyfeOS clone>
git fetch origin claude/project-thread-nb54zv-sandbox-core
git worktree add D:\LyfeOS\worktrees\sandbox-core FETCH_HEAD
cd D:\LyfeOS\worktrees\sandbox-core\apps\sandbox
cargo test --locked 2>&1 | Tee-Object -FilePath "$r\A6-cargo-test.txt"
```

The Windows tests start hidden `cmd.exe` / `ping 127.0.0.1` processes inside a Job Object
(no window opens), then check that the CPU, memory and process limits read back, that a hard stop
kills the whole process tree, and that closing the job kills what is left. Expect
`test result: ok` for every group, including `windows_job`. Afterwards, in Task Manager there
should be no `ping.exe` left.

Undo: `git worktree remove D:\LyfeOS\worktrees\sandbox-core`.

### A6b. File protection of the Sandbox window

In a **normal, not administrator** PowerShell, in `apps\sandbox` of a checkout that has the file
protection:

```powershell
cargo test --locked --test windows_files 2>&1 | Tee-Object -FilePath "$r\A6b-files.txt"
```

Expect `1 passed`. It makes one private file in `%LOCALAPPDATA%\LyfeOS\Sandbox`, checks that a
contained program cannot read, change or delete it, that an uncontained one can, and removes it.
Then open Sandbox, choose a program and a folder, and press Start: "Protect my files" must get a
green tick. For Admin mode, make the folder `C:\sandbox-admin-test` from an
**administrator** PowerShell and choose it. Start must refuse with Admin off. With Admin on,
Windows asks once and the program starts. After Stop all, `icacls C:\sandbox-admin-test` must
show no `S-1-15-2-` line. Undo: delete that folder.

### A7. Obscura check (optional; only if you want the headless browser)

Download `obscura-x86_64-windows.zip` (the plain one, **not** `-stealth`) from
https://github.com/h4ckf0r0day/obscura/releases into
`D:\LyfeOS\sandbox\tools\obscura\<version>\` and unzip it there. Defender scans it as usual; do
not add an exclusion.

- **T1 — what was downloaded**
  ```powershell
  cd D:\LyfeOS\sandbox\tools\obscura\<version>
  Get-ChildItem | Select-Object Name, Length | Tee-Object "$r\T1-files.txt"
  Get-FileHash .\obscura.exe -Algorithm SHA256 | Tee-Object -Append "$r\T1-files.txt"
  Get-AuthenticodeSignature .\obscura.exe | Select-Object Status, SignerCertificate |
    Tee-Object -Append "$r\T1-files.txt"
  .\obscura.exe --version | Tee-Object -Append "$r\T1-files.txt"
  ```
  The SHA-256 becomes the pin in the tool catalogue. "NotSigned" is a finding, not a failure.
- **T2 — real memory use** (the README gives no figure)
  ```powershell
  $p = Start-Process .\obscura.exe -ArgumentList 'fetch','https://example.com','--dump','text' `
         -NoNewWindow -PassThru -RedirectStandardOutput "$r\T2-page.txt"
  $peak = 0; while (-not $p.HasExited) { $p.Refresh(); $peak = [math]::Max($peak, $p.PeakWorkingSet64); Start-Sleep -Milliseconds 100 }
  "peak working set: {0:N0} MB, exit {1}" -f ($peak/1MB), $p.ExitCode | Tee-Object "$r\T2-memory.txt"
  ```
- **T3 — private addresses refused by default**
  ```powershell
  .\obscura.exe fetch http://192.168.1.1 --dump text 2>&1 | Tee-Object "$r\T3-private.txt"
  ```
  Expect an error saying the address is blocked, without the request being sent. Undo for A7:
  delete the folder.

## Part B — needs an administrator prompt (ask first)

Only after a yes in the project chat. Each step creates one clearly named thing and removes it
at the end. Nothing here touches Defender, Secure Boot, TPM settings, drivers or games.

### B1. TPM state (completes V1)

In an **administrator** PowerShell: `Get-Tpm | Select-Object TpmPresent, TpmReady, TpmEnabled |
Tee-Object "$r\B1-tpm.txt"`. Read-only.

### B2. Network rule check (N1–N3, tests assumption A-32)

Checks the core network idea: a firewall block rule scoped to one account stops that account's
internet traffic, leaves your own traffic alone, and does not affect loopback (127.0.0.1).

Setup, in an **administrator** PowerShell:

```powershell
$pw = Read-Host -AsSecureString "Temporary password for the test account"
New-LocalUser -Name lyfeos-ntest -Password $pw -Description "LyfeOS sandbox network test (delete after)"
$sid = (Get-LocalUser lyfeos-ntest).SID.Value
New-NetFirewallRule -DisplayName "LyfeOS sandbox test N" -Direction Outbound -Action Block `
  -LocalUser "D:(A;;CC;;;$sid)" | Out-Null
```

Then:

- **N1 — the test account is blocked.** In a normal PowerShell:
  `runas /user:lyfeos-ntest powershell` (a new window opens; that is expected, you are at the
  keyboard). In that window:
  `Test-NetConnection example.com -Port 443 | Select-Object TcpTestSucceeded`.
  Expect `False`.
- **N2 — loopback is not blocked (A-32).** In your own normal PowerShell:
  `$l = [System.Net.Sockets.TcpListener]::new([ipaddress]::Loopback, 47999); $l.Start()`.
  In the test-account window: `Test-NetConnection 127.0.0.1 -Port 47999 | Select-Object TcpTestSucceeded`.
  A-32 predicts `True`. If it is `False`, the design gets simpler (write it down). Then `$l.Stop()`.
- **N3 — your own traffic is untouched.** In your own window:
  `Test-NetConnection example.com -Port 443 | Select-Object TcpTestSucceeded`. Expect `True`.

Write the three answers into `$r\B2-network.txt`.

Undo, in the **administrator** PowerShell (check both lines print nothing afterwards):

```powershell
Remove-NetFirewallRule -DisplayName "LyfeOS sandbox test N"
Remove-LocalUser -Name lyfeos-ntest
Get-NetFirewallRule -DisplayName "LyfeOS sandbox test N" -ErrorAction SilentlyContinue
Get-LocalUser lyfeos-ntest -ErrorAction SilentlyContinue
```

Windows keeps the account's profile folder under `C:\Users\lyfeos-ntest` if the account ever
logged on interactively. `runas` creates it; remove it from Settings > Accounts > Other users if
it is listed, or leave it (it is inert).

## Part C — after the broker exists (phase S2 onwards)

These are the acceptance tests in [ARCHITECTURE.md §10.1](ARCHITECTURE.md). They need code that
is not written yet, so they are listed only to show where each one fits.

| Test | Needs | When |
|---|---|---|
| V1, V2 | Part A1, A2 | Now |
| V4 input isolation, V5 focus, V9 emergency stop | Broker, sandbox account, non-interactive station | S2 |
| V6 CPU cap, V7 memory cap | Broker plus a load generator | S2 (A6 only checks that the limits are set) |
| V8 GPU assignment | iGPU confirmed by A2 | S3 |
| V3 gaming baseline, V15 anti-cheat | Games from A5 | S3, before any default changes |
| V10 file isolation | A4 results plus broker ACLs | S2 |
| V11 network | B2 results plus broker firewall rules and egress proxy | S2 |
| V12 persistence, V13 audit, V14 Defender | Broker | S2 |
| V16 start-up cost | Broker | S2 |
| V17 no weakening, V18 reversibility | A1 baseline, installer | S2 |
| V19, V20 Strict | Throwaway accounts, Low integrity | S2b |
| V21 no Pro dependency | Tier 1 build; A3 shows which features are on | S2 |
| T1–T3 tools | A7 | Now (optional) |
