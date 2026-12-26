# Clipboard design

## Privacy model

Clipboard is a local-only Windows 11 application. It has no network client, telemetry, account, updater, crash reporter, cloud sync, or hidden data collection. The application never reads the contents of files in a copied file list and rejects UNC/device paths so that paste and import operations do not initiate network access.

The default hotkey is **Ctrl+Alt+V**. A host process may wait for that hotkey while the popup is hidden, but it does not read the clipboard while hidden. The clipboard listener starts only when the popup is visible and stops when it closes. Opening the popup captures the current clipboard once; subsequent changes are captured only while it remains visible. Rendering is suspended while hidden. There is no autostart, tray capture, startup registration, or resident clipboard history service by default. The one exception is opt-in: with **Save everything I copy** ticked in Helper's tray menu, Helper listens for clipboard changes and starts `clipboard capture --background` for each one. That process applies every exclusion below, stores the item and exits; Helper itself never reads the content.

History and pins have separate stores:

- `%LOCALAPPDATA%\Clipboard\history.json` contains ordinary history and capture policy.
- `%LOCALAPPDATA%\Clipboard\pins.json` contains categories and pins.
- `CLIPBOARD_HISTORY_FILE` and `CLIPBOARD_PINS_FILE` can override those paths for portable/local use and tests.

Clearing history with `clear` or `clear-all` deletes only the history store and does not require access to the pin store. Pins and categories are preserved. Retention applies only to history. Pins are never automatically captured, expired, or evicted by history policy. Pin-specific safety limits reject new pins rather than deleting existing pins.

Both stores support optional authenticated encryption with independent random salts and nonces. Encryption is off by default. A passphrase is prompted interactively, is never persisted, and has no recovery mechanism. Plaintext export requires an explicit warning. Writes use same-directory temporary files, flushing, and atomic replacement. Unix files use mode `0600`; Windows files inherit the per-user profile ACL.

Sensitive-source exclusions run before any history persistence. Excluded applications and recognized password-manager formats are blocked for both history and pin creation/import. Token-like strings, credential assignments, private keys, and similar heuristics are blocked from automatic history; pin creation displays a clear warning and requires an explicit override. Pins are always created manually, never as a side effect of capture. Image pixels cannot be OCR-scanned, so the pin dialog states that visible text in images is not inspected. File lists are checked as path text but file contents are never opened.

Filtering is best-effort, not a guarantee of secret detection. Clearing and memory zeroization do not guarantee erasure from SSD wear leveling, swap, crash dumps, backups, the system clipboard, or other processes.

## Pin data model

The pin store is versioned independently from history. All identifiers are stable `u64` values within a store, and timestamps are Unix milliseconds.

```text
PinStore
  format_version: u16 = 1
  next_category_id: u64
  next_pin_id: u64
  categories: ordered Category[]
  pins: ordered Pin[]

Category
  id: u64
  name: string, 1..60 characters
  position: u32
  created_at_unix_ms: u64

Pin
  id: u64
  category_id: u64
  label: string, 0..120 characters
  content: ClipboardContent
  source_app: optional string
  position: u32 within category
  created_at_unix_ms: u64
  updated_at_unix_ms: u64
```

A built-in `General` category is the fallback, remains first, and cannot be renamed, reordered, or deleted. User categories can be named, renamed, reordered after `General`, and deleted; deleting a non-empty category moves its pins to `General`. Pins can be edited, moved between categories, and reordered. Positions are compacted after every mutation. Labels provide searchable names for images and other content that has little or no text.

Default pin safety limits are 500 pins, 50 user categories, and 32 MiB total encoded content. Reaching a limit rejects the new pin/category without evicting anything. History retention and history clearing never call pin eviction.

Pin export contains only `format_version`, categories, and pins; it excludes history, capture policy, exclusion lists, and passphrases. Import defaults to non-destructive merge: categories match case-insensitively by name, incoming pins receive new local IDs, and existing pins are never overwritten. Imported content passes the same size, path, source-app, and sensitive-content policy as interactive pin creation. Any blocked item aborts the entire import without partial writes. Heuristic warnings require an explicit import override.

