# Sandbox — architecture (P3)

Status: **proposal, docs only, nothing implemented or tested.** Written 2026-12-20 from
`ROADMAP.md` (P3 Sandbox row), `AGENTS.md`, `docs/ARCHITECTURE.md` and section 10 of the
owner's roadmap update. Sources were read on 2026-12-20 and are listed in [§13](#13-sources).

Every statement that has not been checked on the owner's PC or in a cited primary source is
tagged **[A-n]** and collected in the [assumption register](#11-assumption-register). Nothing
in this document may be quoted as a measured Windows, GPU, gaming or anti-cheat result.

---

## 1. Goal and non-goals

**Goal.** Run T3 Code and other AI-assisted development workflows (coding agents, builds,
test runs, optional GUI automation) so that they cannot disturb or compromise the owner's
primary desktop, files, credentials, games or GPU budget, and so that the owner can see,
cap, audit and instantly stop everything they do.

Roadmap requirements (section 10 and `ROADMAP.md`), and where this document answers them:

| Requirement | Answered in |
|---|---|
| Independent session or appropriate isolation boundary | §3, §5 |
| Separate input | §3.2, §5.3, V4–V5 |
| Explicit permissions | §7 |
| Resource limits, CPU and RAM budgets | §5.4, V6–V7 |
| Audit logs | §8 |
| Emergency stop | §9, V9 |
| Verified GPU assignment, verified iGPU preference | §5.5, V8 |
| State what is isolated vs only visually separated | §3, §4 table |

**Non-goals.**
- Not a UI feature. A window, a second desktop or a virtual monitor is never counted as isolation.
- No kernel drivers, injection, hooking of other processes, anti-cheat workarounds, or
  weakening of Defender, Secure Boot, TPM, VBS/Memory Integrity, Windows Update or drivers.
- No arbitrary session time limits (owner rule); stop is always owner-initiated or caused by a cap.
- No mandatory cloud. Cloud agents are allowed only when the owner grants network access.
- No Python runtime. Probes and tooling are PowerShell (built-in) or Rust.

## 2. What runs in the sandbox

**T3 Code** ([S30]) is "the open-source control plane for coding agents" (MIT, T3 Tools, Inc.).
It runs agent CLIs that are installed and signed in on the same machine (Claude Code, Codex,
OpenCode and other ACP agents) and exposes them through a desktop app, a web app, or a `t3`
server (`t3 serve` in the foreground, `t3 up` as a background service) ([S30], [S32]).

Two facts from its own docs drive this design:

1. **T3 Code's permission modes are not a security boundary.** It offers Supervised,
   Auto-accept edits, Auto and Full access. **The default for new threads is Full access**, and
   "Providers enforce permissions differently", so enforcement is delegated to each agent
   ([S31]). The sandbox must therefore enforce limits *below* T3 Code, at the OS level.
2. **T3 Code can be served and viewed from a browser** ([S30], [S32]). That allows the agent
   side to run with no window on the owner's desktop at all while she watches and steers it
   from her own browser. The `--lan`, Tailscale and T3 Connect options expose the server
   beyond the machine; they stay **off** unless explicitly granted ([S32]).

Other workloads in scope: `cargo`/`git`/Node builds started by agents, repository test suites,
and later GUI or "computer-use" style automation. Local LLM inference stays in the host AI
service (P3 AI / JARVIS) and is reached over a scoped endpoint, see §5.6.

## 3. What "isolated" means here

### 3.1 Microsoft's own list of security boundaries

Microsoft services vulnerabilities only across boundaries it names ([S1]). Relevant ones:

| Boundary (MSRC wording, [S1]) | Meaning |
|---|---|
| Process | An unauthorised user-mode process cannot access or tamper with another process's code and data. |
| User | One user cannot access or tamper with another user's code and data without authorisation. |
| Session | One logon session cannot access another session without authorisation. |
| AppContainer sandbox | A sandboxed AppContainer process cannot affect code and data outside the sandbox beyond its granted capabilities. |
| Virtual machine | An unauthorised Hyper-V guest cannot access another guest. |
| Kernel | A non-admin user-mode process cannot tamper with kernel code and data. |

MSRC also says: "By default, components are not considered boundaries unless explicitly named
as such", and lists UAC, AppLocker, Controlled Folder Access and others as defence-in-depth
only ([S1]). **Desktops, window stations, virtual displays and Job Objects are not named, so this
design treats them as defence-in-depth or resource controls, never as boundaries.**
Administrators are part of the trusted computing base ("Administrator to Kernel" is not a
boundary), so **sandboxed code must never run as an administrator on the host.**

### 3.2 Four separate properties

The roadmap words "separate session" and "separate input" mix four things. This design tracks
them separately, because each mechanism gives a different subset:

| Property | Question it answers |
|---|---|
| **Security isolation** | Can sandboxed code read or change the owner's files, credentials, processes or kernel? |
| **Input isolation** | Can sandboxed code inject keystrokes/mouse into the owner's apps, or receive her real keystrokes? |
| **Visual separation** | Do sandbox windows appear on, or steal focus from, the owner's desktop? |
| **Resource isolation** | Can sandboxed work starve games, the desktop or the AI service of CPU, RAM, disk, network or GPU? |

Relevant primary facts:

- "The interactive window station is the only window station that can display a user
  interface or receive user input … All other window stations are noninteractive" ([S18]).
- Within the interactive station only one desktop, the input desktop, receives user input at a
  time; window messages and hooks are confined to one desktop ([S19]). A desktop is a securable
  object, but is not on MSRC's boundary list ([S1]).
- `SendInput` is subject to UIPI: a process may only inject input into processes at equal or
  lower integrity ([S17]). UIPI does not stop a medium-integrity process from typing into the
  owner's medium-integrity apps on the same desktop.
- In AppContainer, "Some resources, such as keyboard and mouse, are always available to the
  AppContainer" ([S12]). **AppContainer alone is not input isolation.**
- A virtual display driver adds a monitor to the same desktop of the same session (IddCx,
  [S22]). It provides **visual separation only**: same session, same input stack, same cursor,
  same files, same GPU scheduler.

## 4. Options compared

Legend: ✅ provided by the mechanism (cited), ⚠️ partial or needs configuration, ❌ not provided.

| | Windows Sandbox | Separate Windows user, non-interactive station | Hyper-V VM | AppContainer + restricted token + Job Object (same user) | WSL2 | Virtual display driver |
|---|---|---|---|---|---|---|
| Security boundary (MSRC) | ✅ VM, separate kernel ([S2]) | ✅ User (+ process) ([S1]) | ✅ VM ([S1]) | ✅ AppContainer ([S1]); Job Object is not a boundary | ⚠️ VM, but defaults mount all fixed drives and allow launching Windows processes ([S10]) | ❌ none |
| Kernel exploit contained | ✅ separate kernel | ❌ shared kernel | ✅ | ❌ shared kernel | ⚠️ separate Linux kernel; Windows interop on by default | ❌ |
| Input isolation | ✅ guest has its own input stack; host input only when viewer focused **[A-1]** | ✅ non-interactive station cannot receive user input ([S18]); synthetic input stays there **[A-2]** | ✅ guest input stack | ❌ keyboard/mouse always available ([S12]); UIPI only blocks higher-integrity targets ([S17]) | ⚠️ CLI none; WSLg windows appear on host desktop ([S10] `guiApplications`) | ❌ |
| Visual separation | ⚠️ viewer window on host when connected ([S4] `connect`) | ✅ no UI can be shown ([S18]) | ⚠️ viewer window | ❌ windows on owner's desktop | ⚠️ WSLg windows on host | ✅ visual only |
| GPU access | vGPU (GPU-PV) on/off; off = WARP software rendering ([S3]); no adapter choice documented **[A-3]** | Host GPUs via normal WDDM; per-app preference iGPU/dGPU ([S24], [S25]) **[A-4]** | No supported GPU on client: GPU-P documented for Windows Server 2025 and listed datacentre GPUs only, RX 9060 XT not listed ([S8]) | Same as left column | GPU-PV projects **all** host GPUs, "no partitioning … or limit" ([S9]); ROCm 7.2.1 on WSL lists RX 9060 XT ([S11]) | IddCx render adapter can be set to a preferred GPU, e.g. iGPU ([S23]) |
| CPU / RAM caps | RAM: `MemoryInMB` (min 2048) ([S3]); **no CPU cap option** ([S3]) | ✅ Job Object hard CPU cap ([S14]), job memory, process count, net rate ([S15]) | ✅ VM processor and memory settings **[A-5]** | ✅ Job Object | `.wslconfig` `memory`, `processors` ([S10]) | n/a |
| Startup cost | Seconds, boots clean image each time ([S2]) **[A-6]** | Process start, sub-second **[A-6]** | Full OS boot, tens of GB disk, needs install media | Process start | Seconds for first distro start **[A-6]** | n/a |
| Persistence | Disposable; only mapped writable folders persist ([S2], [S3]) | Persistent profile | Persistent | Persistent | Persistent | n/a |
| Concurrency | One instance at a time ([S6]) | Many | Many | Many | One utility VM for all distros **[A-7]** | n/a |
| Windows edition | Pro, Enterprise, Education; **not Home** ([S2]) | All editions | Pro, Enterprise ([S7]) | All | All (Virtual Machine Platform) **[A-8]** | All (driver install needs admin) |
| Main security risks | Mapped writable folders, networking on by default, clipboard on by default, vGPU raises attack surface ([S3]) | Shared kernel; default ACLs may expose secondary drives **[A-9]**; account can self-persist (scheduled tasks, Run keys) | Large surface to maintain; guest patching | Compatibility breaks push users to widen capabilities | Automount of C:/D: and Windows interop by default ([S10]) | Installs a driver; gives a false sense of isolation |
| Defender / Secure Boot / anti-cheat fit | Uses the Windows hypervisor. Does not touch Defender or Secure Boot. Enabling virtualisation features may cost some gaming performance per Microsoft's gaming guidance ([S27], [S28]); anti-cheat must be tested **[A-10]** | No hypervisor needed; nothing changes system-wide except one local account | Same as Windows Sandbox | Nothing system-wide | Same hypervisor concern as Windows Sandbox | Adds a display device; some games and anti-cheat react to display topology **[A-11]** |

Notes on the rows:

- **Windows Sandbox** ([S2]–[S6]): hardware virtualisation with a separate kernel; pristine and
  disposable each run. Since Windows 11 24H2 the Store version has a `wsb` CLI with `start`,
  `list`, `exec`, `stop`, `share`, `connect` and `ip`; `exec` "requires an active user session"
  for `-r ExistingLogin`, process I/O is not returned, and `stop` "terminates the sandbox
  process, releases its resources" ([S4], [S5]). Settings worth knowing: networking, clipboard
  and audio input are **on by default**; mapped folders are writable by default and writes
  persist after disposal ([S3]).
- **Separate user session.** Fast user switching keeps several users logged on with their apps
  running ([S36]), but only one console session owns the local keyboard, mouse and display
  ([S20]). A second *interactive* session is therefore not usable at the same time as the
  owner's on client Windows without RDP tricks, which this project rejects (licence terms and
  patched system files). The practical form is a **separate local account whose processes run
  in a non-interactive window station**, for example through a Task Scheduler S4U logon
  ("the task will run in a non-interactive desktop", [S21]) or a broker service, see §5.
