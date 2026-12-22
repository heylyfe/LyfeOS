# Sandbox window

The window is a thin native panel over the existing `sandbox-core`; it does not add a broker or a new isolation backend. It uses the shared `design_tokens::ui` panel, themes, metrics, controls, folder/program dialogs, and LyfeOS logo.

## What the owner can do

1. Pick a folder and a program. Both paths can also be typed, and one dropped file or folder fills the matching field.
2. Toggle Standard or Strict. Start asks for confirmation after stating the missing protections.
3. See each session's mode, current job PIDs, CPU cap, and memory cap. Refresh updates the PIDs.
4. Read the latest session events in the same list, newest first.
5. Press Stop everything once to hard-stop all tracked jobs. Closing the window also requests stop-all.

Standard and Strict currently change only the Job Object budgets: 50% CPU / 4 GiB / 256 processes versus 25% CPU / 2 GiB / 128 processes. Strict does **not** yet provide a throwaway account, Low integrity, read-only source, a scratch copy, network blocking, GPU limits, or input isolation. Both modes run as the owner’s user, and the selected folder remains writable.

Processes outside a Job Object cannot be distinguished from the owner’s other same-user processes, so this backend does not sweep them. The window says so after Stop everything. A program that exits naturally remains listed with zero PIDs until Stop everything cleans up its session.

The local log is `%LOCALAPPDATA%\LyfeOS\Sandbox\audit.jsonl`. It uses the core’s hash-chained `FileSink`; it is not written by a privileged broker and is not a security boundary.

## Offscreen preview

![Offscreen Sandbox window preview with fixture data](window-preview.png)

[The SVG source](window-preview.svg) and PNG are an original offscreen layout preview using the shared light-theme tokens and logo. Its folder, program, PID, and log entries are fixtures. **It is not a screenshot of a running Windows window.** No visible desktop was opened or automated. The PNG was rendered locally with Resvg 2.6.2 and Noto Sans (SIL OFL 1.1); neither tool is a project dependency or shipped. The rendered PNG was inspected for clipping and overlap.

## Verification boundary

Linux fake-backed tests cover start, mode caps, current PIDs, stop-all, log formatting, input validation, Windows-style paths, and immediate hard stop when soft stop is unavailable. Linux and MSVC Clippy plus an MSVC all-target type-check cover compilation only.

Not tested on Windows: the actual window and dialogs, keyboard/Narrator behavior, light/dark/high-contrast rendering, 100–200% DPI, real process launch and child trees, cap enforcement, natural process exit, stop-all and close behavior, persistent log reading, and Setup install/repair/removal. The SVG preview is not evidence for any of those runtime behaviors.

Setup registration is in `apps/sandbox/setup-component.json` and `scripts/build-pack.ps1`. Installation remains per-user and needs no administrator rights.