## Clipboard content model

`ClipboardContent` is a tagged, versioned value with four variants:

- `Text`: UTF-8 text, maximum 64 KiB.
- `RichText`: plain-text search fallback plus RTF bytes, maximum 1 MiB; RTF must have a valid `{\rtf1` header.
- `Image`: straight-alpha RGBA pixels, width, and height; maximum 4,096 pixels per axis, 1,048,576 pixels total, and 4 MiB decoded data. Base64 is used only as a JSON representation.
- `Files`: 1..1,024 absolute local path strings, maximum 64 KiB total. UNC, device, and relative paths are rejected. File existence and contents are not inspected.

History defaults to 100 entries, 30 days, and 16 MiB total decoded content. Exact content duplicates are suppressed. Newest entries are retained first. Content is validated on capture, load, pin edit, and import. Debug output redacts content.

The Windows backend maps Unicode text to `CF_UNICODETEXT`, RTF to the registered `Rich Text Format` format, images to packed DIB/PNG clipboard data, and file lists to `CF_HDROP`. Rich text paste includes both RTF and Unicode fallback. Image paste uses a packed 32-bit DIB. Reads support packed 24/32-bit BI_RGB DIB and PNG; bitmap-only `CF_BITMAP` sources without DIB/PNG are rejected explicitly. Format interoperability remains a physical Windows validation item.

## Search, popup, and paste

The native lightweight popup uses `egui`/`eframe` with AccessKit rather than Chromium. It follows the repository's solid cobalt/sky/paper/lilac/ink surfaces, readable typography, DPI scaling, keyboard navigation, contrast, and reduced-motion requirements. It has no animation loop while idle.

Search is case-insensitive and all whitespace-separated terms must match. History search covers text, RTF fallback, and file paths. Pin search additionally covers the pin label and category name; image search uses its label and category. Results preserve history recency or explicit pin order.

The popup is a picker: a focused search box over cards in `Pinned` and `History` sections, with the first card selected and the settings behind one button. It draws only on input, clipboard changes and hotkeys. Ctrl+P pins or edits the selected item and Del removes it (a pin asks first). The first nine visible pins receive **1..9** shortcuts when the results list has focus; pressing one pastes that pin immediately without changing its order. Search keeps normal numeric input while it has focus. Arrow keys move selection, Enter pastes the selected item, Escape goes back and then closes, and editable pin controls provide label/content/category/reorder operations. Closing the popup stops clipboard listening and hidden rendering.

### Popup theme model

The popup reads `design_tokens::EMBEDDED_JSON` through the shared `design-tokens` path dependency. The old PR #18 snapshot and its provenance file are removed, so theme updates have one canonical source and no theme data is downloaded at runtime. The shared crate currently has no licence metadata; Clipboard's licence validator is blocked until the owner resolves that separately, and no terms are inferred here.

`theme.rs` resolves canonical aliases and maps light, dark, and high-contrast colors, spacing, radii, and typography sizes into actual `egui::Style` values. The default is System with a light fallback; manual System/Light/Dark/High contrast overrides are session-local. Canonical font stacks are retained as data, but no font files are supplied, so egui proportional/monospace families are used at the exact token sizes.

The initial window is 480×640 logical pixels with a 440×360 minimum, fitted to 90% of primary work-area width and 85% of height using egui's creation-time native DPI scale. There is no additional font multiplier. Tests exercise 100%, 150%, and 200% scaling. Focus rings are 2 logical pixels, or 3 for high contrast. Active and selected controls use raised surfaces, with accent-colored selection text, so keyboard focus remains visible instead of drawing a same-colored ring over a filled selection. Tests calculate WCAG ratios for every canonical pair and every popup-used text, selection, and focus pair, including active and selected backgrounds.

Windows `SPI_GETANIMATION` and `SPI_GETCLIENTAREAANIMATION` are polled. If either reports disabled animations, all egui animation and scroll durations are zero and loading spinners are disabled. This changes rendering only; it does not alter clipboard capture or persist any setting.

### Notepad vault export

