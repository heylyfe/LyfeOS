# Clipboard

Standalone local clipboard history and pinned collections for Windows 11. The Rust core and storage run in Linux tests; the Windows build adds clipboard formats, a foreground-only listener, and an `egui` popup. There is no telemetry, account, updater, cloud sync, network client, or hidden clipboard collection.

**Windows verification status: nothing ran on Windows.** The agent ran tests on Linux only. Follow the [owner PC steps](../../docs/OWNER-PC-CLIPBOARD-NOTEPAD.md) for manual Windows validation.

The privacy and pin models are specified in [docs/clipboard/DESIGN.md](../../docs/clipboard/DESIGN.md). `HistoryConfig` has one owner, [`crates/clipboard-config`](../../crates/clipboard-config/README.md), shared with Settings; this crate re-exports it for compatibility. Every dependency in the supported Windows/Linux graphs and its declared license is recorded in [DEPENDENCIES.md](DEPENDENCIES.md); the license check rejects GPL/LGPL/AGPL/SSPL and missing declarations. The new shared `design-tokens` path crate currently has no licence metadata, so that check is blocked and the generated report has not been regenerated. No licence is inferred for the shared crate.

## Privacy and capture defaults

- Popup hotkey: **Ctrl+Alt+V**. Change it in Settings, **Shortcuts**.
- `popup`, or the Start menu shortcut, opens the popup at once. Closing it hides it, and the hotkey brings it back. It does not read the clipboard while hidden.
- Opening the popup starts the clipboard listener and captures the current item once. Changes are captured only while the popup remains visible.
- Escape, Hide, or the window close button stops the listener and hidden rendering. Exit terminates the hotkey host.
- There is no autostart, tray capture, startup registration, or resident history service.
- CLI `capture` is always explicit and on demand.
- [Helper](../helper/README.md) can record while the popup is closed, but only after you tick **Save everything I copy** there and confirm. It is off by default. It runs `capture --background` once per copy, with the same rules and limits as the popup. Exit code 3 means the history is encrypted and was not touched.
- `popup --show` opens at once and exits when closed. Clipboard does the same when Helper owns Ctrl+Alt+V.
- `ExcludeClipboardContentFromMonitorProcessing`, and a zero in `CanIncludeInClipboardHistory`, are honored before clipboard content is read. Default password-manager process exclusions and content heuristics run before history persistence.

History and pins use separate files, so history clearing and retention cannot delete pins:

- History: `%LOCALAPPDATA%\Clipboard\history.json`
- Pins: `%LOCALAPPDATA%\Clipboard\pins.json`
- Overrides: `--file`, `--pins-file`, `CLIPBOARD_HISTORY_FILE`, and `CLIPBOARD_PINS_FILE`
- A custom `--file` without `--pins-file` uses a sibling `pins.json`.

## Content and retention defaults

| Content / store | Default limit |
|---|---|
| History | 100 entries, 30 days, 32 MiB in total |
| Text | 64 KiB UTF-8 |
| Rich text | 1 MiB RTF plus 64 KiB plain-text fallback |
| Image | Kept as PNG, 8 MiB each (a setting); 8,192 per axis, 16,777,216 pixels |
| File list | 1–1,024 absolute local paths, 64 KiB total |
| Pins | 500 pins, 50 user categories, 32 MiB total; new items are rejected at the limit, never auto-evicted |

History keeps exact duplicates once, as the newest item, and evicts oldest entries first. Age/count/total-byte retention is applied on capture and whenever the CLI or popup loads history. File lists store path metadata only: the app never opens the files and rejects relative, UNC, device, and URL paths.

Encryption is optional and off by default. History and pins use independent salts/nonces and different authentication labels. Passphrases contain 12–1024 characters, are prompted interactively, and are not stored. History decryption also accepts the earlier draft's legacy encryption label.

## Popup

Run `clipboard popup` on Windows. The popup is a picker: the search box has the focus, and under it are cards in **Pinned** and **History** sections, each with a preview (text, picture thumbnail or file names), a type icon and its age. The selected or hovered card shows **Paste**, **Queue**, **Pin** or **Edit**, **Change** and **Delete**. The settings button holds the theme, **Collect what I copy**, **Paste as plain text**, **Change text**, **Pin what is on the clipboard**, categories, **Clear history**, **Hide** and **Exit**.

