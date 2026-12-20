# Sandbox — prior art without Windows Pro

How existing tools isolate Windows apps on every edition, including Home, and what the LyfeOS
Sandbox takes from each. Checked 2026-12-20. Upstream repository text was treated as claims;
where a fact comes from the upstream's own files it says so.

## Summary

| Project / mechanism | URL | Version checked | Licence | How it isolates | Needs Pro? | Decision |
|---|---|---|---|---|---|---|
| Sandboxie-Plus / Classic | https://github.com/sandboxie-plus/Sandboxie | 1.19.2 / 5.74.2 (CHANGELOG entry dated 2026-12-14; 1.19.3 in progress) | Plus: custom licence (non-commercial use free; commercial use needs a business certificate; some features need a supporter certificate). Classic: GPL-3.0 | Own kernel driver (`Sandboxie/core/drv`) plus a DLL injected into sandboxed processes (`Sandboxie/core/dll`) that virtualise file and registry writes | No | **Not adopted.** Kernel driver and DLL injection break the project rules (no kernel hacks, no injection), add anti-cheat risk, and the Plus licence forbids shipping it inside LyfeOS. Kept only as a reference for user expectations (per-box file/registry views) |
| Chromium sandbox (Windows) | https://chromium.googlesource.com/chromium/src/+/HEAD/docs/design/sandbox.md | `HEAD` design doc | BSD-3-Clause style (Chromium `LICENSE`, "Copyright 2015 The Chromium Authors") | Broker/target split; restricted token with only the logon SID enabled, no privileges, Untrusted integrity; one Job Object per target (no desktop switching, clipboard, global hooks or child processes); an alternate invisible desktop against window-message attacks | No | **Pattern adopted, no code copied.** Our Strict profile is the same idea with a separate account added, because developer tools cannot run at Untrusted integrity |
| AppContainer / LPAC | https://learn.microsoft.com/en-us/windows/win32/secauthz/appcontainer-isolation | Windows component | Windows licence (no redistribution) | Capability-based file, registry, device and network isolation; an MSRC security boundary | No | **Optional layer** inside Strict, per tool, after a compatibility test. Does not isolate keyboard and mouse |
| `rappct` (Rust AppContainer helper) | https://github.com/cpjet64/rappct | 0.13.3 (crates.io) | MIT | Rust wrapper for AppContainer profiles and launching | No | **Candidate, not adopted.** Not audited yet; revisit when the AppContainer layer is built (phase S5) |
| Restricted tokens + Mandatory Integrity Control | https://learn.microsoft.com/en-us/windows/win32/api/securitybaseapi/nf-securitybaseapi-createrestrictedtoken, https://learn.microsoft.com/en-us/windows/win32/secauthz/mandatory-integrity-control | Windows component | Windows | Deny-only SIDs, privileges removed, Low integrity cannot write medium objects even when the DACL allows it | No | **Adopted** for Strict (planned in `plan.rs`, not yet applied by the Windows backend) |
| Job Objects | https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_cpu_rate_control_information | Windows component | Windows | Hard CPU cap, memory, process count, UI restrictions, kill-on-close, terminate-all | No | **Adopted and implemented** (`apps/sandbox/src/windows`) |
| Separate standard user in a non-interactive window station | https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations | Windows component | Windows | User boundary; non-interactive stations cannot show UI or receive user input | No | **Adopted** as the main boundary (needs the broker service; not implemented yet) |
| Windows Sandbox | https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-overview | Windows component | Windows | Disposable Hyper-V guest with its own kernel | **Yes** | **Optional extra only**, detected at run time |
| Microsoft Defender Application Guard | https://learn.microsoft.com/en-us/windows/whats-new/removed-features | — | Windows | Hyper-V container for Edge/Office | Yes (Pro/Enterprise) | **Not available.** Microsoft's removed-features list says it "is deprecated for Microsoft Edge for Business and is no longer available starting with Windows 11, version 24H2" |
| Win32 app isolation | https://learn.microsoft.com/en-us/windows/win32/secauthz/app-isolation-overview | Preview | Windows | Packaged Win32 apps in an AppContainer-based sandbox | No | **Not adopted**: still marked preview by Microsoft |

## What the comparison changed in our design

1. **No driver, no injection.** The one mature Home-compatible "sandbox product" (Sandboxie)
   gets its isolation from a kernel driver and in-process hooks. That route is closed to us by
   the project rules, so isolation has to come from boundaries Windows itself enforces: the
   user boundary, integrity levels, AppContainer and Job Objects.
2. **Chromium's limits apply to us too.** Its design doc lists what its sandbox cannot stop:
   Windows bugs that bypass security checks, non-securable resources, third-party DLL injection
   (for example by some anti-malware software) and an already-compromised machine. The same
   list is the residual risk of our Tier 1 and is stated in ARCHITECTURE.md §5.7 and §6.1.
3. **Alternate desktop is not enough on its own.** Chromium uses it against window-message
   attacks; we use a separate *window station* for a separate account, and still never count
   it as a security boundary (MSRC does not list it).
4. **Disposability without a VM** comes from deleting a throwaway account, not from file
   virtualisation, so no filter driver is needed.

## Licence notes

- Nothing from these projects is copied into LyfeOS. Chromium's design is cited, not reused.
- Sandboxie Classic is GPL-3.0 and Sandboxie-Plus has a custom non-commercial licence; even as a
  separate process it could not be bundled in a shared or shipped LyfeOS.
- `rappct` (MIT) would be acceptable if adopted later; it would then get an SBOM entry.
