# Third-party audit — Search

Facts recorded by the orchestrator on 2026-12-19. Repo-wide audit policy:
`docs/THIRD_PARTY.md` (record exact URL, license, redistribution
obligations; reject unclear provenance; maintain attribution).

**Bottom line: `apps/search` includes no third-party code, no bundled
binaries and no fonts.** `Cargo.lock` contains exactly one package
(`lyfe-search` itself) — zero external crates. All icons are drawn with GDI
geometry at runtime; all fonts come from the OS.

## Upstream projects evaluated

| Project | URL | Stack | License | Verdict |
| --- | --- | --- | --- | --- |
| Flux Launcher | github.com/m1nuzz/flux-launcher | Rust | PolyForm Noncommercial 1.0.0 (source-available, **not** OSI open source) | Reference for UX only (Alt+Space hotkey, app-first ranking, Everything IPC). **No code copied.** Its deps — windui (MIT/Apache-2.0), everything-ipc (MIT), Windows crate (MIT/Apache-2.0) — are not used. |
| Anything | github.com/PierrunoYT/Anything | Rust/egui | GPL-3.0 | **Not reused.** GPL obligations conflict with the project's license posture, and the author reports ~1.6 GB RAM for 13M entries (Everything-style NTFS indexer) — against the lightweight constraint. |
| everything-ipc 0.1.4 | github.com/Chaoses-Ib/IbEverythingLib | Rust | MIT | Consulted as an independent cross-check of the Everything wire structs. Our IPC client (`src/providers/everything.rs`) is an independent implementation; **no code copied**. |
| voidtools Everything SDK | voidtools.com | C SDK | Proprietary/free SDK | **Not redistributed.** Search talks only to the documented WM_COPYDATA IPC of an already-running Everything instance and never bundles, installs or starts it. |
| nucleo | github.com/helix-editor/nucleo | Rust | MPL-2.0 | Evaluated as a matcher foundation; we wrote our own matcher (`src/matcher.rs`). **No code copied.** |
| fuzzy-matcher | github.com/skim-rs/fuzzy-matcher | Rust | MIT (archived) | Evaluated as a matcher foundation; not used. **No code copied.** |
| windui | (Flux Launcher dependency) | Rust | MIT/Apache-2.0 | Not used — the UI is raw Win32/GDI. |
| Windows crate | github.com/microsoft/windows-rs | Rust | MIT/Apache-2.0 | Not used — Win32 is declared directly via `extern "system"` in `src/ui/win32.rs`. |

## What Search actually contains

- **Code**: 100% original for this project (matcher, catalog, providers,
  engine, Win32 UI). The Everything IPC module cites its protocol references
  in its header comment (Everything SDK wire constants; everything-ipc as a
  cross-check) — citation of a protocol is not copying of code.
- **Binaries**: none. No Everything executable, no helper DLLs, no
  prebuilt tools. Build output stays on the D: storage root
  (`CARGO_TARGET_DIR`) and out of Git.
- **Fonts**: none bundled. Segoe UI Variable / Cascadia Mono are requested
  from the OS at runtime; GDI substitutes if absent.
- **Assets**: none. Icons are GDI primitives; the empty-state cat is ASCII
  art in source.
- **Network**: none. No telemetry, no update checks.

## Obligations if this changes

If any third-party code is ever added, the repo policy applies before
merge: pin the exact upstream commit, preserve license notices, update the
SBOM, and record redistribution obligations in this file and
`docs/THIRD_PARTY.md`. GPL-licensed code remains excluded by project policy.