- **Hyper-V VM.** Strongest and most flexible, but needs Pro/Enterprise ([S7]), Windows install
  media and tens of GB, which `AGENTS.md` currently forbids ("no ISO/VM now"). GPU partitioning
  is documented "Applies to: Windows Server 2025" with a short list of NVIDIA datacentre GPUs and
  AMD Radeon PRO V710 ([S8]). The client `*-VMGpuPartitionAdapter` routes seen in community guides
  are undocumented for client Windows and need host driver files copied into the guest
  **[A-12]**. They are rejected.
- **AppContainer / restricted tokens / Job Objects.** AppContainer is a real MSRC boundary with
  capability-based file, network and device access ([S1], [S12]), but it does not separate
  input ([S12]) and most developer toolchains installed per-user will not run in it without
  wide grants **[A-13]**. Win32 app isolation, the packaged way to use it, is still marked
  preview ([S13]). Job Objects are the resource and kill mechanism, not a boundary: hard CPU
  cap per scheduling interval ([S14]), outbound bandwidth cap ([S15]), UI restrictions such as
  no clipboard, no desktop switching, no display-settings changes, no USER handles from outside
  the job ([S16]).
- **WSL2.** Real VM, but its defaults are the opposite of isolation: fixed drives are
  automounted under `/mnt` and Linux can launch Windows processes (`[automount] enabled`,
  `[interop] enabled`, both `true` by default) ([S10]). GPU-PV projects every host GPU with no
  partitioning or limits ([S9]), so "verified GPU assignment" is not achievable there.
