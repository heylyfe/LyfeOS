# Packages

Rust core slices for the Packages app, following the draft specification in `heylyfe/LyfeOS` PR #21 and the performance evidence in [the research document](../../docs/packages/RESEARCH.md). The core crate is standalone under `apps/packages` and uses only the Rust standard library. Its licence is MIT OR Apache-2.0; licence texts are included beside this README.

## The window: an app store

`apps/packages/app` builds `packages.exe`, a store for free apps. It shows two catalogues that other people keep up to date, so it grows by itself:

- **WinGet's list**, about 17,500 apps, read as the one file WinGet itself uses (`src/store/index.rs`). Fetched again when it is a day old; the last copy works offline. An app's page comes from its WinGet manifest.
- **GitHub**: 82 projects picked by hand on seven shelves (`src/store/github.rs`), and everything else by search or by a pasted link. A project's page lists only the files of its newest release that are for Windows, the best one for most PCs first.

**Set up coding**, on the Code tab, installs several tools in one go: tick them, press Install, and one console window runs `winget install` for each, going on when one fails. Nothing is installed before a yes to the full list, and no licence is accepted ahead. Rust also ticks Microsoft's C++ Build Tools, which it needs. The 22 tools and the commands are in `src/store/coding.rs`. Python is left out on purpose: a second one could get in the way of a set-up that already uses it. It is still found by search.

**Linux and servers**, on the same page, is off until ticked. Linux is Ubuntu in Microsoft's WSL, installed by `wsl --install -d Ubuntu --no-launch`; Docker Desktop ticks it too. What it means:

