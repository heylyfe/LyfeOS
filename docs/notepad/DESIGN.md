# Notepad design

Status: headless core complete and tested on Linux; thin Win32 shell
compile-checked only. **Nothing ran on Windows.** No Windows behavior or
performance is claimed. See `OWNER-TEST.md` for physical validation.

## 1. Framework decision

The shared UI framework evaluation (PR #24,
`docs/design/UI-FRAMEWORK-EVALUATION.md`) ends with **"no framework is
selected"** — WinUI 3, WPF and egui are benchmark-first candidates, Slint is
license-conditional, iced is deferred on accessibility. Per the task rule for
this case, Notepad keeps **all logic in a headless core crate** (`apps/notepad`)
with a tested API, and adds only a **thin front-end behind the
`frontend::Frontend` trait**:

- `HeadlessFrontend` — scripted command driver (CLI `--demo`, tests).
- `windows::Win32Frontend` — hand-written FFI (same convention as
  `apps/explorer`; only the board uses `windows-sys`). It opens files from the command line and
  drag-and-drop, restores the session, lets you type in the active tab, shows encoding/line-ending/wrap/zoom status,
  saves atomically on Ctrl+S (Ctrl+Shift+S chooses a name), cycles tabs on Ctrl+Tab, and advances the
  background scan on a 400 ms timer, which stops when nobody touches the window and
  nothing waits to be scanned or kept. Ctrl+, opens the four-tab settings dialog;
  Ctrl+R, Ctrl+O and Ctrl+Shift+P drive the tested recent-file and palette
  core. **Typing** uses Windows' own Edit control, so IME,
  Narrator and selection behave as in any Windows app, but the core still owns
  the text. After a half-second pause, and before any command, the window
  compares the control with the core text and applies the difference as one
  core edit (`text_view.rs`, tested on Linux). Undo, autosave, encodings and
  each line's original ending therefore stay in the core. Ctrl+Z/Ctrl+Y use
  the core's undo tree. Files that are still loading, over 2 million
  characters, or contain a NUL character stay read-only with a note in the
  status bar. Closing never asks to save: unsaved tabs come back at the next
  start. Saving a file another program changed asks first. The control is
  single-colour.

Design language follows `AGENTS.md` and the design tokens: solid surfaces
(paper/cobalt/sky/lilac/ink), no glass, no blur, no perpetual animation,
original assets only (this PR adds no image assets at all), 80/15/5
functional/artistic/whimsical. Colors come from `crates/design-tokens`
(`Theme::dark/light/high-contrast`); syntax colors from
`themes.<name>.syntax` via `crates/syntax-highlight`.

## 2. Editor core decisions and defaults