- **Virtual display drivers.** IddCx drivers are user-mode (UMDF) and run in Session 0 ([S22]);
  the virtual monitor is part of the owner's desktop. `IddCxAdapterSetRenderAdapter` lets the
  driver prefer a render GPU, honoured "where possible" ([S23]), so a virtual monitor rendered
  by the iGPU is technically possible. An audited candidate exists (VirtualDrivers
  Virtual-Display-Driver, MIT, SignPath-signed, [S34]) but it is **not adopted**: it isolates
  nothing, and installing it changes display topology, which `AGENTS.md` forbids agents to do
  without approval.

## 5. Recommended design

### 5.1 Decision

Two tiers, one broker, one permission and audit model:

| Tier | Mechanism | Use it for | Default? |
|---|---|---|---|
| **Tier 1 — Account sandbox** | Dedicated standard local account `sandbox-agent`, processes in a broker-owned non-interactive window station, inside a broker-owned Job Object | T3 Code server and agents working on the owner's own repositories | **Yes** (works on every edition, sub-second start, persistent toolchains) |
| **Tier 2 — Disposable VM** | Windows Sandbox, configured by the broker through `wsb` | Running untrusted code (unknown repos, install scripts), GUI automation / computer-use, anything that needs a separate kernel | On demand, **only if the edition is Pro or higher** (open question Q1) |

Not chosen now, with the reason:

- **Persistent Hyper-V VM** — needs install media and a VM image (forbidden for now by
  `AGENTS.md`), Pro edition, and has no supported GPU on client Windows ([S8]). Revisit after
  P4 if Tier 2's disposability becomes a real limitation.
- **WSL2** — optional later profile for Linux-only toolchains, only with `automount` and
  `interop` disabled and `guiApplications=false` ([S10]); never the default, because GPU
  assignment cannot be verified ([S9]).
- **AppContainer** — kept as an opt-in hardening layer *inside* Tier 1 for individual tools that
  pass a compatibility test (phase S5), not as the main boundary.
- **Virtual display** — at most a viewing surface for a Tier 2 viewer window. Never isolation.

What each tier actually isolates:

| Property | Tier 1 Account sandbox | Tier 2 Disposable VM |
|---|---|---|
| Owner's files | **Isolated** by the user boundary, *if* ACLs are correct (V10, [A-9]) | **Isolated** except mapped folders |
| Owner's credentials, browser sessions, SSH keys, tokens | **Isolated** (separate profile and DPAPI) **[A-14]** | **Isolated** |
| Owner's processes | **Isolated** (user + process boundary, [S1]) | **Isolated** |
| Kernel | **Shared.** A kernel or driver exploit escapes | **Separate kernel** ([S2]) |
| Input (both directions) | **Isolated** by non-interactive station ([S18]) [A-2] | **Isolated** by guest input stack [A-1] |
| Visual | **Nothing shown** on the owner's desktop | Viewer window only when she opens it |
| Clipboard | Blocked by Job UI limits ([S16]) | Disabled in config ([S3]) |
| Network | Shared host stack; on/off and bandwidth per §7 | Separate virtual NIC, on/off ([S3]) |
| CPU, RAM | Hard caps (Job Object) | RAM cap only; CPU via in-guest job **[A-15]** |
| GPU | Assigned by preference, verified by counters (§5.5) | None by default (WARP) |
| Survives stop | Profile and workspace | Only mapped writable workspace |

### 5.2 Components

```
 Owner's session (interactive, WinSta0)          Session 0 / non-interactive
 ┌──────────────────────────────────────┐        ┌─────────────────────────────────────────┐
 │ Sandbox app (tray + panel, unelevated)│ pipe   │ Sandbox Broker service (demand-start)   │
 │  • consent prompts  • stop hotkey     │◀──────▶│  • owns Job Objects and window station  │
 │  • status, caps, audit viewer         │ ACL'd  │  • starts processes as sandbox-agent    │
 │ Browser → http://127.0.0.1:<port>     │        │  • writes the audit log                 │
 └──────────────┬───────────────────────┘        │  • drives `wsb` for Tier 2              │
                │ loopback HTTP (T3 UI)           └───────┬──────────────────────┬──────────┘
                ▼                                         │                      │
 ┌──────────────────────────────────────┐                ▼                      ▼
 │ Tier 1: sandbox-agent account         │   ┌──────────────────────┐  ┌──────────────────┐
 │ window station "Sandbox" (no input)   │   │ Job Object (caps,    │  │ Tier 2: Windows  │
 │ t3 serve → agents → git/cargo/node    │◀──│ kill-on-close, UI    │  │ Sandbox via wsb  │
 │ workspace D:\LyfeOS\sandbox\work\…    │   │ limits)              │  │ (own kernel)     │
 └──────────────────────────────────────┘   └──────────────────────┘  └──────────────────┘
```

- **Sandbox Broker** — small Rust Windows service, **demand-start** (runs only while a sandbox
  session exists; no resident service, consistent with `AGENTS.md`). Runs as LocalSystem because
  it must create tokens for `sandbox-agent` and own objects the sandbox cannot touch. It is the
  trusted computing base of this design, so it stays small: no network listener, no plugin
  loading, fuzzed message parser, and two named pipes: a control pipe whose DACL admits only the
  owner's SID (start, stop, approve), and a request pipe for `sandbox-agent` that accepts only
  "request grant" and "report status" messages and can never approve anything.
  Installing it is a privileged, consented, reversible step (§10 S2).
- **Sandbox app** — runs unelevated in the owner's session: consent prompts, live caps, audit
  viewer, stop button and stop hotkey. Because sandboxed code has no access to WinSta0, it
  cannot click these prompts (V4).
- **`sandbox-agent` account** — standard user, not in Administrators, no password logon allowed
  interactively (deny "log on locally" and "log on through Remote Desktop" via local policy)
  **[A-16]**. Its profile holds agent CLIs and their own credentials, which the owner signs in
  separately; the owner's tokens are never copied in.