- The first time, Windows turns on its Virtual Machine Platform (Windows asks for permission) and needs a restart. WSL gets Ubuntu only when it runs again after that, so the page says to restart, tick Linux and press Install once more.
- "On this PC" is read from WSL's own list in the registry (`src/linux.rs`). Docker's own small Linux does not count.
- Pressing Linux again removes it after a question, with everything in it. This works only for the Ubuntu that Packages installed, known by WSL's key for it in `linux.txt` beside the kept files. Any other Linux is never touched.
- WSL and the Virtual Machine Platform stay after that. To undo those too: uninstall "Windows Subsystem for Linux" (it is in the store's list), then switch off Virtual Machine Platform in "Turn Windows features on or off". Docker Desktop needs WSL, so remove Docker first.
- WSL needs virtualization switched on in the BIOS (SVM on AMD). While it runs it may use up to half of the memory, and it stops about a minute after its last use. Docker keeps it running while Docker is open.
- Not tested with any game's anti-cheat. The Virtual Machine Platform runs Windows on Microsoft's hypervisor. There is one report without a known cause of an AMD laptop that stopped starting after this until SVM was switched off in the BIOS: <https://learn.microsoft.com/en-us/answers/questions/5888212/windows-11-enters-automatic-repair-after-enabling>.

None of these three is in LyfeOS or shipped with it. The person's PC gets them from their makers (looked up 2026-12-24):

| What | From | Licence | What it asks |
|---|---|---|---|
| WSL 3.0.5 | <https://github.com/microsoft/WSL> | MIT | Nothing for installing it. |
| Ubuntu 26.04.1 LTS, WSL's default | <https://releases.ubuntu.com/26.04.1/> | Many open-source licences, GPL among them; Canonical owns the name | Nothing for using it. Shipping it with LyfeOS would need another look. |
| Docker Desktop 4.103.0 | <https://docs.docker.com/subscription/desktop-license/> | Docker's own terms, not open source as a whole | Free for personal use, education, non-commercial open source, and companies with fewer than 250 people and under $10 million a year. Others need a paid plan. The question before installing says so, and the terms are left for the person to accept. |

Icons and screenshots come from the addresses in UniGetUI's public list; an app without one gets its letter. Discover has one pick a day, then shelves. Each kind has its own pick and colour. The picks and their few words are ours, in `src/store/shelves.rs`.

What it does to the PC:

- **Get** and **Uninstall** (which asks first) run `winget` for that one app in WinGet's own window. Licence questions stay there and nothing is accepted ahead. Afterwards the list of installed apps is read again, so a check mark means the app is really there.
- **Download** saves a GitHub file in Downloads and never starts it. It is checked against GitHub's SHA-256 when GitHub gives one, and marked as coming from the internet, so SmartScreen and Defender treat it like a browser's download.
- Only `https` addresses are used. There is no account, key or telemetry; the servers see the PC's address and `Packages/0.1`. Kept files are in `%LOCALAPPDATA%\LyfeOS\Packages`; pictures unused for 60 days go.

Not there yet: Microsoft Store apps, and the SPEC's extra question before downloads over 500 MB. GitHub answers 60 questions an hour for one address without an account.

Tried in Wine with the real lists and pictures, a stand-in for WinGet, and a stand-in for GitHub's releases. Never on Windows: see the [owner test](../../docs/packages/OWNER-TEST.md). Packages are listed in [app/SBOM.md](app/SBOM.md).

## The My PC window

The **My PC** button (or `packages.exe my-pc`) needs WinGet (App Installer) and does four things:

1. **Save this PC** writes one `.json` file with the apps WinGet can reinstall, plus the names of the apps it found but cannot match. Those need reinstalling by hand.
2. **Open a saved file** (or drop it on the window) shows, for each app in it, whether it is missing, needs reinstalling by hand, or is already on this PC.
3. **Install missing** asks once, then runs `winget import` in WinGet's own window for the missing apps only. Questions about licence terms stay there; nothing is accepted ahead. Afterwards the list is read again, so it shows what really got installed.
4. **Update all** shows when WinGet has newer versions, which stand first in the list with both numbers. It asks once, then runs `winget upgrade --all` in WinGet's own window. Apps pinned in WinGet stay as they are. Nothing updates by itself.

Recovery uses `packages.exe my-pc save FILE` (writes the list without a window) and `packages.exe my-pc FILE` (opens one).

The file is a normal WinGet export (`winget import` reads it too) with one extra key, `LyfeOS.ReinstallByHand`. Versions are not saved, so a fresh PC gets the newest ones. Only names, versions, channel and scope are handed to WinGet: installer arguments in a file are ignored. If the Store's terms were never accepted in WinGet, Store apps are listed as by hand.

The core below stays on the standard library. Tried in Wine with a stand-in for WinGet, never with the real one and never on Windows.

## Safety boundary

- `SourceAdapter` defines list, search, show, install, and uninstall operations. `FakeSource` implements the same contract without executing processes.
- `WingetAdapter` invokes `winget` directly with structured arguments. It never invokes a shell, a manifest path, an installer URL, or an arbitrary command from package metadata.
- Install and uninstall require `ConsentDecision::Approved` containing the exact `ConsentPrompt` for the current operation. Denial, a changed version, changed dependencies, or other prompt mismatches stop before the command runner is called.
- Consent prompts carry package ID, name, publisher, source, exact version, dependencies, installer type and hash, sizes, and elevation metadata. Unknown size or elevation metadata requires separate acknowledgement. Decimal thresholds are 500,000,000 bytes downloaded and 1,000,000,000 bytes installed.
- Commands use exact package ID and version. They do not pass `--silent`, `--force`, agreement-acceptance flags, `--manifest`, or `--override`. `--disable-interactivity` prevents WinGet prompts from being auto-answered; required agreements can therefore fail rather than being silently accepted.
- `ReportedSuccess` means WinGet printed its success marker. It is not independent verification of installed state. A successful process exit without that marker is `Unknown`.
- The adapter does not re-resolve source metadata after consent. Callers must refresh `show` and issue a new prompt if package details may have changed; exact ID and version arguments limit execution to the approved version.

An empty dependency list means that no dependency data was parsed. Callers must present it as **Not reported**, not as proof that a package has no dependencies.

## Refresh cache and read control

- `CachedSource` wraps any `SourceAdapter` with an in-memory, exact-key cache. Defaults are five minutes fresh, one list snapshot, and 64 LRU entries per search/show cache. `CacheStatus` distinguishes `Fresh`, `Refreshed`, `StaleFallback`, and `Error`.
- Only command, I/O, timeout, and availability failures can use stale fallback. Cancellation, parse errors, invalid input, consent errors, and package-not-found results remain errors.
- `refresh_stale` skips fresh entries and returns refreshed, already-fresh, and failed-key counts. Its `CallControl` supplies an overall budget, checked before and after every key; the default research budget is 60 seconds. This is cooperative and does not interrupt an arbitrary adapter implementation.
- Install and uninstall pass through the original consent decision unchanged. Every returned operation report invalidates affected inventory entries, including failure and unknown reports; errors before execution leave the cache intact.
- Stale details must not be used for a new consent prompt. Refresh `show` first. The cache is in memory and has one `&mut self` owner; persistent cross-process caching and automatic background refresh are not included.
- WinGet list/search/show default to a 30-second `CallControl`. `SystemCommandRunner` drains stdout and stderr concurrently, then kills and waits the direct read child on timeout or cancellation. Install/uninstall pass `None` and are not killed by this layer.
- Process control targets the direct child, not an arbitrary descendant tree. WinGet process-tree cleanup and real installer behaviour still require owner-PC validation.

## Update checks and dry-run planning

- `check_updates` reads list and details through `CachedSource` and returns current/available versions, source, publisher, pin status, cache status, and full details for consent. Already-current packages are omitted.
- Risk scores are deterministic: pinned 100, numeric major-version increase 40, unknown publisher 20, and unknown current version 10. Higher scores sort first, with source, package ID, and available version as tie-breakers. Non-numeric versions are not guessed to be major updates.
- Dry-run plans skip stale/error cache results, pins that block the current version, and unknown current versions. Major-version and unknown-publisher candidates remain plannable with their flags visible.
- `UpdateCommandPlanner` keeps command construction source-specific. WinGet plans use structured `winget upgrade --id … --exact --version … --source winget --disable-interactivity` arguments; fake commands exist only for tests. No silent, force, or agreement-acceptance flags are added.
- `CommandPlan` stores the authoritative program and argument array. `render()` is display-only and is never parsed back into a command.
- `authorize_batch_update` requires one decision keyed by `source/package-id` for every planned package and rejects missing, extra, denied, or mismatched decisions. It verifies the exact `Update` consent prompt and rechecks pins before returning approved command data. It never executes a command.

## Local version pins

`PinStore` persists source-scoped package IDs, exact versions, and optional reasons in a versioned local file. `update_allowed` applies the Packages-local hold only when the current version matches the pin. These pins do not control WinGet run elsewhere, Microsoft Store, vendor updaters, or Windows Update. Update execution is not included; checking and dry-run planning do not change installed state.

The store rejects malformed data and rolls back in-memory changes if a save fails. It does not coordinate concurrent writers or provide atomic replacement; those are later hardening items.

## Parsing and test limits

- The parser accepts English WinGet text tables and show sections. Missing, ambiguous, localized, or unsupported formats return errors rather than guessed package identities.
- Table parsing aligns values to header regions, including blank `Version` and `Available` cells. Overflowed, duplicated, misaligned, or otherwise ambiguous rows are rejected.
- `show` dependencies are direct source-reported dependencies, not a complete transitive graph.
- Recorded fixture provenance and normalization notes are in `tests/fixtures/README.md`. Synthetic dependency data is identified separately in the test.
- Linux tests use fake sources, a recording command runner, and controlled child processes. They do not execute WinGet or prove Windows installer, UAC, signature, process-tree, or reboot behaviour.

## Checks

Run from the repository root:

```sh
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo test --manifest-path apps/packages/Cargo.toml
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo test --manifest-path apps/packages/app/Cargo.toml
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo clippy --manifest-path apps/packages/Cargo.toml --all-targets -- -D warnings
CARGO_TARGET_DIR=/tmp/lyfeos-packages-target cargo check --manifest-path apps/packages/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
cargo fmt --manifest-path apps/packages/Cargo.toml -- --check
```

The MSVC command is a compile-check only; it does not link or run Windows binaries.