| Key | Does |
|---|---|
| Up / Down | Choose a card (the first is chosen when the popup opens) |
| Enter / Shift+Enter | Paste / paste as plain text |
| Ctrl+P | Pin the chosen item, or edit the pin |
| Del | Remove it from history at once; a pin asks first. With words in the search box it edits them |
| Tab | Move from the search box to the cards, where **1–9** pastes a pin and **P** pins |
| Ctrl+, | Settings |
| Esc | Back, then close |

- The theme defaults to **System**, with light as the fallback when the OS preference is unavailable. System/Light/Dark/High contrast can be selected manually for the current session; the override is not persisted.
- Colors, spacing, radii, and font sizes come from [`design_tokens::EMBEDDED_JSON`](../../crates/design-tokens/src/lib.rs) through the shared `design-tokens` path dependency. The old duplicate JSON snapshot and its provenance file are removed. The JSON is embedded at compile time and never downloaded. It names font stacks but supplies no font files, so egui's proportional and monospace families are used at the exact token sizes.
- Windows animation settings are polled while the app runs. If either animation flag is disabled, egui animation and scroll durations are zero and loading spinners are disabled.
- The initial 480×640 logical-pixel window and 440×360 minimum are fitted to 90% of primary work-area width and 85% of height using egui's creation-time scale. Native DPI scaling is retained without a second font multiplier; tests cover 100%, 150%, and 200%.
- Focus rings are 2 logical pixels, or 3 in high contrast. Active and selected controls use raised surfaces so the ring remains visible; Linux tests check the actual egui colors and WCAG ratios for text, selection, and focus pairs.
- Type in the search field to filter. All whitespace-separated terms must match, case-insensitively.
- Pin search covers label, category, and textual content. Image search uses label and category.
- Click a card or use the arrow keys to select it; Enter or a double click pastes it.
- **Paste as plain text** drops fonts, colours and links for every paste while it is ticked; Shift+Enter does it once. Files become their paths. Images stay images.
- **Paste in order**: tick **Collect what I copy** and copy several things, or press **Queue** on cards. Then click where the text should go and press **Ctrl+Alt+B** once per item. The popup can be hidden meanwhile. The hotkey is taken only while something is queued, and the queue lives in memory only. Content that history refuses, such as passwords, is not collected.
- **Change** on a card, or **Change text** in settings, makes a changed copy of that text (in settings: of the chosen card, or of the text on the clipboard when none was chosen): links without tracking parts, one line, tidy spaces, upper or lower case, sorted lines, no repeated lines, or tidy JSON. The changed text becomes the current clipboard and a new history entry; the original stays. The idea comes from Boop (MIT); no code from it is used.
- **Paste** (also Enter and 1–9) hides the popup and presses Ctrl+V in the window you used before. Windows ignores that for apps that run as administrator; the item is on the clipboard either way, so press Ctrl+V there.
- **Pin what is on the clipboard** assesses the current clipboard directly, including sensitive-content warnings that automatic history capture would block.
- Editing rich text and saving changed text replaces it with plain text. Images and file lists retain their original content when only metadata is edited.
- Picture cards show a thumbnail and the size. Thumbnails live in memory only while the popup is open; there is no OCR.
- The popup draws only on input, on a clipboard change and on a hotkey. Nothing repaints on a timer and the caret does not blink.
- Text is drawn with Yu Gothic UI from Windows (memory-mapped, not bundled), so Japanese text is readable.
- `cargo test` draws the popup without a window. Set `CLIPBOARD_PICTURES` to a folder to keep the pictures.

## CLI

```sh
cargo run -- capture
cargo run -- capture --stdin --app editor < input.txt
cargo run -- list --query needle
cargo run -- show 1
cargo run -- copy 1
cargo run -- send-to-notepad 1
cargo run -- send-to-notepad 1 --folder "D:\Notes\Inbox" --title "Useful note"
cargo run -- clear
cargo run -- clear-all

cargo run -- pin 1 --label Email --category Emails
cargo run -- pin-current --label "Current item" --category General
cargo run -- pins --query email
cargo run -- edit-pin 1 --label Updated --text "new text"
cargo run -- move-pin 1 --category General --position 0
cargo run -- paste-pin 1
cargo run -- delete-pin 1

cargo run -- category-add Addresses
cargo run -- category-rename 2 Contacts
cargo run -- category-move 2 1
cargo run -- category-delete 2

cargo run -- pins-export ./pins-export.json
cargo run -- pins-export ./pins-export.json --encrypt
cargo run -- pins-import ./pins-export.json
cargo run -- popup
```

