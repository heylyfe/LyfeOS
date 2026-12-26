# Clipboard specification

## Scope

P2 standalone prototype in `apps/clipboard`, expanding draft PR #22. The required design was written first at `docs/clipboard/DESIGN.md`. The implementation provides local text, RTF, image, and file-list history; a searchable Windows popup and global hotkey; bounded retention; manual history clear; optional encryption; and a separate pinned-collection store. It has no network behavior, telemetry, autostart, or background clipboard collection.

### Non-goals

- Cloud sync, accounts, telemetry, crash reporting, updates, or network file access.
- Reading copied file contents, OCR, or guaranteed secret detection.
- Password-manager functionality or automatic pin capture.
- Installer, shell replacement, elevation, startup registration, or OS optimization.
- Physical Windows compatibility claims without owner-hardware testing.

## Architecture

- `content.rs`: tagged text/RTF/RGBA-image/file-list values, validation, summaries, search text, Base64 JSON representation, and redaction.
- `history.rs`: format-1 history, legacy text-entry decoding, capture policy, deduplication, retention, clear, and search. `HistoryConfig` and app-name normalization are re-exported from the shared `clipboard-config` crate rather than defined here.
- `notepad.rs`: sensitive-source reassessment, UTC dates, safe filenames, Markdown rendering, local-folder validation, create-new Notepad export with collision suffixes, and PNG image attachments for Inbox exports.
- `pins.rs`: independent format-1 pin store, categories, `PinDraft`, editing, compact ordering, sensitive-pin policy, search/shortcuts, and atomic bundle merge.
- `search.rs` and `sensitivity.rs`: shared case-insensitive all-term search and credential/token/password-manager heuristics.
- `storage.rs`: separate history/pin codecs, domain-separated encryption, legacy-history decryption, atomic files, and local pin exchange.
- `platform/mod.rs`: whole-content backend and start/stop/notification listener traits with unsupported-platform implementations.
- `platform/windows.rs`: owner opt-out handling, source process lookup, HDROP/RTF/PNG/DIB/Unicode readers, HDROP/RTF/DIB/Unicode writers, primary work-area queries, and animation preferences.
- `platform/windows/listener.rs`: message-only clipboard notification window; it never reads clipboard data.
- `theme.rs` with `design_tokens::EMBEDDED_JSON` from the shared path crate: canonical token loading, alias resolution, WCAG math, light/dark/high-contrast `egui::Style` mapping, theme resolution, reduced motion, and DPI fitting/readability logic.
- `app/view.rs`: the popup drawing (search, cards, settings, pin editor); `app/tests.rs` drives it headlessly.
- `app.rs`: hidden-by-default `egui`/`eframe` popup, Ctrl+Alt+V host, AccessKit, foreground listener lifecycle, search, pin/category editing, numbered paste, confirmed clear, and session-local theme selection.
- `main.rs`: two-store CLI workspace, whole-content commands, pin/category management, Notepad export, local exchange, encryption, and popup startup.
- `tools/check_licenses.py`: supported-target metadata license check and `DEPENDENCIES.md` generator.

## Defaults and decisions

- Ctrl+Alt+V opens the popup. The host can wait hidden but does not read the clipboard while hidden. Opening captures once; listening and rendering occur only while visible. Exit is explicit and there is no autostart.
- History defaults to 100 entries, 30 days, and 16 MiB. Text/RTF/image/file-list limits are 64 KiB, 1 MiB, 4 MiB RGBA, and 64 KiB/1,024 paths respectively.
- History and pins are separate files. `clear` and `clear-all` delete all history entries only; retention never mutates pins or categories. A custom history path defaults to a sibling `pins.json`.
- Pins default to 500 items, 50 user categories, and 32 MiB. Limits reject new items rather than evicting existing pins. `General` remains first and cannot be renamed, moved, or deleted.
- Pins are manual only. Excluded apps and password-manager formats are hard blocks. Other sensitive heuristics require an explicit warning override. Image pin dialogs warn that pixels are not OCR-scanned.
- Search is case-insensitive and requires all terms. The first nine visible pins map to 1–9 when results have focus, preserving numeric input in search.
- Import is atomic and non-destructive: matching categories are reused, incoming pins receive new IDs, and existing pins are not overwritten.
- Encryption is off by default. History, pins, and exchange bundles use different authentication labels. Export without `--encrypt` prints a plaintext warning.
- Exchange is local only; URLs, UNC paths, and device paths are rejected. File lists are metadata and are never opened.
- `HistoryConfig` is owned only by `crates/clipboard-config`; the app and Settings share that type, and the app preserves its existing re-exports and validation messages.
- `send-to-notepad` defaults to `%USERPROFILE%\Documents\LyfeOS Notes\Inbox`, uses current UTC dates and create-new collision suffixes, and never overwrites. Excluded apps and sensitive content are skipped before folder creation. Rich text exports its plain fallback. Images export as PNG files in the sibling `Attachments/` folder with relative Markdown links; image destinations must be named `Inbox`.
- Popup theme defaults to System with a light fallback. Manual System/Light/Dark/High contrast overrides last for the current session only.
- Canonical JSON comes from `design_tokens::EMBEDDED_JSON` through the `design-tokens` path dependency. The old PR #18 snapshot and provenance file are removed; there is no runtime download.
- Token font sizes are exact, but the JSON supplies font stacks rather than font files, so egui proportional/monospace families are the fallback. Native DPI scaling is not multiplied again. The 480×640 initial and 440×360 minimum logical sizes fit within 90% of primary work-area width and 85% of height using egui's creation-time scale.
- Reduced motion zeroes egui animation/scroll durations and disables spinners when either Windows animation flag is off. Focus rings are 2 logical pixels, or 3 for high contrast. Active/selected controls use raised surfaces and selection uses accent text so focused and selected states retain visible, tested contrast.