- **Workspace** — `D:\LyfeOS\sandbox\work\<project>` (git worktrees of the owner's repos).
  Write access is granted per project; everything else on disk is denied by explicit ACL.

### 5.3 Input and visual separation in practice

- Tier 1 processes start in a broker-created window station and desktop (not WinSta0). Because
  the broker is a service, that station lives in Session 0, which Windows reserves for services
  so that they are protected from application code ([S35]). Sandboxed code there is still
  separated from services by the user and process boundaries, but not by a session boundary
  **[A-25]**. The fallback, if S2 finds this unacceptable, is an S4U scheduled task that runs as
  `sandbox-agent` "in a non-interactive desktop" ([S21]), with the broker still owning the job. They can
  create windows, but nothing can display them or deliver user input to them ([S18]). T3 Code is
  started with `t3 serve` bound to loopback and the owner views it in her browser.
- Sandbox processes are also in a Job Object with `JOB_OBJECT_UILIMIT_HANDLES`, `DESKTOP`,
  `DISPLAYSETTINGS`, `SYSTEMPARAMETERS`, `EXITWINDOWS`, `GLOBALATOMS`, `READCLIPBOARD`,
  `WRITECLIPBOARD` ([S16]), so even if a process reached another desktop it could not switch
  desktops, read the clipboard or change display settings.
- Agents that need a GUI to automate (browser testing, computer-use) run in **Tier 2**, where
  synthetic input lands in the guest. The owner opens the viewer with `wsb connect` only when she
  wants to watch ([S4]); it can sit on any monitor, including one driven by the iGPU.
- Focus stealing: Tier 1 has no windows on the owner's desktop at all; Tier 2's viewer is opened
  by the owner. V5 measures foreground changes during a game.

### 5.4 Resource budgets (defaults)

Host: Ryzen 5 9600X, 6 cores / 12 threads, 65 W ([S26]); 16 GB DDR5; RX 9060 XT 16 GB.
Project default resident budget for AI is 4 GiB (project decision, see memory/PR notes).

| Budget | Normal | Gaming mode | Mechanism |
|---|---|---|---|
| CPU (Tier 1) | Hard cap **50 %** of the machine (≈ 6 of 12 threads) | Hard cap **10 %** | `JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP`, CpuRate = % × 100 ([S14]); changed live |
| Priority | Below normal | Idle | Job priority class |
| Committed memory (Tier 1) | **4 GiB** | 4 GiB; active process limit lowered to the current count | Job memory limit **[A-17]** |
| Active processes | 256 | 256 | Job active process limit |
| Outbound bandwidth | Unlimited when network granted | 2 MB/s | Job net rate control ([S15]) |
| Disk I/O | Unlimited | Throttled **[A-18]** | Job I/O rate control |
| Tier 2 RAM | **4096 MB** (Sandbox minimum is 2048, [S3]) | Owner is asked to stop Tier 2 | `MemoryInMB` |
| Tier 2 CPU | In-guest job cap 50 % **[A-15]** | Owner is asked to stop Tier 2 | No host-side option in `.wsb` ([S3]) |
| GPU | iGPU only (§5.5) | iGPU only; dGPU grants suspended | Preference + verification |
| VRAM | Not capped: Windows has no supported per-process VRAM quota **[A-19]**, so GPU safety comes from *assignment*, not quotas | | |

Gaming mode is a signal from the Resource Engine (P4) or Monitor; until those exist the owner
toggles it in the Sandbox app. Sum check for the 16 GB machine: AI 4 GiB + Tier 1 4 GiB leaves
about 8 GiB for Windows and a game; Tier 1 and Tier 2 together are allowed only outside gaming
mode. These defaults are owner-adjustable and must be re-measured (V6, V7, V16).

### 5.5 GPU assignment and iGPU preference

Facts: the 9600X has "AMD Radeon Graphics" with 2 graphics cores at 2200 MHz ([S26]). That is
enough for compositing a browser or a viewer window, not for LLM inference. Whether it is
enabled at all on the owner's board, and how much system RAM it reserves, is unknown (Q2) **[A-20]**.

Policy:

1. **Default `gpu = none-or-igpu`.** Tier 1 agents and builds do not need a GPU. Anything that
   does create a device gets the iGPU.
2. **Preference mechanism.** Windows per-app GPU preference ("Power saving" maps to the
   minimum-power GPU, the iGPU; `DXGI_GPU_PREFERENCE_MINIMUM_POWER` is defined as "such as an
   integrated graphics processor" [S24]) set in the **`sandbox-agent` user's** settings for each
   sandboxed executable, and an app preference overrides the system default ([S25]). For
   Vulkan/OpenCL tools that pick devices themselves, the broker sets the tool's own device
   selector (for example llama.cpp's device option) **[A-4]**.
3. **dGPU is a separate, explicit grant** (`gpu = dgpu`), session-scoped, refused while gaming
   mode is on. Local inference normally does not need it, because the host AI service owns the
   RX 9060 XT and the sandbox calls it (§5.6).
4. **Verification, not trust.** The broker enumerates adapters through DXGI (name, vendor,
   LUID, dedicated memory) at session start and samples the Windows GPU performance counters
   `GPU Engine(pid_<PID>_luid_<LUID>_…)\Utilization Percentage` and
   `GPU Process Memory(pid_<PID>_luid_<LUID>_…)\Dedicated Usage` for every PID in the job
   **[A-21]**. Any non-zero dGPU usage by a sandbox PID without a dGPU grant is logged as a
   violation, shown to the owner, and (configurable, default on) triggers a soft stop.
5. **Tier 2:** vGPU **disabled** by default, so the guest uses WARP software rendering on the
   CPU ([S3]) and cannot touch either GPU. Enabling vGPU is a grant with the warning text from
   [S3]; which physical adapter then serves the guest is not documented **[A-3]** and must be
   measured (V8b).

### 5.6 Local inference and cloud agents

- The host AI service (JARVIS / P3 AI, LFM 3 1.7B primary) keeps the RX 9060 XT. The sandbox
  gets an `inference` grant: a loopback URL plus a per-session bearer token, revoked at stop.
  The sandbox never loads models itself and never touches the owner's Unsloth installation.
- Cloud agents (Claude Code, Codex …) need `net.outbound`. Their credentials live in the
  `sandbox-agent` profile, signed in by the owner, so a compromised agent cannot reach her
  personal browser sessions or tokens.

## 6. Threat model

**Assets.** Owner files (`C:\Users\<owner>`, `D:\`), credentials (browser sessions, SSH keys,
GitHub tokens, Windows Hello), game accounts, system integrity (Defender, Secure Boot, TPM,
drivers, updates), availability (game frame times, desktop responsiveness, AI service memory),
privacy (microphone, camera, screen, clipboard).

**Adversaries and failure modes.**

| ID | Threat | Example |
|---|---|---|
| T1 | Misbehaving agent within its grants | Prompt injection from a README or web page makes the agent delete or exfiltrate workspace files |
| T2 | Malicious code run by the agent | `npm install` post-install script, build script of an unknown repo |
| T3 | Resource exhaustion | Runaway build, fork bomb, memory leak, GPU hog during a game |
| T4 | Input and UI hijack | Agent types into the owner's apps, clicks its own consent prompt, steals focus mid-game |
| T5 | Exfiltration | Uploading files or tokens over the network or clipboard |
| T6 | Persistence | Scheduled task, Run key, startup item created by `sandbox-agent` that survives stop |
| T7 | Escalation | Kernel/driver exploit, broker bug, misconfigured ACL |

**Out of scope.** An attacker who is already administrator on the host ([S1]: admin-to-kernel
is not a boundary); physical access; hypervisor zero-days (accepted residual risk for Tier 2);
the agents' cloud providers.

| Threat | Tier 1 control | Tier 2 control | Residual risk |
|---|---|---|---|
| T1 | Writable paths limited to one workspace (worktree; git history lets the owner diff and revert); network off unless granted | Same, plus disposable guest | Damage inside the granted workspace and granted network destinations |
| T2 | User boundary, no admin, Job caps, Defender scanning untouched | Separate kernel | Tier 1: kernel/driver exploits escape → use Tier 2 for untrusted code |
| T3 | Hard CPU cap, memory limit, process limit, gaming-mode throttle, GPU verification | RAM cap, in-guest CPU cap [A-15] | VRAM not quota-limited [A-19]; Tier 2 CPU cap unverified |
| T4 | Non-interactive station ([S18]), Job UI limits ([S16]), consent UI in WinSta0 | Guest input stack | Must be proven by V4/V5 |
| T5 | Network grant default off, bandwidth cap ([S15]), clipboard blocked ([S16]), separate credentials | Networking and clipboard disabled ([S3]) | Hostname allow-lists are not enforceable with built-in firewall (IP-based) **[A-22]**; phase S5 |
| T6 | Post-session persistence scan of `sandbox-agent` (scheduled tasks, Run/RunOnce, Startup folder, services it could not create but checks anyway); findings shown and logged | Disposal | Scan is detection, not prevention |
| T7 | Broker small, no network, DACL'd pipes; ACL audit at setup (V10) | Hypervisor | Broker is LocalSystem: a broker bug is high impact → code review + fuzzing gate. Tier 1 code shares Session 0 with services [A-25] |

## 7. Permission model

Default deny. Each sandbox **profile** (TOML, stored under `D:\LyfeOS\sandbox\profiles\`,
writable only by the owner) lists grants. Grants are **session-scoped** by default, shown in a
consent prompt in the owner's session with the exact paths/hosts, and recorded in the audit log.
"Remember for this project" is allowed for everything except the items marked *never persistent*.

| Permission | Values | Default | Notes |
|---|---|---|---|
| `fs.write` | list of paths | the project worktree only | Applied as explicit ACL grants to `sandbox-agent`, removed at stop |
| `fs.read` | list of paths | toolchain dirs | Read-only ACL grants |
| `net.outbound` | `off` / `on` | `off` | Needed for cloud agents and package installs |
| `net.listen` | loopback port list | T3 port on 127.0.0.1 | LAN / Tailscale / T3 Connect exposure is *never persistent* |
| `inference` | `off` / `on` | `on` (loopback, token) | Host AI service only |
| `gpu` | `none` / `igpu` / `dgpu` | `igpu` | `dgpu` is *never persistent* and refused in gaming mode |
| `secrets` | named secret handles | none | e.g. a fine-grained repo token; injected as env var for one process tree |
| `clipboard` | `off` / `to-host` / `both` | `off` | |
| `tier2.vgpu`, `tier2.network` | `off` / `on` | `off` | Warning text from [S3] shown |
| `cpu`, `ram`, `processes` | numbers | §5.4 | Owner may raise; agents may not |
| `input.host` | — | **not grantable** | Sandbox can never inject into the owner's session |
| `elevation` | — | **not grantable** | Sandbox never runs as admin on the host |

Agents request a grant through the broker; the request and the owner's answer are both logged.
T3 Code's own permission mode is set to **Supervised** in the sandbox profile (its default is
Full access, [S31]) as an extra layer, not as the boundary.

## 8. Audit log

- Written **only by the broker** to `D:\LyfeOS\sandbox\audit\YYYY-MM-DD.jsonl`; ACL: SYSTEM
  write, owner read, `sandbox-agent` no access.
- Append-only JSON Lines, each record carries `prev_sha256` of the previous record so tampering
  or truncation is detectable (V13). A daily file also stores the final hash in the next file.
- Events: session start/stop (tier, profile, caps), every grant request and decision, process
  start/exit (PID, parent, image path, exit code; from Job Object notifications), cap hits
  (CPU throttled, memory limit, process limit), GPU violations, network permission changes,
  emergency stops (trigger, time to all-clear), persistence-scan findings, workspace change
  summary (file count and `git diff --stat`, never file contents).
- Never logged: file contents, secret values, environment variable values, keystrokes.
- Retention: 90 days or 100 MB, whichever comes first; owner can export or clear.
- Optional, off by default: Windows Security auditing (process creation, firewall connection
  events) gives OS-level evidence but changes system-wide audit policy, so it needs a separate
  owner opt-in **[A-23]**.

## 9. Emergency stop

**Triggers** (all reach the broker, never the sandbox):
1. Global hotkey **Ctrl+Alt+Shift+X**, registered by the Sandbox app with `RegisterHotKey`
   and `MOD_NOREPEAT` (F12 is avoided because it "is reserved for use by the debugger",
   [S33]). Configurable; if registration fails the app says so at start-up.
2. Stop button in the Sandbox app and tray menu.
3. CLI `sandbox stop --all` (for JARVIS or a script).
4. Automatic: broker loses the owner's app for more than 10 s while a dGPU grant is active, or a
   GPU violation occurs (configurable).

**Sequence** (target: all sandbox processes gone within **2 s** of the trigger, p95, V9):
1. *Soft* (≤ 1 s): broker asks T3 Code and agents to stop over their console control channel.
2. *Hard*: Tier 1 `TerminateJobObject` on the session job. Processes cannot leave the job
   (breakaway not allowed). Tier 2 `wsb stop --id …` ([S4]).
3. *Sweep*: broker (LocalSystem) terminates any remaining process owned by the `sandbox-agent`
   SID, for example something started through Task Scheduler or COM outside the job.
4. *Revoke*: remove temporary ACL grants, invalidate inference token, disable network grant.
5. *Record*: audit event with trigger, duration and anything that survived step 2.

**Fail-closed.** The job has `KILL_ON_JOB_CLOSE`, so if the broker crashes every Tier 1
process dies with it. The stop path does not depend on the sandbox cooperating, on the Sandbox
app being responsive, or on T3 Code.

## 10. Phased plan

| Phase | Scope | Exit criteria | Needs owner's PC? |
|---|---|---|---|
| **S0** (this PR) | Architecture, threat model, verification plan | Reviewed by owner | No |
| **S1** Probe | Read-only PowerShell probe script (edition, build, adapters, VBS/hypervisor state, Secure Boot/TPM state, D:\ ACLs, free space); no changes to the system | Q1–Q10 answered, baseline saved | Yes, after ~2027-01-03 |
| **S2** Tier 1 MVP | Broker service, `sandbox-agent` account, Job Object caps, non-interactive station, audit log, emergency stop, T3 Code `t3 serve` on loopback. Setup and uninstall are one consented, reversible step each | V4–V7, V9–V14, V17–V18 pass | Build/tests in CI; acceptance on PC |
| **S3** GPU | iGPU preference, counter-based verification, gaming-mode throttle (manual toggle, later Resource Engine signal) | V8 and V3/V5 pass | Yes |
| **S4** Tier 2 | Windows Sandbox profile via `wsb`, workspace share, in-guest cap | V4, V8b, V9, V16 pass on Tier 2 | Yes, Pro only |
| **S5** Hardening | Per-tool AppContainer mode, outbound allow-list via local proxy, persistence clean-up with consent, optional OS audit policy | Threat table residuals re-reviewed | Partly |
| **S6** Optional | Hardened WSL2 profile; viewer on iGPU monitor or audited virtual display | Separate approval | Yes |

Upstream record (owner rule): T3 Code — https://github.com/pingdotgg/t3code, MIT (source only;
trademarks excluded), used as an external workload, not vendored or redistributed, so no notice
obligations in our binaries; version to be pinned in S2 ([S30]). Virtual-Display-Driver — MIT,
**not adopted** ([S34]). Windows Sandbox, Hyper-V, Job Objects, AppContainer — OS components,
nothing redistributed. No GPL code is involved. `docs/THIRD_PARTY.md` and the SBOM get entries
when something is actually adopted.

### 10.1 Verification plan for the owner's PC

All tests are run by the owner or with her present; none may be reported as passed without a
saved log. Each runs 3× minimum unless stated; report mean and spread.

| ID | Test | Method | Pass criterion |
|---|---|---|---|
| V1 | Baseline system state | Edition/build, `Win32_DeviceGuard` (VBS, Memory Integrity), hypervisor present, Secure Boot, TPM, Defender status | Recorded; reused by V17 |
| V2 | Adapters | DXGI/`Win32_VideoController`: names, LUIDs, driver versions, dedicated memory | Both iGPU and RX 9060 XT listed, or Q2 answered |
| V3 | Gaming baseline and impact | 2 owner-chosen games, fixed scene, 3 runs: avg FPS, 1 % low, frame-time p99. States: stock / features enabled idle / Tier 1 build at cap / Tier 2 idle | Report deltas with variance; any regression beyond run-to-run spread is flagged, not hidden |
| V4 | Input isolation | Sandbox process loops `SendInput` (keys + mouse) and `SetForegroundWindow` for 60 s while owner types in Notepad | 0 injected characters, cursor unmoved, no foreground change; repeat for Tier 2 |
| V5 | Focus during game | Start/stop sandbox sessions 10× while a game is foreground; record `EVENT_SYSTEM_FOREGROUND` | 0 foreground changes caused by sandbox |
| V6 | CPU cap | 12-thread busy loop in Tier 1 at 50 % cap, 120 s, sample job accounting every 1 s | Mean ≤ 52 %, no 1-s sample > 60 %; gaming mode 10 % ± 2 %. V6b: same inside Tier 2 [A-15] |
| V7 | Memory cap | Allocate-and-touch until failure | Fails at ≤ limit + 1 %; host stays responsive; audit event present |
| V8 | GPU assignment | Small D3D12 and Vulkan workload in Tier 1 with `gpu=igpu`, 60 s | 100 % of sandbox GPU engine time and memory on the iGPU LUID; 0 on RX 9060 XT. V8b: Tier 2 with vGPU on, find which adapter serves it |
| V9 | Emergency stop | Tree of 200 processes incl. one ignoring console signals, plus a scheduled task started as `sandbox-agent`; trigger hotkey 20× (desktop focused, game focused, Tier 2 viewer focused) | All sandbox-SID processes gone ≤ 2 s p95; owner processes untouched; audit record each time |
| V10 | File isolation | From Tier 1, try read/write: owner profile, `D:\` root, other `D:\` folders, other repos, outside workspace | All denied except granted paths; table saved. Fix ACLs before S2 exit if not |
| V11 | Network grant | Off: outbound TCP 443 fails. On: succeeds. Inference endpoint without token fails | All three as stated |
| V12 | Persistence detection | As `sandbox-agent` create a scheduled task, Run key, Startup item | Post-session scan reports all three |
| V13 | Audit integrity | Edit one line of a log | Verifier reports the first broken record |
| V14 | Defender intact | Write the EICAR test string into the workspace from Tier 1 | Defender detects it; no exclusions were added by setup |
| V15 | Anti-cheat | Launch each anti-cheat game the owner plays with Windows Sandbox feature enabled and with Tier 1 idle | Launches and plays; any failure documented, never assumed |
| V16 | Start-up cost and idle overhead | Tier 1 start → T3 ready; `wsb start` → `exec` ready; 10 runs each; idle RAM | Reported; target Tier 1 < 2 s, Tier 2 measured only |
| V17 | No security weakening | Repeat V1 after setup | Identical VBS, Memory Integrity, Secure Boot, TPM, Defender states |
| V18 | Reversibility | Uninstall | Account, service, ACL grants, firewall rules, hotkey gone; V1 identical; no files left outside `D:\LyfeOS\sandbox` |

### 10.2 Open questions only the owner's PC can answer

| ID | Question | Why it matters |
|---|---|---|
| Q1 | Windows edition and build (Home or Pro; 24H2 or later?). *Owner reported 2026-12-20, from memory: "Pro, I think" — [A-26], still checked by V1* | Tier 2 and Hyper-V need Pro ([S2], [S7]); `wsb` CLI needs 24H2 ([S5]) |
| Q2 | Is the 9600X iGPU enabled in UEFI, visible in Device Manager, and how much RAM does it reserve? Any monitor on the motherboard output? *Owner reported 2026-12-20, from memory: iGPU "working, I think" — [A-27], still checked by V2* | iGPU preference is impossible if disabled; reserved RAM comes out of 16 GB |
| Q3 | Current VBS / Memory Integrity / Virtual Machine Platform / WSL state | Decides whether Tier 2 changes anything system-wide; feeds V3 |
| Q4 | Which anti-cheat games are played (Vanguard, EAC, BattlEye, FACEIT …)? | V15; Vanguard may require TPM, Secure Boot, Memory Integrity and IOMMU ([S29]) — none of which we may weaken |
| Q5 | ACLs on `D:\` and where repositories live | Default ACLs on secondary drives may give every local user access [A-9] |
| Q6 | Is the owner's daily account an administrator? | Shapes the one-time consent/elevation flow |
| Q7 | How is T3 Code used today (desktop app, `t3 serve`, which agents, where credentials are) | Migration into `sandbox-agent` |
| Q8 | Does the installed AMD driver honour Windows GPU preference for Vulkan/OpenCL? | [A-4]; otherwise per-tool device selection only |
| Q9 | Monitor count and which GPU drives each | Viewer placement; virtual display question |
| Q10 | Free space on C: and whether Windows Sandbox's base image fits the C: 250 MB per-task cap | Windows Sandbox stores its state on the system drive [A-24]; may need an explicit exception |

### 10.3 What the owner's report unlocks (if V1 and V2 confirm it)

On 2026-12-20 the owner reported, from memory and away from the PC, that she has Windows Pro
and that the iGPU works ([A-26], [A-27]). The design does not change; this only moves options
from "maybe" to "planned":

| If confirmed | Becomes available | Still gated by |
|---|---|---|
| Windows 11 **Pro** (V1) | Tier 2 Windows Sandbox (S4) and the `wsb` CLI if the build is 24H2 or later ([S2], [S5]); a persistent Hyper-V VM stays possible later ([S7]) but is still not chosen | V3 and V15 (gaming and anti-cheat with the Windows Sandbox feature on), Q10 (C: space cap) |
| **iGPU** listed next to the RX 9060 XT (V2) | `gpu = igpu` default for Tier 1 (S3); a Tier 2 viewer or monitor driven by the iGPU | V8 (counters prove zero dGPU use by sandbox processes), Q8 (Vulkan/OpenCL preference), Q2 (reserved RAM size) |
| Either one **not** confirmed | Tier 1 only (Home), or `gpu = none` / WARP for sandbox work (no iGPU); the rest of the design is unchanged | — |

## 11. Assumption register

| ID | Assumption | How it gets verified |
|---|---|---|
| A-1 | Windows Sandbox guest input is separate from the host; host input reaches the guest only through the focused viewer | V4 (Tier 2) |
| A-2 | `SendInput` from a process in a non-interactive window station cannot affect WinSta0 | V4 |
| A-3 | No documented way to choose which host GPU serves Windows Sandbox vGPU | V8b |
| A-4 | Per-app GPU preference is honoured by D3D; Vulkan/OpenCL behaviour depends on the AMD driver | V8, Q8 |
| A-5 | Hyper-V on client exposes processor/memory limits per VM | Only if Hyper-V VM is ever adopted |
| A-6 | Start-up costs (seconds for Windows Sandbox and WSL2, sub-second for Tier 1) | V16 |
| A-7 | All WSL2 distributions share one utility VM ([S10] implies it) | Only if S6 is pursued |
| A-8 | WSL2 works on Home through Virtual Machine Platform | Only if S6 is pursued |
| A-9 | Secondary NTFS volumes may grant broad rights to Authenticated Users by default | V10, Q5 |
| A-10 | Anti-cheat titles run with Windows Sandbox enabled; any gaming cost is within noise | V3, V15 |
| A-11 | Some games/anti-cheat react to virtual display devices | Not tested; virtual display not adopted |
| A-12 | Client `*-VMGpuPartitionAdapter` use is unsupported and needs host driver copies | Not pursued |
| A-13 | Most per-user dev toolchains fail inside AppContainer without broad grants | S5 compatibility test |
| A-14 | A separate account cannot decrypt the owner's DPAPI-protected secrets | V10 extended to credential stores |
| A-15 | An in-guest Job Object cap approximates a host-side CPU cap for Windows Sandbox | V6b |
| A-16 | Denying interactive and RDP logon to `sandbox-agent` does not block broker-created logons | S2 spike |
| A-17 | Job committed-memory limit is the right RAM cap for Node/Rust toolchains | V7 |
| A-18 | Job I/O rate control works on the owner's NVMe setup | S3 measurement |
| A-19 | Windows offers no supported per-process VRAM quota | Re-check during S3 |
| A-20 | iGPU UMA reservation size and enablement depend on UEFI settings | Q2 |
| A-21 | GPU Engine / GPU Process Memory counters attribute usage per PID and LUID on the AMD driver | V8 |
| A-22 | Built-in firewall cannot enforce hostname allow-lists for one account | S5 |
| A-23 | Process-creation and connection auditing need a system-wide audit-policy change | S5 |
| A-24 | Windows Sandbox stores its runtime image on the system drive | Q10 |
| A-26 | Owner-reported: the PC runs Windows 11 **Pro** (not verified; owner away from the PC) | V1, Q1 |
| A-27 | Owner-reported: the 9600X **iGPU is enabled and working** alongside the RX 9060 XT (not verified) | V2, V8, Q2 |
| A-25 | Running Tier 1 in a Session 0 non-interactive station adds no practical risk to services beyond what the user boundary already covers | S2 security review; S4U fallback |

## 12. Decisions taken by default (owner asked for decisions, not questions)

1. Two tiers: **account sandbox by default**, Windows Sandbox for untrusted code and GUI automation.
2. Hyper-V VM, WSL2, AppContainer-as-main-boundary and virtual displays **not chosen** now (§5.1).
3. Broker is a **demand-start LocalSystem service**, the only privileged component; no resident service.
4. T3 Code runs as `t3 serve` on **loopback**, viewed in the owner's browser; LAN/Tailscale/Connect off.
5. T3 Code permission mode **Supervised** inside the sandbox (its default is Full access).
6. Budgets: CPU 50 % (10 % gaming), RAM 4 GiB, 256 processes, Tier 2 4096 MB.
7. GPU: iGPU by default, dGPU only by session grant and never in gaming mode; verified by counters.
8. Network **off** by default; clipboard **off**; vGPU in Tier 2 **off**.
9. Stop hotkey **Ctrl+Alt+Shift+X**; target ≤ 2 s; fail-closed on broker crash.
10. Audit log hash-chained JSONL in `D:\LyfeOS\sandbox\audit`, 90 days / 100 MB.

## 13. Sources

All read 2026-12-20. Microsoft and vendor pages are primary sources.

- [S1] Microsoft Security Servicing Criteria for Windows — https://www.microsoft.com/en-us/msrc/windows-security-servicing-criteria
- [S2] Windows Sandbox overview — https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-overview
- [S3] Windows Sandbox configuration (.wsb) — https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-configure-using-wsb-file
- [S4] Windows Sandbox command line — https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-cli
- [S5] Windows Sandbox versions — https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-versions
- [S6] Windows Sandbox FAQ — https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-faq
- [S7] Hyper-V system requirements (Windows 10/11) — https://learn.microsoft.com/en-us/virtualization/hyper-v-on-windows/reference/hyper-v-requirements
- [S8] GPU partitioning (Windows Server 2025) — https://learn.microsoft.com/en-us/windows-server/virtualization/hyper-v/gpu-partitioning
- [S9] DirectX ❤ Linux (GPU-PV in WSL) — https://devblogs.microsoft.com/directx/directx-heart-linux/
- [S10] Advanced settings configuration in WSL — https://learn.microsoft.com/en-us/windows/wsl/wsl-config
- [S11] AMD ROCm WSL support matrix — https://rocm.docs.amd.com/projects/radeon-ryzen/en/latest/docs/compatibility/compatibilityrad/wsl/wsl_compatibility.html
- [S12] AppContainer isolation — https://learn.microsoft.com/en-us/windows/win32/secauthz/appcontainer-isolation
- [S13] Win32 app isolation overview (preview) — https://learn.microsoft.com/en-us/windows/win32/secauthz/app-isolation-overview
- [S14] JOBOBJECT_CPU_RATE_CONTROL_INFORMATION — https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_cpu_rate_control_information
- [S15] JOBOBJECT_NET_RATE_CONTROL_INFORMATION — https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_net_rate_control_information
- [S16] JOBOBJECT_BASIC_UI_RESTRICTIONS — https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_basic_ui_restrictions
- [S17] SendInput — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
- [S18] Window stations — https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations
- [S19] Desktops — https://learn.microsoft.com/en-us/windows/win32/winstation/desktops
- [S20] Console and remote terminals — https://learn.microsoft.com/en-us/windows/win32/termserv/consoles-vs-terminals
- [S21] TASK_LOGON_TYPE — https://learn.microsoft.com/en-us/windows/win32/api/taskschd/ne-taskschd-task_logon_type
- [S22] Indirect display driver model overview — https://learn.microsoft.com/en-us/windows-hardware/drivers/display/indirect-display-driver-model-overview
- [S23] IddCxAdapterSetRenderAdapter — https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/iddcx/nf-iddcx-iddcxadaptersetrenderadapter
- [S24] DXGI_GPU_PREFERENCE — https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_6/ne-dxgi1_6-dxgi_gpu_preference
- [S25] Navigating the redesigned Graphics Settings page (DirectX blog) — https://devblogs.microsoft.com/directx/navigating-the-redesigned-graphics-settings-page/
- [S26] AMD Ryzen 5 9600X product page — https://www.amd.com/de/products/processors/desktops/ryzen/9000-series/amd-ryzen-5-9600x.html
- [S27] Microsoft Support, "Options to optimize gaming performance in Windows 11" — https://support.microsoft.com/topic/a255f612-2949-4373-a566-ff6f3f474613 (page text could not be retrieved during research; content known from [S28])
- [S28] Tom's Hardware coverage of [S27] — https://www.tomshardware.com/news/microsoft-windows-11-gaming-boost-tips
- [S29] Riot Vanguard security requirements — https://support.riotgames.com/riot/performance/vanguard-security-requirements
- [S30] T3 Code README — https://github.com/pingdotgg/t3code
- [S31] T3 Code permission modes — https://github.com/pingdotgg/t3code/blob/HEAD/docs/user/permission-modes.md
- [S32] T3 Code remote access — https://github.com/pingdotgg/t3code/blob/HEAD/docs/user/remote-access.md
- [S33] RegisterHotKey — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey
- [S34] VirtualDrivers Virtual-Display-Driver — https://github.com/VirtualDrivers/Virtual-Display-Driver
- [S35] Impact of Session 0 isolation on services and drivers — https://learn.microsoft.com/en-us/previous-versions/windows/hardware/design/dn653293(v=vs.85)
- [S36] Fast user switching — https://learn.microsoft.com/en-us/windows/win32/shell/fast-user-switching