| Area | Decision | Default / limit |
|---|---|---|
| Buffer | Piece table over a lazy chunked source; document positions are `char` indices | chunk = 64 KiB bytes; decoded-chunk LRU = 64 chunks (~16 MB worst case) |
| Large files | Files > threshold open lazily (detection head + first chunk); smaller files are read whole at open; a lazy file becomes an in-memory one when it is saved | threshold 8 MiB; idle `scan_step` = 4 chunks |
| Encodings | UTF-8 ±BOM, UTF-16 LE/BE ±BOM (NUL-heuristic when BOM-less), Windows-1252 fallback (clean-room WHATWG-style table) | detection reads ≤ 64 KiB; strict decode (errors, never U+FFFD); save fails explicitly on unmappable chars |
| Line endings | Buffer keeps original bytes; Enter inserts the tab's dominant ending; mixed files show `mixed` | new/empty buffers: CRLF on Windows, LF elsewhere |
| Saves | temp file in same dir + `sync_all` + atomic replace (`MoveFileExW` REPLACE|WRITE_THROUGH on Windows, `rename(2)` elsewhere) | — |
| Autosave | after 8 edits or 5 s idle, whichever first | script autosave for file tabs (≤ 10 000 commands, else full text), full-text autosave for unnamed tabs and for files saved since they were opened, where a script would start from an older text |
| Session | `%APPDATA%\LyfeOS\Notepad\session.json` + `autosave/tab-<id>.txt`, all writes atomic | format version 1; script replay only onto byte-identical files (len + mtime), else the unsaved text opens in its own tab beside the file; a damaged session file is set aside and every autosave opens; one window at a time (`windows/single.rs`), because two would overwrite each other's tabs |
| Undo | tree with captured inverses; composites apply members in order and invert in reverse (provably walks back through the same states) | multi-cursor and replace-all = one step; replace-all stores only a prefix/suffix diff |
| Find | literal (escaped) and regex via the `regex` crate; char-offset results; zero-width matches skipped | case-insensitive default; replace-all = single undo step |
| Highlight | `syntax-highlight` by extension; plain text = single span, no lexing | per-visual-line highlighting (documented limitation: multi-line constructs highlight per line) |
| Wrap / zoom | greedy word wrap by char count (monospace assumption); zoom clamped | wrap width default 100; zoom 0.5–3.0, default 1.0 |
| Settings | four tabs through the shared Settings provider/store; the entire candidate is schema-validated before any write; wrap defaults apply to existing and new tabs | Font = Consolas 14 (8–72); wrap = off, 100 columns (20–500); theme = System; syntax = Match theme (match-theme/dark/light/high-contrast) |
| Settings persistence | shared per-user JSON, including the shared `appearance.theme`; System reads HKCU app-theme/high-contrast state without writing the registry | `%LOCALAPPDATA%\LyfeOS\Settings\config.json`; back up this shared file before owner tests |
| Recent files | absolute paths, MRU deduplication, bounded atomic JSON through `FsBackend`; relative command-line paths become absolute before recording; history failure warns without blocking opens | 20 entries at `%APPDATA%\LyfeOS\Notepad\recent.json`; Ctrl+R |
| Command palette | tested modes for Commands, Recent, VaultNotes, VaultSearch and Tasks; Flashcards opens its own process; executable outcomes stay in the core and the Win32 panel only renders/routes them | Ctrl+Shift+P commands; Ctrl+O quick switch; Ctrl+Shift+T tasks; Up/Down/Enter/Escape |
| Board | `board.rs` reads cards from plain text and returns the new text; `App::board_*` applies it as one undo step, saves when nothing else was unsaved, and first reads the file again if another program changed it (`follow_file`, which clears the undo steps because their places are gone). With unsaved typing and an outside change it refuses. A missing column heading is added in its place. Idea from Tern's board, no code copied (`lib/board`, https://github.com/stencil-hq/tern, commit `5469cf783ef37901c43b1e089309afcd369fa484`, MIT) | Ctrl+Shift+B; checked once a second while open; no order within a column and no deleting, both are done in the note |
| Data locations | `%APPDATA%\LyfeOS\Notepad` (XDG data home on Linux) for session/autosave/cache/recent; shared Settings path above; vault default `%USERPROFILE%\Documents\LyfeOS Notes` | user-level only; no HKLM, no registry writes, no default-app registration |

Performance targets from the task: cold start < 150 ms, keystroke < 16 ms,
100 MB file without freezing. **Measured on Linux x86_64, release, real disk
(temp dir), 115.8 MB file — not measured on Windows:**

| Measurement | Result | Target |
|---|---|---|
| Cold open (detect + first chunk + 1000 chars) | 5.2 ms (reads ~128 KiB = 0.1%) | < 150 ms |
| Keystroke (single-char insert, n=200) | avg 168 ns, p95 250 ns, max 1.0 µs | < 16 ms |
| Full scan of 115.8 M chars | 497 ms (background/idle work) | — |
| Find-next over 115.8 M chars | 121 ms | — |
| Atomic save of edited 115.8 MB | 1.4 s | — |
| Vault index rebuild, 500 notes | 135 ms | — |
| Vault full-text search (500 notes) | 105 ms (includes snippet reads) | — |
| Quick switcher | 222 µs | — |

Reproduce: `cargo run --release --bin notepad-bench -- --real`. With the
in-memory fake FS (default, no `--real`) cold open was 0.24 ms and keystroke
avg 167 ns — those are core-logic numbers, not disk numbers. Windows numbers
may differ (different allocator, disk stack, MSVC codegen); the owner test
measures them on the target PC.

## 3. Vault decisions and defaults