## Dependencies and licenses

Core dependencies cover serialization, Base64, regular expressions, Argon2id, XChaCha20-Poly1305, OS randomness, zeroization, prompts, atomic files, and cross-platform `egui` style mapping tests. The local `clipboard-config` path dependency owns shared history policy, and `design-tokens` supplies canonical UI JSON. The latter currently has no licence metadata, so the licence validator is blocked and `DEPENDENCIES.md` has not been regenerated; no terms are inferred. Windows-only dependencies provide `eframe`, AccessKit, and global hotkeys; the existing `image` dependency handles Windows decoding and cross-platform PNG attachment encoding. No Chromium or upstream application source is used.

`DEPENDENCIES.md` is generated from Cargo metadata for the union of the actual `x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu` graphs. It records every built package's version, direct/transitive scope, declared license, and targets. The checker fails on missing licenses, GPL/LGPL/AGPL/SSPL expressions (including dual licenses), lockfile changes, and stale reports. Unused packages for other targets can remain in Cargo's lockfile and are identified as outside the supported graphs.

## Verification matrix

- Content: text/RTF/image/file validation, exact RGBA lengths, local-path rejection, summaries, redaction, and search.
- History: shared-config type identity/defaults/normalization, all content deduplication, sensitive apps/content, custom exclusions, count/byte/age retention, clear, legacy plain JSON, legacy encrypted data, and debug redaction.
- Pins: categories, edit/move/reorder, General safeguards, delete-with-move, search and shortcut order, hard sensitive blocks, warning overrides, non-destructive merge, and atomic warning rejection.
- Storage: plaintext/encrypted round trips, wrong passphrases, tampering, domain separation, local exchange, history clear/retention preserving pins, atomic replacement, malformed input, and Unix `0600` permissions.
- Platform: fake whole-content backend and start/stop/notification listener traits on Linux.
- Theme: canonical aliases and sizes, actual `egui::Style` mapping for all three themes, every declared and popup-used WCAG pair, focus over active/selected controls, system/manual resolution, zero reduced motion, and 100/150/200% DPI fitting/readability on Linux.
- CLI: capture/list/show/clear/clear-all, pin creation/edit/search, default password-manager app/format exclusions, sensitive warnings, local export/import, expiry before reveal, and Notepad creation/collision/skipped-source behavior.
- Notepad: UTC/leap-date names, safe slugs, Markdown metadata/body, file-list and rich-text representations, create-new repeat sends, excluded legacy sources and images, sensitive skips, native-absolute folder validation, invalid titles, PNG decode/pixel round trips, relative attachment links, image collisions, and non-Inbox image destination rejection.
- MSVC cross-check on Linux: all targets compile and pass Clippy with warnings denied for `x86_64-pc-windows-msvc`, including the actual popup and listener.
- Licenses: `python3 tools/check_licenses.py` is **blocked** by `prohibited or missing license: ('design-tokens', '0.1.0', None)`; the owner must resolve the shared crate's licensing before the report can be regenerated.

Physical Windows validation remains for hotkey registration/conflicts, hidden-read absence, listener shutdown, AccessKit/screen readers, DPI/contrast, numeric paste focus, HDROP/RTF/PNG/DIB interoperability, bitmap-only sources, ACLs, Notepad default-folder resolution, image capture/export, create-new note/attachment collisions, and gaming/anticheat compatibility. No screenshots or runtime accessibility claims are made in the headless environment. **Nothing ran on Windows in the agent sandbox.**

## Performance budgets

No benchmarks are claimed. Measure release builds on the repository's Ryzen 5 9600X target before integration and report variance:

- Text capture policy: p95 below 25 ms, excluding storage and process startup.
- Maximum 4 MiB image validation: p95 below 100 ms.
- Visible popup capture: p95 below 150 ms, excluding encryption and storage.
- Hidden clipboard reads and hidden rendering: zero, verified with OS instrumentation.
- Listener shutdown: below 250 ms after Hide/Escape.
- Clipboard open contention: five attempts over approximately 200 ms, then a visible error.
- Memory: remain within the configured 16 MiB history and 32 MiB pin decoded-content budgets plus documented JSON/UI overhead; measure actual working set rather than assuming it.

## Risks and rollback

Primary risks are heuristic false positives/negatives, unavailable source identity, image/RTF format gaps, passphrase loss, global-hotkey conflicts, and untested physical Windows behavior. This remains a draft and is not evidence of runtime validation.

Code rollback removes `apps/clipboard` and `docs/clipboard`. User rollback deletes the selected history/pin files and explicit export files. `clear` and `clear-all` remove history while preserving pins and categories. There is no installer, service, startup entry, driver, or OS configuration to roll back.
