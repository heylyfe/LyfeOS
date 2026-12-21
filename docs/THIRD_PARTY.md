# Upstream audit

Record exact URL, commit, license, redistribution obligations, notices, dependencies, security, maintenance, performance and fork/integrate/build rationale. Reject unclear provenance. Maintain SBOM and attribution. No proprietary Windows binaries or unlicensed assets.

## apps/sketch (clean-room crate, Phase A)
Clean-room painting application; no Krita, Clip Studio Paint, Procreate, Aseprite, MyPaint, Paint.NET, GIMP, Photopea, or Microsoft code, brush files, icons, UI art, models, or media copied. Direct dependencies are `png` 0.18.1 (MIT OR Apache-2.0, https://github.com/image-rs/image-png), `zip` 9.0.0 with deflate only (MIT, https://github.com/zip-rs/zip2), `tiny-skia` 0.12.0 for anti-aliased shapes only (BSD-3-Clause, https://github.com/linebender/tiny-skia), Windows-only `windows-sys` 0.61.2 (MIT OR Apache-2.0, https://github.com/microsoft/windows-rs), and `serde`/`serde_json` for required brush and recovery JSON. First-party Settings and design-token crates are reused. Zip 9.0.0 requires Rust 1.88 despite the requested manifest rust-version 1.85; this is documented rather than hidden. Full exact inventory, obligations, rationale, and reproduction commands: [apps/sketch/SBOM.md](../apps/sketch/SBOM.md). Exact redistribution notices: [apps/sketch/NOTICES.md](../apps/sketch/NOTICES.md). No GPL/LGPL/AGPL/SSPL metadata appears. Runtime license elections are MIT/Apache-2.0/BSD/Zlib; Unicode-3.0 is confined to the recorded build-only proc-macro graph and is not linked into `sketch.exe`.

### Licence and notice rules used below

Sketch elects **MIT** where a package offers MIT as an alternative. MIT requires retention of its copyright and permission notice. Apache-2.0 requires its license and any NOTICE; BSD requires copyright/conditions/disclaimer retention and BSD-3-Clause also requires the non-endorsement condition; Zlib requires notice retention and alteration marking; Unicode-3.0 requires its copyright/license notices. `AND` expressions apply in full. Crates are unmodified. Exact upstream notices are collected in `NOTICES.md`; upstream links below identify the source of each notice.

The runtime binary uses only MIT, Apache-2.0, BSD, or Zlib license choices. `unicode-ident` has a Unicode-3.0 AND expression but is **build-only**, like the other proc-macro crates; it is not linked into `sketch.exe`. Its notice is still recorded for source/build redistribution. If the owner intends the allowed-license list to govern build tools as well as the binary, that transitive build dependency needs explicit review rather than an assumption.

### First-party path graph

| Package | Version | Declared licence | Why |
|---|---:|---|---|
| `sketch` | 0.1.0 | Undeclared | Root app; repository licensing remains an owner decision. |
| `settings` | 0.1.0 | MIT | Typed persistent per-user preferences and shared appearance theme. |
| `design-tokens` | 0.1.0 | Undeclared | Canonical Paper/Ink/Cobalt colours and light/dark/high-contrast roles. Undeclared metadata is not a redistribution grant. |
| `clipboard-config` | 0.1.0 | MIT | Existing Settings path graph; Sketch does not use clipboard formats. |
| `screenshot-config` | 0.1.0 | MIT | Existing Settings path graph; Sketch does not reuse Screenshot capture policy. |

### Third-party and build packages

“Runtime” means linked into the app on the listed target. “Build” means proc-macro/build support and not linked into `sketch.exe`. “Both” means present in the resolved Linux and Windows metadata graphs. Every row records its upstream, exact version, licence, obligation/notices, and reason for inclusion.

| Package | Version | Target | Declared licence | Upstream | Obligations and notices | Why used |
|---|---:|---|---|---|---|---|
| `adler2` | 2.0.1 | Both | 0BSD OR MIT OR Apache-2.0 | [oyvindln/adler2](https://github.com/oyvindln/adler2) | MIT elected; retain MIT notice in `NOTICES.md`. | Adler-32 for resolved DEFLATE backends. |
| `arrayref` | 0.3.9 | Both | BSD-2-Clause | [droundy/arrayref](https://github.com/droundy/arrayref) | Retain BSD copyright/conditions/disclaimer. | Fixed-size array references in tiny-skia. |
| `arrayvec` | 0.7.9 | Both | MIT OR Apache-2.0 | [bluss/arrayvec](https://github.com/bluss/arrayvec) | MIT elected; retain notice. | Bounded arrays in tiny-skia-path. |
| `bitflags` | 2.13.2 | Both | MIT OR Apache-2.0 | [bitflags/bitflags](https://github.com/bitflags/bitflags) | MIT elected; retain notice. | Feature flags in compression/graph crates. |
| `bytemuck` | 1.25.2 | Both | Zlib OR Apache-2.0 OR MIT | [Lokathor/bytemuck](https://github.com/Lokathor/bytemuck) | MIT elected; retain notice. | Checked pixel-slice conversions in tiny-skia. |
| `cfg-if` | 1.0.5 | Both | MIT OR Apache-2.0 | [rust-lang/cfg-if](https://github.com/rust-lang/cfg-if) | MIT elected; retain notice. | Conditional compilation in dependencies. |
| `crc32fast` | 1.5.6 | Both | MIT OR Apache-2.0 | [srijs/rust-crc32fast](https://github.com/srijs/rust-crc32fast) | MIT elected; retain notice. | PNG and zip chunk CRCs. |
| `equivalent` | 1.0.3 | Both | Apache-2.0 OR MIT | [indexmap-rs/equivalent](https://github.com/indexmap-rs/equivalent) | MIT elected; retain notice. | Key equivalence for indexmap. |
| `fdeflate` | 0.3.7 | Both | MIT OR Apache-2.0 | [image-rs/fdeflate](https://github.com/image-rs/fdeflate) | MIT elected; retain notice. | DEFLATE implementation in the resolved PNG graph. |
| `flate2` | 1.1.11 | Both | MIT OR Apache-2.0 | [rust-lang/flate2-rs](https://github.com/rust-lang/flate2-rs) | MIT elected; retain notice. | Deflate-only zip compression and PNG compression. |
| `hashbrown` | 0.17.2 | Both | MIT OR Apache-2.0 | [rust-lang/hashbrown](https://github.com/rust-lang/hashbrown) | MIT elected; retain notice. | Hash storage used by indexmap. |
| `indexmap` | 2.15.0 | Both | Apache-2.0 OR MIT | [indexmap-rs/indexmap](https://github.com/indexmap-rs/indexmap) | MIT elected; retain notice. | Ordered/indexed zip entries. |
| `itoa` | 1.0.19 | Both | MIT OR Apache-2.0 | [dtolnay/itoa](https://github.com/dtolnay/itoa) | MIT elected; retain notice. | Integer formatting for serde_json. |
| `log` | 0.4.35 | Both | MIT OR Apache-2.0 | [rust-lang/log](https://github.com/rust-lang/log) | MIT elected; retain notice. No logger or telemetry is installed. | tiny-skia logging facade. |
| `memchr` | 2.8.4 | Both | Unlicense OR MIT | [BurntSushi/memchr](https://github.com/BurntSushi/memchr) | MIT elected; retain MIT notice. | Byte searching in JSON/zip support. |
| `miniz_oxide` | 0.8.9 | Both | MIT OR Zlib OR Apache-2.0 | [Frommi/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) | MIT elected; retain notice. | Resolved DEFLATE backend version. |
| `miniz_oxide` | 0.9.1 | Both | MIT OR Zlib OR Apache-2.0 | [Frommi/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) | MIT elected; retain notice. | Second resolved DEFLATE backend version. |
| `png` | 0.18.1 | Both | MIT OR Apache-2.0 | [image-rs/image-png](https://github.com/image-rs/image-png) | MIT elected; retain notice. | PNG decode/encode and OpenRaster layers. |
| `proc-macro2` | 1.0.107 | Build | MIT OR Apache-2.0 | [dtolnay/proc-macro2](https://github.com/dtolnay/proc-macro2) | MIT elected; retain notice for build/source redistribution. | Serde derive support; not linked into the app. |
| `quote` | 1.0.47 | Build | MIT OR Apache-2.0 | [dtolnay/quote](https://github.com/dtolnay/quote) | MIT elected; retain notice for build/source redistribution. | Proc-macro token generation. |
| `serde` | 1.0.230 | Both | MIT OR Apache-2.0 | [serde-rs/serde](https://github.com/serde-rs/serde) | MIT elected; retain notice. | Brush and recovery serialisation; Settings reuse. |
| `serde_core` | 1.0.230 | Both | MIT OR Apache-2.0 | [serde-rs/serde](https://github.com/serde-rs/serde) | MIT elected; retain notice. | Serde implementation support. |
| `serde_derive` | 1.0.230 | Build | MIT OR Apache-2.0 | [serde-rs/serde](https://github.com/serde-rs/serde) | MIT elected; retain notice for build/source redistribution. | Derive macros; not linked into the app. |
| `serde_json` | 1.0.157 | Both | MIT OR Apache-2.0 | [serde-rs/json](https://github.com/serde-rs/json) | MIT elected; retain notice. | Brush JSON and recovery metadata. |
| `simd-adler32` | 0.3.10 | Both | MIT | [mcountryman/simd-adler32](https://github.com/mcountryman/simd-adler32) | Retain MIT notice. | SIMD Adler-32 in resolved compression graph. |
| `strict-num` | 0.1.1 | Both | MIT | [RazrFalcon/strict-num](https://github.com/RazrFalcon/strict-num) | Retain MIT notice. | Numeric conversions in tiny-skia-path. |
| `syn` | 3.0.10 | Build | MIT OR Apache-2.0 | [dtolnay/syn](https://github.com/dtolnay/syn) | MIT elected; retain notice for build/source redistribution. | Derive parsing; not linked into the app. |
| `tiny-skia` | 0.12.0 | Both | BSD-3-Clause | [linebender/tiny-skia](https://github.com/linebender/tiny-skia) | Retain Google/Yevhenii Reizner copyright, BSD conditions/disclaimer, and non-endorsement term in `NOTICES.md`. | Anti-aliased shapes only. |
| `tiny-skia-path` | 0.12.0 | Both | BSD-3-Clause | [linebender/tiny-skia](https://github.com/linebender/tiny-skia/tree/master/path) | Same BSD-3-Clause notice preserved in `NOTICES.md`. | Path geometry for those shapes. |
| `typed-path` | 0.12.4 | Both | MIT OR Apache-2.0 | [chipsenkbeil/typed-path](https://github.com/chipsenkbeil/typed-path) | MIT elected; retain notice. | Platform-independent zip entry paths. |
| `unicode-ident` | 1.0.27 | Build | (MIT OR Apache-2.0) AND Unicode-3.0 | [dtolnay/unicode-ident](https://github.com/dtolnay/unicode-ident) | MIT election plus Unicode-3.0 notices retained for build/source redistribution; not linked into the app. | Proc-macro identifiers. |
| `windows-link` | 0.2.1 | Windows runtime | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) | MIT elected; retain notice. | Import-library linking for windows-sys. |
| `windows-sys` | 0.61.2 | Windows runtime | MIT OR Apache-2.0 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) | MIT elected; retain notice. | Documented Win32 pointer/GDI/DPI/dialog/window APIs. |
| `zip` | 9.0.0 | Both | MIT | [zip-rs/zip2](https://github.com/zip-rs/zip2) | Retain MIT notice. | OpenRaster zip with deflate only. |
| `zlib-rs` | 0.6.10 | Both | Zlib | [trifectatechfoundation/zlib-rs](https://github.com/trifectatechfoundation/zlib-rs) | Retain Zlib copyright/license and alteration terms. | Resolved DEFLATE implementation. |
| `zmij` | 1.0.23 | Both | MIT | [dtolnay/zmij](https://github.com/dtolnay/zmij) | Retain MIT notice. | Float formatting for serde_json. |

No GPL, LGPL, AGPL, or SSPL expression appears in the resolved metadata. No crate source is vendored into this repository. `NOTICES.md` must accompany binary redistribution. Advisory scanning and source-security review are separate release gates; no clean-bill claim is made here.

## apps/archive (clean-room crate, 2026-12-20)
Clean-room safe-extraction library written for LyfeOS; no upstream code copied. Direct dependencies: `zip` 9.10.0 (MIT, https://github.com/zip-rs/zip2), `tar` 0.4.47 (MIT OR Apache-2.0, https://github.com/alexcrichton/tar-rs), `flate2` 1.1.11 (MIT OR Apache-2.0, https://github.com/rust-lang/flate2-rs), `sevenz-rust2` 0.28.0 (Apache-2.0, https://github.com/hasenbanck/sevenz-rust, the maintained fork of the unmaintained `sevenz-rust`; upgraded 2026-12-20 after `cargo audit` flagged zip 4.6.1 and sevenz-rust 0.6.1), `sha2` 0.10.9 (MIT OR Apache-2.0, https://github.com/RustCrypto/hashes). Full per-crate licence audit of the resolved trees for linux and windows-msvc targets: [apps/archive/DEPENDENCIES.md](../apps/archive/DEPENDENCIES.md). No GPL/LGPL/AGPL code; all pure Rust. Rationale: roadmap P2 Archive requires safe extraction with traversal/symlink/bomb protection; reviewed candidates (7-Zip, ArchiveRclick) are C++/UI-integrated, so a small audited Rust library is the integration point.

## apps/setup (first-party crate, 2026-12-20)
First-party per-user install, uninstall and shell-integration core; no upstream installer code copied and nothing forked. Direct dependencies: `serde` 1.0, `serde_json` 1.0, `sha2` 0.10, `hex` 0.4 (MIT OR Apache-2.0), `ed25519-dalek` 2.2 (BSD-3-Clause, verifying key type), `windows` =0.101.0 on Windows only (MIT OR Apache-2.0, https://github.com/microsoft/windows-rs, same pin as Audio/Workspaces/Notifications). Reuses the in-repo `updater-core` through its public API for signatures, hashes and layout checks. `apps/setup/launcher` (`launch.exe`) uses only `serde`, `serde_json` and, on Windows, `windows` =0.101.0. `apps/setup/cli` (`setup.exe`) uses only the in-repo `setup` crate, `ed25519-dalek` 2.2, `hex` 0.4 and, on Windows, `windows` =0.101.0. `apps/setup/pack` (`pack`, build machine only, never shipped) uses `updater-core`, `ed25519-dalek` 2.2, `rand_core` 0.6 with `getrandom`, `semver` 1.0, `serde_json`, `sha2`, `hex` (all MIT OR Apache-2.0 except ed25519-dalek BSD-3-Clause). Full locked list: [apps/setup/DEPENDENCIES.md](../apps/setup/DEPENDENCIES.md). No GPL, LGPL-only or AGPL code. Packaging formats evaluated but not used: MSIX (Microsoft, no code taken) and the WiX Toolset (MS-RL; v6+ adds the paid Open Source Maintenance Fee, https://docs.firegiant.com/wix/osmf/); rationale in docs/setup/DESIGN.md.

## apps/recovery (first-party crate, 2026-12-20)
First-party verified repair and rollback core; no upstream code copied and nothing forked. Direct dependencies: `serde` 1.0 and `serde_json` 1.0 (MIT OR Apache-2.0, journal lines), `sha2` 0.10 (MIT OR Apache-2.0, plan fingerprint), and for the Updater adapter `ed25519-dalek` 2.2 (BSD-3-Clause, verifying key type) and `semver` 1.0 (MIT OR Apache-2.0). It reuses the in-repo `settings` and `updater-core` crates through their public APIs. Full locked list: [apps/recovery/DEPENDENCIES.md](../apps/recovery/DEPENDENCIES.md). No GPL, LGPL-only or AGPL code. Rationale: Recovery must judge every step by re-reading the state owned by Settings and the Updater, so it builds on their APIs rather than an external recovery tool.

## apps/workspaces (first-party crate, 2026-12-20)
First-party layout engine; no upstream code copied. Idea reference: PowerToys FancyZones, https://github.com/microsoft/PowerToys commit `956d363754a5f3b2fb8bc5a2fdcc3c41fe4c0707`, MIT (no notice owed, nothing copied; rationale in [docs/workspaces/DESIGN.md](workspaces/DESIGN.md)). Round 2 also consulted, for ideas only (no code): komorebi v0.1.41 (Komorebi License 2.0, source-available, not reusable), GlazeWM v3.10.1 (GPL-3.0), AquaSnap 1.24.1 (proprietary), VirtualDesktopAccessor and MScholtes/VirtualDesktop (MIT); details in [docs/workspaces/RESEARCH.md](workspaces/RESEARCH.md). Round 2 added no dependencies. Direct dependencies: `serde` 1.0.230 (MIT OR Apache-2.0, https://github.com/serde-rs/serde), `toml` 0.9.12 (MIT OR Apache-2.0, https://github.com/toml-rs/toml), Windows only `windows` 0.101.0 (MIT OR Apache-2.0, https://github.com/microsoft/windows-rs). Resolved tree from `apps/workspaces/Cargo.lock` (linux + windows-msvc): proc-macro2 1.0.107, quote 1.0.47, serde_core/serde_derive 1.0.230, serde_spanned 1.1.3, syn 2.0.119 and 3.0.10, toml_datetime 0.7.5, toml_parser 1.1.7, toml_writer 1.2.0, windows-* 0.101.0 support crates (all MIT OR Apache-2.0); unicode-ident 1.0.27 ((MIT OR Apache-2.0) AND Unicode-3.0); winnow 0.7.15 and 1.0.5 (MIT). No GPL, LGPL or AGPL.

## apps/notifications (first-party crate, 2026-12-20; local thumbnail/options update 2026-12-21)
First-party notification core; no upstream code copied, nothing forked. Windows APIs used are documented OS APIs (Windows.UI.Notifications toasts, `SHQueryUserNotificationState`), called through `windows` 0.101.0 (MIT OR Apache-2.0, https://github.com/microsoft/windows-rs), Windows only. Other direct dependencies: `serde` 1.0.230 and `serde_json` 1.0.157 (MIT OR Apache-2.0, https://github.com/serde-rs) for the history log; in-repo `settings`, `resource-engine`, and `screenshot-config` through Settings. Full locked list: [apps/notifications/DEPENDENCIES.md](../apps/notifications/DEPENDENCIES.md). No GPL, LGPL or AGPL. Rationale: a small shared library is lighter than adopting a notification framework, and keeps the "never approve from a notification" rule in one place.

## apps/daily (first-party crate, 2026-12-21)
Clean-room offline calculator, persistent clock and Markdown sticky notes; no upstream application code or assets copied. Direct dependencies: `rust_decimal` 1.43.0, MIT, https://github.com/paupino/rust-decimal commit `8592462ca2d928ea46e6358e530a5c7d4b38f7d6` (default features disabled except `std`; exact decimal arithmetic/conversions), `serde` 1.0.230 and `serde_json` 1.0.157, MIT OR Apache-2.0, https://github.com/serde-rs commit `0233d417233589e5429d6235cacdb93d738d543a` and https://github.com/serde-rs/json commit `fb0e0849a5f39efdf2847519d762fd130ec9f290` (versioned local clock JSON). Windows-only Notifications reuse pulls `windows` 0.101.0, MIT OR Apache-2.0, https://github.com/microsoft/windows-rs commit `ac9f713f12ba61f08ad93636c7b5d602988b8320`; Daily's own shell uses hand-written Win32 FFI. Notepad 0.1.0 and its `regex` 1.13.2 graph are dev-only for a real vault compatibility test; regex upstream commit `4226f214c56e584304520adb9080bcc4c792390e`, MIT OR Apache-2.0. Full activated Linux/Windows/build/dev graph, exact versions, licenses, first-party paths and reproduction commands: [apps/daily/SBOM.md](../apps/daily/SBOM.md). No GPL/LGPL/AGPL/SSPL package appears in the activated graph. No advisory-scan pass is claimed because cargo-deny/cargo-audit were unavailable. Rationale: the repository has no selected UI framework, so small tested cores plus a thin solid-surface Win32 shell avoid a new UI/runtime supply chain; Notifications and Notepad formats are reused rather than duplicated.

## apps/screenshot and crates/screenshot-config (first-party, 2026-12-21; history/offline-OCR follow-up)
Clean-room Screenshot implementation; no upstream application code, icons, models, language packs, or media copied. Direct third-party dependencies are `png` 0.18.1 (MIT OR Apache-2.0, https://github.com/image-rs/image-png) for lazy PNG encoding/decoding and memory-only history thumbnails, `font8x8` 0.3.1 (MIT code and public-domain 8×8 font data, https://gitlab.com/saibatizoku/font8x8-rs) for minimal annotation text, Windows-only `windows-sys` 0.61.2 (MIT OR Apache-2.0, https://github.com/microsoft/windows-rs) for documented GDI, per-monitor DPI, `RegisterHotKey`, layered-window, and clipboard APIs, and Windows-only `windows` 0.101.0 (MIT OR Apache-2.0, https://github.com/microsoft/windows-rs) for local `Windows.Media.Ocr.OcrEngine`, `SoftwareBitmap`, and cryptographic-buffer interop. Notifications also uses `windows` 0.101.0 for local toast delivery. OCR uses recognizer languages already installed in the Windows user profile; Screenshot downloads no model or language pack and introduces no Python, cloud, network, or native OCR dependency. This avoided adding a separate OCR crate and its model/licensing supply chain. Every resolved package, exact version, license, upstream URL, target, and rationale is recorded in [apps/screenshot/SBOM.md](../apps/screenshot/SBOM.md); `Cargo.lock` pins checksums. No GPL/LGPL/AGPL/SSPL package appears in either resolved graph. Build independently rather than fork because the required interaction is a small DIB-first, no-focus capture flow and the repository has no approved UI framework; the headless core stays behind traits with a thin Win32 front-end. Microsoft API references and evidence limits are in [docs/screenshot/DESIGN.md](screenshot/DESIGN.md).

## apps/media (first-party crate, 2026-12-21)
Clean-room local image/audio/video viewer; no upstream application code, icons, codecs, media, or worker process copied. Direct dependencies: `image` =0.25.9 (MIT OR Apache-2.0, https://github.com/image-rs/image) with default features disabled and only BMP/GIF/JPEG/PNG/WebP enabled; `kamadak-exif` =0.6.1 (BSD-2-Clause, https://github.com/kamadak/exif-rs); Windows-only `windows` and `windows-core` =0.101.0 (MIT OR Apache-2.0, https://github.com/microsoft/windows-rs) for documented Win32/GDI/clipboard/COM/Media Foundation APIs; and the in-repo `design-tokens` path crate. Media Foundation uses installed Windows codecs and a canonical local byte stream with `MFSTARTUP_NOSOCKET`; no ffmpeg/mpv worker or bundled codec is present. AVIF is not enabled: optional `image` routes need separate native/MPL/BSD review, `zenavif` is AGPL/commercial, and other candidates did not receive a completed pinned provenance/conformance audit. Every resolved package, exact version, declared licence, upstream URL, target, and rationale is recorded in [apps/media/SBOM.md](../apps/media/SBOM.md); `Cargo.lock` pins checksums. No GPL/LGPL/AGPL/SSPL expression appears in the locked metadata. PR 24 selected no UI framework, so the front-end is thin Win32 with a headless tested core. Linux tests and MSVC cross-checks only; nothing ran on Windows.

## crates/syntax-highlight and terminal colour schemes (first-party, 2026-12-20)
First-party lexers for Rust, JSON, TOML, shell, PowerShell and Markdown; no upstream code or grammar copied, nothing forked. Only dependency: the in-repo `design-tokens` crate (`serde_json` 1, MIT OR Apache-2.0). Considered and not used: `syntect` (MIT, bundles Sublime grammars and onig/fancy-regex), `tree-sitter` (MIT, needs a C toolchain and per-language grammars), `inkjet` (MIT/Apache, tree-sitter based); a viewer needs lexical colouring only. The Terminal colour-scheme output follows the documented Windows Terminal JSON fragment format (https://learn.microsoft.com/en-us/windows/terminal/json-fragment-extensions), WezTerm colour-scheme TOML and Alacritty TOML; no code from those projects. No GPL, LGPL or AGPL.

## JARVIS prototype inventory

The clean-room JARVIS prototype imports no upstream application, inference, ASR or TTS code/assets. Its locked Rust dependency license metadata and provenance limits are recorded in [apps/jarvis/THIRD_PARTY.md](../apps/jarvis/THIRD_PARTY.md). That inventory is not a completed legal audit or generated SBOM; distribution requires notice and license review.

## App audits
- [Preview design](preview/DESIGN.md) and [dependency audit](../apps/preview/DEPENDENCIES.md): clean-room bounded document/image parsers, isolated workers, hayro 0.10.0 PDF page rendering, and an optional eframe/egui 0.35 UI. Exact crate versions and checksums are pinned in `apps/preview/Cargo.lock`. MPL-2.0 obligations for `resvg`/`usvg`, hayro notices, UI font licenses, and the target-specific `self_cell` Apache-2.0 license-branch choice are recorded. PR #18 design-token provenance is in `apps/preview/UI_TOKENS.md`.

## Resource-engine CI actions

Manifests were reviewed at the recorded commits. This is a CI dependency and manifest review, not a claim of a line-by-line security audit. Both actions are CI-only integrations; no action source is vendored or redistributed, no fork is made, and no product performance claim is based on them. MIT license and notice obligations remain with any redistribution of the upstream action source.

| Action | Exact source and revision | License | Dependencies and security scope | Integration rationale |
|---|---|---|---|---|
| Checkout | https://github.com/actions/checkout commit `11d5960a326750d5838078e36cf38b85af677262` (`v4.4.0`, also `v4`) | MIT | Uses the GitHub runner and git. Workflow grants `contents: read` and sets `persist-credentials: false`; no SSH key or extra token is configured. | Checkout only the repository needed by the two CI jobs. |
| Rust toolchain | https://github.com/dtolnay/rust-toolchain commit `e3de266d830a87de7ef0d2a8fd0427848d6e58f1` (`stable` branch at review) | MIT | Composite action invokes rustup and official Rust distribution endpoints. Rust is pinned to `1.100.1`; only the requested components/target are installed. Review covers the manifest and download path, not the entire rustup toolchain. | Reproducible Linux formatting/lint/tests and an MSVC target compile-check without adding a crate dependency. |

The crate's `Cargo.lock` contains only `resource-engine`; its third-party package SBOM is therefore empty. CI action versions are recorded here rather than tracked as floating tags in the workflow.

## Resource-engine-bench provenance and license review

The policy core is first-party code. On `vibe/main` the bench depends on the canonical `apps/resource-engine` crate (PR #29) by path; PR #31's identical vendored snapshot of commit `397c18bbd0ebf69e781a47e74d7462b5688676e0` was removed there. See `apps/resource-engine-bench/VENDORED-CORE.md`. It is not an external dependency and no new license is asserted for it or the bench crate. Both crates use `publish = false`; repository licensing remains an owner decision.

`Cargo.lock` is the exact package SBOM. The table below was generated from `cargo metadata --locked --format-version 1`. License fields and direct manifests were reviewed, not every line of transitive source. No copyleft license was present in the locked metadata. MIT, Apache-2.0, Unlicense, and Unicode-3.0 terms are permissive for this use. Upstream licenses and notices must be retained when redistributing the corresponding packages. Cargo downloads those packages and their notices rather than this repository vendoring them.

| Package | Locked version | Declared license | Upstream |
|---|---|---|---|
| itoa | 1.0.19 | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa |
| memchr | 2.8.4 | Unlicense OR MIT | https://github.com/BurntSushi/memchr |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | https://github.com/dtolnay/proc-macro2 |
| quote | 1.0.47 | MIT OR Apache-2.0 | https://github.com/dtolnay/quote |
| serde | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| syn | 2.0.119 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| syn | 3.0.10 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident |
| windows | 0.61.3 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-collections | 0.2.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-core | 0.61.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-future | 0.2.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-link | 0.1.3 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-numerics | 0.2.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-result | 0.3.4 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-strings | 0.4.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-threading | 0.1.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| zmij | 1.0.23 | MIT | https://github.com/dtolnay/zmij |

Direct dependencies were selected for JSON serialization and supported Windows APIs. Transitive packages are build/runtime implementation details recorded here for provenance; no performance or security claim is inferred from license metadata. `windows` is used only for the Windows target. `serde` and `serde_json` are used on all targets for JSONL and summaries.

## Resource-engine-JARVIS adapter provenance and license review

The adapter is first-party code and imports no upstream application or inference runtime. Its normal dependencies are the canonical first-party `jarvis-core`, `resource-engine`, and `resource-engine-bench` path crates; `serde_json` 1.0.157 is a dev-only dependency for JSONL round-trip tests. It reuses the bench's supported Windows sensor implementation rather than adding another DXGI binding.

`apps/resource-engine-jarvis/Cargo.lock` is the exact package SBOM. Its resolved third-party packages and versions are the union of the JARVIS and bench inventories above: `itoa`, `memchr`, `proc-macro2`, `quote`, `serde`, `serde_core`, `serde_derive`, `serde_json`, `syn` 2.0.119/3.0.10, `unicode-ident`, `zmij`, and the listed `windows` 0.61.3 family. No additional package family or copyleft license is introduced by the locked metadata. This is a manifest/license-metadata review, not a complete source security or legal audit; upstream notices remain required on redistribution.

The external `llama-server` and GGUF remain user-supplied and are neither linked nor modified by this crate. The worker exporter does not inject into another process. Actual worker VRAM remains unmeasured until the intended worker explicitly hosts the export and its process identity is verified.

## Resource-engine-bench CI actions

Manifests were reviewed at the recorded commits. This is a CI dependency and manifest review, not a claim of a line-by-line security audit. Both actions are CI-only integrations; no action source is vendored or redistributed, no fork is made, and no product performance claim is based on them. MIT license and notice obligations remain with any redistribution of the upstream action source.

| Action | Exact source and revision | License | Dependencies and security scope | Integration rationale |
|---|---|---|---|---|
| Checkout | https://github.com/actions/checkout commit `11d5960a326750d5838078e36cf38b85af677262` (`v4.4.0`, also `v4`) | MIT | Uses the GitHub runner and git. Workflow grants `contents: read` and sets `persist-credentials: false`; no SSH key or extra token is configured. | Checkout only the repository needed by the CI jobs. |
| Rust toolchain | https://github.com/dtolnay/rust-toolchain commit `e3de266d830a87de7ef0d2a8fd0427848d6e58f1` (`stable` branch at review) | MIT | Composite action invokes rustup and official Rust distribution endpoints. Rust is pinned to `1.100.1`; only requested components/targets are installed. Review covers the manifest and download path, not the entire rustup toolchain. | Reproducible Linux fixture/core tests, formatting, lint, and MSVC compile-checks. |

## Automation prototype direct dependencies

Package metadata and `.cargo_vcs_info.json` were inspected from the exact crates used by the build. Existing direct dependencies use `MIT OR Apache-2.0`; `ed25519-dalek 2.2.0` uses `BSD-3-Clause`. Distributions must retain the applicable copyright and license notices. Exact direct versions are pinned in `apps/automation/Cargo.toml`, and all transitive versions and checksums are recorded in `apps/automation/Cargo.lock` as the prototype SBOM. No upstream source was copied into this repository and no binaries are committed.

| Crate | Exact source revision | Use and audit notes |
|---|---|---|
| `serde 1.0.230` | [serde-rs/serde `0233d417233589e5429d6235cacdb93d738d543a`](https://github.com/serde-rs/serde/tree/0233d417233589e5429d6235cacdb93d738d543a/serde) | Typed worker/plan serialization. Derive macros are build-time only. Package includes MIT and Apache license texts. |
| `serde_json 1.0.157` | [serde-rs/json `fb0e0849a5f39efdf2847519d762fd130ec9f290`](https://github.com/serde-rs/json/tree/fb0e0849a5f39efdf2847519d762fd130ec9f290) | Local stdin/stdout worker JSON and canonical permission encoding. Messages are capped at 64 KiB; no network use. Package includes MIT and Apache license texts. |
| `sha2 0.10.9` | [RustCrypto/hashes `82c36a428f8d6f05f3bfccdedb243e9d1f85359d`](https://github.com/RustCrypto/hashes/tree/82c36a428f8d6f05f3bfccdedb243e9d1f85359d/sha2) | SHA-256 identity receipts, backup previews, and read-only undo verification. Package includes MIT and Apache license texts. |
| `ed25519-dalek 2.2.0` | [dalek-cryptography/curve25519-dalek `8016d6d9b9cdbaa681f24147e0b9377cc8cef934`](https://github.com/dalek-cryptography/curve25519-dalek/tree/8016d6d9b9cdbaa681f24147e0b9377cc8cef934/ed25519-dalek) | Optional recipe signing and strict verification; Rust 1.81 minimum. Uses only `std` and `zeroize`; default features and the `fast` precomputed-table path are disabled. [BSD-3-Clause license](https://github.com/dalek-cryptography/curve25519-dalek/blob/8016d6d9b9cdbaa681f24147e0b9377cc8cef934/ed25519-dalek/LICENSE); retain its copyright, conditions, and disclaimer. This is not MIT/Apache-2.0. |
| `libc 0.2.161` | [rust-lang/libc `63b4a641b774f451d4faa2e1b8d3ec0fe7e03c44`](https://github.com/rust-lang/libc/tree/63b4a641b774f451d4faa2e1b8d3ec0fe7e03c44) | Linux only; used for `kill(-pgid, SIGKILL)` and `ESRCH`. Package includes MIT and Apache license texts. |
| `windows-sys 0.59.0` | [microsoft/windows-rs `308e08ec259027ebbef11b8ef838923626bf821e`](https://github.com/microsoft/windows-rs/tree/308e08ec259027ebbef11b8ef838923626bf821e/crates/libs/sys) | Windows only; Job Object, process, and `ShellExecuteW` declarations. No Windows binary is redistributed by this repository. License expression verified from package metadata; retain upstream notices in distributions. |
| `static_assertions 1.1.0` | [nvzqz/static-assertions-rs `18bc65a094d890fe1faa5d3ccb70f12b89eabf56`](https://github.com/nvzqz/static-assertions-rs/tree/18bc65a094d890fe1faa5d3ccb70f12b89eabf56) | Development only; proves the JARVIS adapter lacks execution, approval, and reset traits. Package includes MIT and Apache license texts. |

This is a prototype dependency inventory, not a distribution approval or a claim of independent security, maintenance, or performance benchmarking. Transitive crates still require license/security review before packaging. No performance claims are made.

## Referenced LyfeOS crates on `vibe/main`

These were read-only design references at commit [`e7243f01a22d0dc608c343fc3d1405d92f114547`](https://github.com/heylyfe/LyfeOS/tree/e7243f01a22d0dc608c343fc3d1405d92f114547). That branch was not merged, checked out, or copied into this PR. Automation has no path dependency on any of these crates.

| Reference | Version and upstream URL | Licence status and use limit |
|---|---|---|
| `updater-core`, `apps/updater/src/manifest.rs` | 0.1.0; [source at the reference commit](https://github.com/heylyfe/LyfeOS/tree/e7243f01a22d0dc608c343fc3d1405d92f114547/apps/updater) | No licence metadata or Updater licence file was present in the referenced snapshot. No code was copied or redistributed; only the general canonical-JSON/`verify_strict` design pattern was reused. All rights remain with their owners. |
| `settings`, `apps/settings/src/schema.rs` | 0.1.0; [source](https://github.com/heylyfe/LyfeOS/tree/e7243f01a22d0dc608c343fc3d1405d92f114547/apps/settings) and [MIT licence](https://github.com/heylyfe/LyfeOS/blob/e7243f01a22d0dc608c343fc3d1405d92f114547/apps/settings/LICENSE), copyright LyfeOS contributors | Informed the typed settings-menu fields and validated default-off model. No code or direct dependency was taken; any future copied code or distribution must retain the MIT notice. |
| `resource-engine`, `apps/resource-engine/src/sensor.rs` and `policy.rs` | 0.1.0; [source at the reference commit](https://github.com/heylyfe/LyfeOS/tree/e7243f01a22d0dc608c343fc3d1405d92f114547/apps/resource-engine) | No licence metadata or licence file was present in the referenced snapshot. No code was copied; only the trait/adapter boundary was used as a design reference. Its documentation disclaims physical Windows sensor, game, and anti-cheat validation. |
| `resource-engine-jarvis`, `apps/resource-engine-jarvis/src/adapter.rs` | 0.1.0; [source at the reference commit](https://github.com/heylyfe/LyfeOS/tree/e7243f01a22d0dc608c343fc3d1405d92f114547/apps/resource-engine-jarvis) | No licence metadata or licence file was present in the referenced snapshot. No code was copied; the reference reinforces keeping JARVIS behind a narrower adapter rather than granting host powers. |

Unclear licence status is a blocker for copying or distributing those reference crates, not a claim that their ideas cannot be discussed. The new Automation types and tests were written independently for this PR.

## Automation CI action

| Action | Exact source revision | Use and licence |
|---|---|---|
| `actions/checkout` | [`11bd71901bbe5b1630ceea73d27597364c9af683` (v4.2.2)](https://github.com/actions/checkout/tree/11bd71901bbe5b1630ceea73d27597364c9af683) | Reads the pull-request branch for Linux and Windows jobs. [MIT License](https://github.com/actions/checkout/blob/11bd71901bbe5b1630ceea73d27597364c9af683/LICENSE), copyright GitHub, Inc. and contributors; retain the notice in redistributions. |

## apps/launcher (first-party)

Clean-room optional Win32 launcher; no upstream launcher code, icons, or assets copied and nothing forked. It integrates only through the in-repo `lyfe-search` public API behind `SearchProvider` and `setup-launcher`'s public `resolve` function. Search is a Windows-only path dependency because its existing storage-feed code uses Windows file sharing; Launcher does not edit Search, Explorer, or Storage. Direct third-party dependencies are `serde` 1.0.230 and `serde_json` 1.0.157 (MIT OR Apache-2.0), Windows-only `windows-sys` 0.61.2 (MIT OR Apache-2.0), and dev-only `tempfile` 3.27.0 (MIT OR Apache-2.0). Exact source revisions are serde `0233d417233589e5429d6235cacdb93d738d543a`, serde_json `fb0e0849a5f39efdf2847519d762fd130ec9f290`, windows-sys `32c3144490c016fe496a0aed769bce60987a2e9d`, and tempfile `5c8fa12eb584931b4f1bccfde87eb72fbfa7dc61`; `setup-launcher` also brings the existing `windows` 0.101.0 family at upstream revision `ac9f713f12ba61f08ad93636c7b5d602988b8320`. Versions and registry checksums are pinned in `apps/launcher/Cargo.lock`. The complete runtime/dev/other-target inventory, licenses, upstream URLs, first-party undeclared-license limits, and the WASI-only `r-efi` lock entry are in [apps/launcher/SBOM.md](../apps/launcher/SBOM.md). No GPL/LGPL/AGPL package appears in the filtered Linux or Windows runtime graphs. This is a manifest/license-metadata review, not a source-security audit or redistribution approval; upstream notices and first-party license review remain required before release.
