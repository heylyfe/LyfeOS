# Clipboard design

## Privacy model

Clipboard is a local-only Windows 11 application. It has no network client, telemetry, account, updater, crash reporter, cloud sync, or hidden data collection. The application never reads the contents of files in a copied file list and rejects UNC/device paths so that paste and import operations do not initiate network access.

The default hotkey is **Ctrl+Alt+V**. A host process may wait for that hotkey while the popup is hidden, but it does not read the clipboard while hidden. The clipboard listener starts only when the popup is visible and stops when it closes. Opening the popup captures the current clipboard once; subsequent changes are captured only while it remains visible. Rendering is suspended while hidden. There is no autostart, tray capture, startup registration, or resident clipboard history service by default.

History and pins have separate stores:

- `%LOCALAPPDATA%\Clipboard\history.json` contains ordinary history and capture policy.
- `%LOCALAPPDATA%\Clipboard\pins.json` contains categories and pins.
- `CLIPBOARD_HISTORY_FILE` and `CLIPBOARD_PINS_FILE` can override those paths for portable/local use and tests.

Clearing history deletes only the history store and does not require access to the pin store. Retention applies only to history. Pins are never automatically captured, expired, or evicted by history policy. Pin-specific safety limits reject new pins rather than deleting existing pins.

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

The popup has `Pinned` and `History` sections. The first nine visible pins receive **1..9** shortcuts when the results list has focus; pressing one pastes that pin immediately without changing its order. Search keeps normal numeric input while it has focus. Arrow keys move selection, Enter pastes the selected item, Escape closes, and editable pin controls provide label/content/category/reorder operations. Closing the popup stops clipboard listening and hidden rendering.

## Storage and import/export formats

History remains format 1 so existing draft data can be read. The pin store and pin exchange bundle are format 1. Encrypted files use a versioned marker, a 16-byte random salt, a 24-byte random XChaCha20 nonce, and authenticated ciphertext. Keys use Argon2id version 1.3, 19 MiB memory, two iterations, one lane, and 32-byte output. History, pins, and export bundles use different associated-data labels to prevent substituting one file type for another.

Pin import/export is always a local file chosen by the user. Export never includes history. Import is atomic and non-destructive by default. No import or export path permits URLs or network locations.

## Dependency and license policy

The core uses permissively licensed Rust crates for serialization, Base64, filtering, encryption, random values, zeroization, and atomic files. Windows-only UI/listener dependencies are isolated from Linux core tests. Proposed UI dependencies are `egui`/`eframe` (MIT OR Apache-2.0), `global-hotkey` (Apache-2.0 OR MIT), and `image` (MIT OR Apache-2.0); exact locked versions and every transitive dependency must be recorded in `apps/clipboard/DEPENDENCIES.md` before delivery.

A repeatable license check reads Cargo metadata for the complete supported-target graphs (Windows MSVC and Linux), records each built package's declared license in `apps/clipboard/DEPENDENCIES.md`, and fails on GPL, LGPL, AGPL, SSPL, missing licenses, lockfile changes, or a stale report. Cargo can retain unused packages for other targets in the lockfile; those are not part of either supported build graph. No upstream application source is imported.

## Verification and rollout

Linux tests cover all content variants, validation boundaries, sensitive capture/pin policy, pin edit/reorder/category behavior, survival after history clear/retention, search, numbered shortcut mapping, atomic merge import/export, encryption/tamper handling, and fake clipboard/listener traits. Windows targets compile the actual listener, global hotkey, clipboard formats, and popup for `x86_64-pc-windows-msvc`.

Physical Windows validation must cover hotkey conflicts, foreground-only capture, hidden listener shutdown, screen readers, DPI/contrast, RTF/DIB/HDROP interoperability, one-key paste, and the absence of clipboard reads while hidden. No performance or compatibility claim is made without measurements. Rollback removes `apps/clipboard` and `docs/clipboard`; user rollback deletes the two local stores and any explicit export files. No installer or OS setting is changed.