`pin-current` and `pin` return a clear warning for token-like or credential-like content. `--allow-sensitive` is the explicit override. Excluded applications and password-manager formats remain hard blocks. Import applies the same policy and is atomic; `--allow-sensitive` acknowledges heuristic warnings for the whole import.

Export contains pins and categories only, never history or policy. Plaintext export prints a warning. Import merges without overwriting existing pins, matches category names case-insensitively, and assigns new local pin IDs. URLs, UNC paths, and device paths are rejected for exchange files.

Other commands include `exclude-app`, `allow-app`, `exclusions`, and `encrypt`. `clear` and `clear-all` delete all history entries without requiring the pin passphrase; pins and categories are preserved. `copy` and `paste-pin` write only the explicitly selected content.

## Send to Notepad vault

`send-to-notepad <history-id>` saves the selected history item as a new Markdown note. `notepad-vault` and `send-to-notepad-vault` are aliases. Use `--folder <absolute-local-path>` to choose the destination and `--title <text>` to override the default content-derived title.

- The default folder is `%USERPROFILE%\Documents\LyfeOS Notes\Inbox`. Use `--folder` when Documents is redirected or stored elsewhere.
- Filenames use the current UTC date: `YYYY-MM-DD-clipboard-<id>-<slug>.md`. Repeat sends add `-2`, `-3`, and so on. Files are opened with `create_new`, so an existing file is never overwritten.
- Notes contain YAML-style frontmatter with the title, export date, history ID, capture timestamp, optional source app, and content kind. Text is preserved as Markdown; rich text uses its plain-text fallback and says that RTF formatting is not preserved; file lists are fenced JSON metadata and are never opened.
- Images export as uniquely named PNG files in the sibling vault `Attachments/` folder, with a `../Attachments/…` Markdown link in the note. Image export requires the destination folder to be named `Inbox` (the default); other custom folders remain valid for text, rich text, and file lists. Existing images and notes are never overwritten.
- Excluded source apps and sensitive-looking content are skipped before the destination folder is created. This re-check also protects legacy history whose policy has since changed. There is no sensitive-export override.
- Folder arguments must be absolute local paths; relative, UNC, device, and URL paths are rejected. Unix notes and images use mode `0600`; Windows files inherit the per-user ACL.

See the [owner PC runbook](../../docs/OWNER-PC-CLIPBOARD-NOTEPAD.md) for manual Windows checks. **Nothing ran on Windows in the agent sandbox.**

## Build and verify

```sh
cd apps/clipboard
cargo fmt -- --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked
python3 tools/check_licenses.py
cargo check --locked --all-targets --target x86_64-pc-windows-msvc
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

Current licence-check result: **blocked** with `prohibited or missing license: ('design-tokens', '0.1.0', None)`. The shared crate's licence must be resolved by the owner before `DEPENDENCIES.md` can be regenerated; it was not hand-edited.

Use `python3 tools/check_licenses.py --write` only when intentional dependency changes require regenerating the license report. The crate declares Rust 1.85; current verification used Rust 1.100.1. Latest Linux run: **57 tests passed**, fmt and Clippy clean. **Nothing ran on Windows.**

## Storage and security limits

Writes use same-directory temporary files, `sync_all`, and atomic replacement. Unix files use mode `0600`; Windows files inherit the per-user ACL. Encrypted files use Argon2id (19 MiB, two iterations, one lane) and XChaCha20-Poly1305 with random salts/nonces. History, pins, and exchange bundles use different associated-data labels.

- Sensitive detection is best-effort and can have false positives or false negatives. RTF scanning covers plain fallback and raw RTF, not every possible encoding.
- Images are not OCR-scanned; the pin dialog warns about visible text in images.
- Per-app identity can be unavailable for protected processes. The owner opt-out format and content heuristics still apply.
- Windows reads HDROP, RTF, PNG, packed 24/32-bit DIB (BI_RGB, or BI_BITFIELDS with the usual masks), and Unicode text. Bitmap-only `CF_BITMAP` without DIB/PNG is rejected. Image paste writes packed 32-bit DIB. Physical interoperability testing is still required.
- Clearing and zeroization do not guarantee erasure from SSDs, memory, swap, crash dumps, backups, the system clipboard, or other processes. Power loss can leave a temporary file.
- The popup and listener are compile-checked, not run on physical Windows hardware in this environment. Hotkey conflicts, accessibility, DPI, hidden-read behavior, and format interoperability remain validation items.

See [SPEC.md](SPEC.md) for architecture, verification, performance budgets, risks, and rollback.