`send-to-notepad <history-id>` writes a new Markdown note to `%USERPROFILE%\Documents\LyfeOS Notes\Inbox` by default or to an absolute local folder chosen with `--folder`. Filenames contain the current UTC date, history ID, and a bounded safe slug. Creation uses `create_new`; collisions receive numeric suffixes and existing files are never overwritten. Unix notes use mode `0600`, while Windows inherits the per-user ACL.

The export re-checks the current policy before creating the destination folder. Excluded source apps and sensitive-looking content are skipped, including legacy entries captured before a source became excluded. Text is preserved as Markdown, rich text uses its documented plain-text fallback, and file lists become fenced JSON metadata without opening the files. Images export as PNG files in the sibling vault `Attachments/` folder and insert a relative `../Attachments/…` link; image export requires an `Inbox` destination so the vault location is unambiguous. Relative, UNC, device, and URL folder paths are rejected. Notepad export is local only and does not launch Notepad or any other process.

## Storage and import/export formats

History remains format 1 so existing draft data can be read. The pin store and pin exchange bundle are format 1. Encrypted files use a versioned marker, a 16-byte random salt, a 24-byte random XChaCha20 nonce, and authenticated ciphertext. Keys use Argon2id version 1.3, 19 MiB memory, two iterations, one lane, and 32-byte output. History, pins, and export bundles use different associated-data labels to prevent substituting one file type for another.

Pin import/export is always a local file chosen by the user. Export never includes history. Import is atomic and non-destructive by default. No import or export path permits URLs or network locations.

## Dependency and license policy

The core uses permissively licensed Rust crates for serialization, Base64, filtering, encryption, random values, zeroization, atomic files, and cross-platform `egui` style mapping tests. `crates/clipboard-config` is the single owner of `HistoryConfig` and app-name normalization; the app and Settings share it, and the app retains compatibility re-exports. Windows-only `eframe`, listener, and hotkey dependencies are isolated from Linux core tests; the existing `image` dependency also encodes PNG attachments in Linux tests. UI dependencies are `egui`/`eframe` (MIT OR Apache-2.0), `global-hotkey` (Apache-2.0 OR MIT), and `image` (MIT OR Apache-2.0); exact locked versions and every transitive dependency are recorded in `apps/clipboard/DEPENDENCIES.md`.

A repeatable license check reads Cargo metadata for the complete supported-target graphs (Windows MSVC and Linux), records each built package's declared license in `apps/clipboard/DEPENDENCIES.md`, and fails on GPL, LGPL, AGPL, SSPL, missing licenses, lockfile changes, or a stale report. Cargo can retain unused packages for other targets in the lockfile; those are not part of either supported build graph. No upstream application source is imported.

## Verification and rollout

Linux tests cover all content variants, validation boundaries, sensitive capture/pin policy, pin edit/reorder/category behavior, survival after history clear/retention, search, numbered shortcut mapping, atomic merge import/export, encryption/tamper handling, and fake clipboard/listener traits. Shared-config tests prove type identity and unchanged defaults/normalization. Notepad tests cover UTC dates, safe names, Markdown representations, repeat-send collisions, excluded legacy sources and images, sensitive skips, invalid inputs, PNG pixel round trips, relative attachment links, and image collision preservation. Theme tests inspect actual `egui::Style` values against the canonical JSON, calculate all declared and popup-used WCAG contrast pairs, and cover theme override resolution, reduced motion, focus over active/selected controls, and 100/150/200% DPI behavior. Windows targets compile the actual listener, global hotkey, clipboard formats, system display/animation queries, Notepad export, and popup for `x86_64-pc-windows-msvc`.

Physical Windows validation must cover hotkey conflicts, foreground-only capture, hidden listener shutdown, screen readers, DPI/contrast, RTF/DIB/HDROP interoperability, one-key paste, Notepad folder/collision/ACL behavior, and the absence of clipboard reads while hidden. **Nothing ran on Windows in the agent sandbox.** No performance or compatibility claim is made without measurements. Rollback removes `apps/clipboard` and `docs/clipboard`; user rollback deletes the two local stores and any explicit export files. No installer or OS setting is changed.