| Area | Decision | Default |
|---|---|---|
| Vault | plain folder of `.md` files the user picks; created on explicit open if missing | `%USERPROFILE%\Documents\LyfeOS Notes` |
| Index | JSON cache outside the vault, keyed by hash of the root path; delete → rebuild; corrupt/wrong-version → rebuild | `%APPDATA%\LyfeOS\Notepad\vault-cache\<hash>\index.json` |
| Note identity | vault-relative path with `/` separators; links resolve case-insensitively by file stem or extension-less path | hidden files/dirs (`.…`) not indexed |
| Wikilinks | `[[target]]`, `[[target\|alias]]`, `[[target#heading]]`, `![[embed]]`; parsing skips fenced code and inline code; links close on the same line | rename rewrites only the target base; alias and `#heading` preserved; no-op rewrites skipped |
| Rename safety | preview lists every link edit; apply re-derives the full edit map from disk and aborts on any mismatch (Conflict, nothing written); receipt undoes file rename + link texts | paths validated: relative, no `..`, Markdown extension, target must not exist |
| Tags | `#tag` inline (outside code) + front-matter `tags` (inline `[a, b]` or block list) | tag chars: alphanumeric, `-`, `_`, `/` |
| Front-matter | YAML subset: `key: value`, inline lists, block lists, quoted scalars; unknown YAML kept raw, never rewrites the file | properties exposed as string map |
| Daily note | `Daily/YYYY-MM-DD.md`; from `Templates/Daily.md` when present (`{{date}}`, `{{yesterday}}`, `{{tomorrow}}`, `{{time}}` UTC), else `# <date>` skeleton; existing file opened, never overwritten | dates are UTC (documented; local-time daily notes are a follow-up) |
| Templates / attachments | `Templates/*.md`; attachments copied into `Attachments/` on explicit attach, `-2`, `-3`… on collision, source never modified | embed link `![[name]]` returned |
| Full-text search | inverted index, lowercased alphanumeric terms, AND semantics, ranked by hit count; ≤ 64 positions per term per note; incremental on write, rebuildable | snippets ~60 chars around first hit |
| Quick switcher | subsequence fuzzy with consecutive/boundary bonuses, title weighted over path; `QuickPick::is_inbox` marks PR #86's `Inbox/` results; CLI quick refreshes Inbox first | Ctrl+O remains a front-end binding; core exposes `quick_switch` and `refresh_inbox` |
| Graph | nodes = notes, links = resolved outgoing wikilinks (embeds excluded, self-links excluded, deduped); deterministic circular layout with bounds and pointer hit-testing over the same model | Ctrl+G opens the default vault if needed and shows the Win32 graph; click opens through `App::open_vault_note`; Escape closes; `graph_list` remains available |
| Clipboard images | PNG bytes with validated signature/IHDR dimensions, or uncompressed 24/32-bit BI_RGB DIB converted to BMP | ≤16 MiB, ≤4096 per axis, ≤1,048,576 pixels; unique `Attachments/clipboard.png` or `.bmp`; relative Markdown link inserted at the caret; active file must be inside the open vault |
| Watcher | `poll_external_changes` compares disk vs index (len + mtime, then content hash); Added/Deleted update the index (cache only); Modified is reported | with local unsaved edits → `conflict_copy` writes `name (conflict <UTC stamp>).md` (unique suffix on repeat) and accepts the external version; original never overwritten |
| Markdown preview | line-based block parser: front-matter, headings, paragraphs, lists, tasks, fenced code (highlighted per theme), tables, thematic breaks; inline: code, bold, italic, wikilinks, tags | documented subset, not CommonMark |
| Hooks | `hooks::NoteAssistant` (search + append via the vault's atomic write path) and `hooks::VaultIndexConsumer` (index entries) | no dependency on JARVIS/Search code; those apps are untouched |
| Note encoding | vault notes are UTF-8 (Obsidian convention); non-UTF-8 notes fail explicitly on index/read | — |

## 4. Safety model

- **Never silent.** Encoding/line-ending changes need an explicit API call;
  unmappable characters fail the save; decode errors are errors; corrupt
  session/index files are errors or rebuilds, never silent data loss.
- **Never clobber.** Existing-file saves use atomic replacement; rename verifies
  the world still matches its preview; external edits produce conflict copies;
  image attachments use filesystem create-new writes; `create_note` refuses
  to overwrite; `write_note` refuses missing files; renames refuse existing targets; path
  validation blocks vault escapes (`..`, absolute, drive paths).
- **Reversible.** Notepad state lives in its data dir and the vault folder;
  deleting `%APPDATA%\LyfeOS\Notepad` removes session, autosave, cache and
  recent history. Settings are in the shared
  `%LOCALAPPDATA%\LyfeOS\Settings\config.json`, including `appearance.theme`,
  so owner rollback restores a backup instead of deleting other apps' values.
  No registry writes, services, autostart or default-app changes.
- **Failure injection tested.** `fake::FakeFs` schedules torn atomic writes,
  failed renames/reads and out-of-band external edits; tests prove originals
  survive failures and crash recovery restores unsaved work.

## 5. Testing evidence (Linux x86_64, Rust 1.100.1)

- `cargo fmt -- --check` — clean for the Notepad package. (`--all` also checks
  the unrelated `design-tokens` path crate, whose pre-existing formatting is
  outside this PR.)
- `cargo clippy --locked --all-targets -- -D warnings` — clean (Linux).
- `cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings` — clean (**cross-check from Linux; compile only**).
- `cargo check --locked --all-targets --target x86_64-pc-windows-msvc` — clean (**cross-check; not a Windows build**).
- `cargo test --locked --all-targets` — **175 tests, 0 failures**, including
  property tests (random edit sequences vs a reference model; random
  undo/redo vs a linear history model; encoding round trips over random bytes
  and random Unicode text; streaming decoder at every split point) and
  fake-FS failure-injection tests (torn writes, crash recovery, external
  conflicts).

Test files: `tests/buffer.rs` (15), `tests/encoding.rs` (20), `tests/undo.rs`
(10), `tests/find.rs` (15), `tests/save.rs` (12), `tests/editor.rs` (15),
`tests/wikilink.rs` (14), `tests/vault_index.rs` (19), `tests/conflicts.rs`
(8), `tests/markdown.rs` (11), `tests/hooks.rs` (4), `tests/cli.rs` (7),
`tests/graph_view.rs` (6), `tests/clipboard_image.rs` (6), `tests/inbox.rs` (2),
`tests/settings.rs` (4), `tests/recent.rs` (4), `tests/palette.rs` (3). The new
tests cover defaults/schema agreement, validated persistence, wrap application,
MRU/cap/corruption/relative paths, fuzzy filtering, original recent indices,
and editor/vault command execution. Clipboard's full Linux suite also passes
**57 tests**, including PR #86 image
export, PNG pixel round trips, attachment collisions, and excluded images.

## 6. Known limitations (honest list)

- The Win32 shell, settings dialog, palette panel and graph window are
  **compile-checked only**; no window was shown, no keystroke or mouse click
  was sent, no clipboard was read, and no Narrator/DPI/IME pass was run. It is
  a viewer + status + save shell, not the final editor UI (framework pick
  pending). **Nothing ran on Windows.**
- The basic Win32 Edit control renders one colour, not the core's coloured
  spans, and wraps at the window edge rather than the configured character
  column. Syntax settings change its text/background and drive three token
  previews in the settings tab; exact column wrapping and full per-span
  rendering wait for the UI framework pick. Tab navigation, Narrator
  announcements and actual system theme transitions need physical Windows
  validation.
- Graph layout is deterministic and circular, not a force-directed simulation.
  Quick switching and full-text search are implemented as palette modes over
  the tested core API, including Inbox results.
- Clipboard PNG validation checks the signature, IHDR and dimensions, not every
  chunk/CRC. Only uncompressed 24/32-bit BI_RGB DIB is converted; bitmap-only,
  paletted/compressed DIB and other formats fail explicitly. Physical clipboard
  interoperability and Markdown renderer BMP support need owner validation.
- All performance numbers are Linux; Windows numbers are unmeasured.
- Highlighting is per visual line; multi-line comments/strings highlight per
  line.
- Word wrap assumes monospace char-count widths.
- Front-matter is a YAML subset; full YAML is not parsed.
- Daily notes and conflict stamps use UTC.
- Full-text search is exact-term (no stemming); CJK text tokenizes per
  character run.
- Find/replace-all and save scan the whole document (one sequential pass with
  bounded memory); very large files take the measured time above.
- Vault watcher is poll-based (called by the front-end/CLI), not an
  OS-notification watcher.
- Script autosave caps at 10 000 commands, then switches to full-text
  autosave.
