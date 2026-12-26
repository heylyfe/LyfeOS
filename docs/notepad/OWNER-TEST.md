# Notepad owner test (Marie's Windows PC)

Purpose: physically validate on Windows 11 what CI and this repo cannot —
the Win32 shell actually running, crash recovery, encoding round trips,
vault link rename, and external-edit conflicts. Everything is user-level and
reversible. **Nothing ran on Windows. Do these on Marie's PC, not in a VM.**

Preparation (once, from the PR branch):

```powershell
cd LyfeOS\apps\notepad
cargo build --release --locked
# the binary is at ..\..\target\release\notepad.exe (or apps\notepad\target\release\notepad.exe)
cargo test --release --locked        # optional: run the 175 tests on Windows too
cd ..\clipboard
cargo build --release --locked
cd ..\notepad
```

Set a shortcut for the tests below:

```powershell
$NP = (Resolve-Path ".\target\release\notepad.exe").Path
$CLIP = (Resolve-Path "..\clipboard\target\release\clipboard.exe").Path
$settings = "$env:LOCALAPPDATA\LyfeOS\Settings\config.json"
$settingsBackup = Join-Path $env:TEMP "LyfeOS-Settings-before-Notepad-test.json"
$settingsExisted = Test-Path $settings
if ($settingsExisted) { Copy-Item $settings $settingsBackup -Force }
```

Notepad session, autosave, vault cache and recent history live in
`$env:APPDATA\LyfeOS\Notepad`. To reset those between tests: close Notepad,
then `Remove-Item -Recurse -Force "$env:APPDATA\LyfeOS\Notepad"`.
Settings live separately in the **shared** `$settings` file and include
`appearance.theme`, which can affect other LyfeOS apps. Do not delete that
file; restore `$settingsBackup` during rollback. Nothing else on the system is
touched; there are no registry writes, default-app change or service.

---

## Test 1 — Huge file opens without freezing (target: cold start < 150 ms)

```powershell
# create a ~100 MB text file on the Desktop
$lines = 1..1200000 | ForEach-Object { "line $_ with some sample text to make the file big" }
[System.IO.File]::WriteAllLines("$env:USERPROFILE\Desktop\big.txt", $lines)
Measure-Command { & $NP --status "$env:USERPROFILE\Desktop\big.txt" }
& $NP "$env:USERPROFILE\Desktop\big.txt"
```

Expected:
- `--status` prints `UTF-8 | LF | ... chars` and returns in well under
  150 ms (Linux measured 5.2 ms for 115.8 MB; record the Windows number).
- The window opens quickly showing the first screen of text; the status bar
  shows `[scanning N/M]` and the count climbs on its own (400 ms timer).
- This file is over 2 million characters, so the status bar says it is
  read-only here. Scrolling and the status bar must stay responsive while the
  scan completes.

Record: cold-open ms, time until `scanning` disappears, RAM of the process
(Task Manager) while the 100 MB file is open. It should be far below the file
size (chunked loading, bounded cache).

## Test 2 — Crash recovery (unsaved tabs come back)

```powershell
& $NP --demo    # sanity: headless core demo, prints status lines
# 1. Open a file, type in the headless core via a scripted session is not
#    possible in the shell yet, so test recovery through the CLI + core:
& $NP --check   # must print "self-check OK"
```

Full interactive crash test (once the editing UI exists) — and the core-level
version today:

```powershell
# Core-level crash test (no UI needed): run the recovery test suite on Windows
cargo test --release --locked --test save
# must pass: crash_recovery_restores_unsaved_file_tab_via_script,
# crash_recovery_restores_unnamed_tab_via_full_text,
# restore_does_not_replay_script_onto_externally_changed_file
```

Manual UI version (when the editing UI lands): open `note.txt`, type unsaved
text, kill the process from Task Manager (End task — simulates a crash),
relaunch `notepad.exe`. Expected: the tab returns **marked modified** with
the unsaved text intact; the on-disk file is unchanged. Then: open the same
file, edit it in another program (e.g. Obsidian or another Notepad), kill
Notepad, relaunch. Expected: the file opens **clean** with a recovery warning
(shown in the status bar / stderr) — the external edit is never overwritten
by the recovery script.

## Test 3 — Encoding round trip (never silent)

```powershell
# UTF-16 LE with BOM + CRLF
$text = "line one`r`nline two`r`n"
[System.IO.File]::WriteAllText("$env:USERPROFILE\Desktop\u16.txt", $text, [System.Text.UnicodeEncoding]::new($false, $true))
& $NP --status "$env:USERPROFILE\Desktop\u16.txt"
# expect: UTF-16 LE (BOM) | CRLF

# Windows-1252 legacy byte (0xE9 = é, invalid UTF-8)
[System.IO.File]::WriteAllBytes("$env:USERPROFILE\Desktop\legacy.txt", [byte[]](0x63,0x61,0x66,0xE9))
& $NP --status "$env:USERPROFILE\Desktop\legacy.txt"
# expect: Windows-1252

# Round-trip through the core on Windows:
cargo test --release --locked --test save -- --nocapture
# save_preserves_encoding_bom_and_line_endings,
# save_preserves_mixed_line_endings_in_unedited_regions,
# unmappable_character_fails_save_explicitly must all pass
```

Expected: the status indicator matches the file's real encoding; after an
edit + save (via the core tests, or the UI's Ctrl+S once editing exists) the
file is still UTF-16 LE with BOM and CRLF — byte-compare before/after with
`certutil -hashfile` or a hex editor. A character that cannot be represented
(e.g. `→` in a Windows-1252 file) must produce an **error message**, not a
replaced character.

## Test 4 — Vault link rename (preview, apply, undo)

```powershell
$vault = "$env:USERPROFILE\Documents\LyfeOS Notes"
New-Item -ItemType Directory -Force $vault | Out-Null
Set-Content "$vault\Old.md" "# Old"
Set-Content "$vault\a.md" "see [[Old]] and [[Old|alias]]"

# preview only (no disk changes):
& $NP vault --root $vault rename Old.md New.md
# expect: "Move Old.md -> New.md", two link updates, "preview only"

# apply:
& $NP vault --root $vault rename Old.md New.md --apply
Get-Content "$vault\a.md"   # expect: see [[New]] and [[New|alias]]
Test-Path "$vault\New.md"   # expect: True

# backlinks and search still work:
& $NP vault --root $vault backlinks New.md
& $NP vault --root $vault search alias
```

Expected: the preview lists exactly the links that will change; after apply,
`a.md` contains the updated links and the note file is renamed; undo (via the
app API / future UI button) restores both. **Safety check:** while a preview
is open, edit `a.md` in another program, then apply — the rename must abort
with a conflict and leave both files untouched.

## Test 5 — External edit conflict (Obsidian-style)

```powershell
# simulate the app holding unsaved changes while another program edits:
cargo test --release --locked --test conflicts -- --nocapture
# external_modify_with_local_unsaved_edits_makes_conflict_copy,
# full_app_conflict_flow_with_editor_tab, repeated_conflicts_get_unique_names
# must all pass
```

Manual version (with the UI): open a vault note in Notepad, type unsaved
text; edit the same file in Obsidian and save; trigger the watcher poll (UI
refresh / CLI `vault search`). Expected: Notepad does **not** overwrite
Obsidian's file; a new file `name (conflict <timestamp>).md` appears next to
it containing the unsaved text; both are searchable. Repeat twice — the
second conflict copy gets a `-2` suffix; nothing is ever overwritten.

## Test 6 — Window shell smoke (the thin Win32 front-end)

```powershell
& $NP "$env:USERPROFILE\Desktop\big.txt"   # from Test 1
# drag a .txt file from Explorer onto the window: it opens as a new tab
# Ctrl+Tab cycles tabs; Ctrl+S saves the active tab (atomic)
# status bar shows: title | encoding | line endings | line, col | language | wrap | zoom | [modified]
# Ctrl+, / Ctrl+R / Ctrl+Shift+P / Ctrl+O are exercised in Tests 11–13 below
```

Expected: window appears with solid (non-transparent) surfaces, readable
text, status bar with the encoding indicator; drag-drop opens files; Ctrl+S
shows "Saved …" and the file's hash changes atomically (no half-written
file). Check Narrator reads the status bar, and the window at 125%/150% DPI
Scaling. **Record anything that looks wrong** — this shell has only been
compile-checked, never run on Windows before this test.

## Test 7 — Performance numbers on the target PC

```powershell
cargo run --release --locked --bin notepad-bench -- --real
```

Record the Windows numbers next to the Linux ones in
`docs/notepad/DESIGN.md` §2 (cold open, keystroke avg/p95, full scan, save,
vault rebuild/search). Targets: cold open < 150 ms, keystroke < 16 ms.

---

## Test 8 — Vault graph window and click-to-open

```powershell
$vault = "$env:USERPROFILE\Documents\LyfeOS Notes"
New-Item -ItemType Directory -Force $vault | Out-Null
Set-Content "$vault\Graph A.md" "# Graph A`n`n[[Graph B]]"
Set-Content "$vault\Graph B.md" "# Graph B"
& $NP "$vault\Graph A.md"
```

1. Press **Ctrl+G**. If no vault is open, this explicitly opens the default
   vault above and shows the graph window.
2. Confirm solid surfaces, visible nodes/edges, and labels. Resize the window;
   nodes must remain inside the client area.
3. Click **Graph B**. Expected: the main window opens `Graph B.md`.
4. Press **Escape** in the graph window. Expected: only the graph closes.

The layout and click path have Linux headless tests. **The actual window,
painting, DPI, keyboard routing and mouse hit-testing have not run on
Windows.**

## Test 9 — Paste an image into a vault note without overwriting

```powershell
Set-Content "$vault\ImageTarget.md" "before`nafter"
& $NP "$vault\ImageTarget.md"
```

1. Press **Ctrl+G**, then **Escape** to open the default vault explicitly and
   return to the note.
2. Copy a disposable image from Paint or Snipping Tool. In Notepad press
   **Ctrl+V**, then **Ctrl+S**.
3. Inspect:

```powershell
Get-ChildItem "$vault\Attachments"
Get-Content "$vault\ImageTarget.md"
```

Expected: `Attachments/clipboard.png` or `clipboard.bmp` appears and the note
contains a matching `![](Attachments/…)` link. Copy and paste the same image
again. Expected: `clipboard-2.png` or `clipboard-2.bmp` and a second link; the
first file's hash and first link remain unchanged. Try a file outside the
vault: expected: a clear error and no attachment.

Supported input is PNG or uncompressed 24/32-bit BI_RGB DIB. Bitmap-only,
compressed/paletted DIB and other formats may show an explicit unsupported
error. **No physical clipboard format or image paste ran on Windows.**

## Test 10 — PR #86 Inbox export, image attachments, and quick switching

Use a disposable history and the existing Clipboard command; do not use a
second export command:

```powershell
$history = Join-Path $env:TEMP "LyfeOSNotepadFollowup-history.json"
$pins = Join-Path $env:TEMP "LyfeOSNotepadFollowup-pins.json"
"owner inbox body" | & $CLIP --file $history --pins-file $pins capture --stdin --app editor
& $CLIP --file $history --pins-file $pins send-to-notepad 1 --folder "$vault\Inbox" --title "Owner Inbox"
& $NP vault --root $vault quick "Owner Inbox"
```

Expected: a UTC-dated `Inbox/*-clipboard-1-owner-inbox.md` note is created and
quick switching lists it with `[Inbox]`. Repeat the same `send-to-notepad`
command. Expected: a `-2` note and no change to the first file.

Copy a disposable image, capture it as history entry 2, and export it through
the same command:

```powershell
& $CLIP --file $history --pins-file $pins capture --app Paint
& $CLIP --file $history --pins-file $pins send-to-notepad 2 --folder "$vault\Inbox" --title "Owner Image"
Get-ChildItem "$vault\Attachments"
Get-ChildItem "$vault\Inbox" | Select-Object -Last 1 | Get-Content
```

Expected: a uniquely named PNG in the sibling `Attachments` folder and an
Inbox note containing `![](../Attachments/…)`. Image export to a folder not
named `Inbox` must fail clearly. Excluded sources must still be skipped before
folder creation.

Finally, edit the disposable Inbox note externally and refresh quick switching:

```powershell
$note = Get-ChildItem "$vault\Inbox\*-owner-inbox.md" | Select-Object -First 1
Set-Content $note "# Owner Inbox`n`nchanged externally"
& $NP vault --root $vault quick "Owner Inbox"
& $NP vault --root $vault search "changed externally"
```

Expected: the external edit is indexed and searchable and is not clobbered.
**Nothing in these Clipboard/Windows UI steps ran on Windows.**

---

## Test 11 — Tabbed settings and shared persistence

1. Run `& $NP "$env:USERPROFILE\Desktop\big.txt"` and press **Ctrl+,**.
   Expected: a Settings window with **Font**, **Wrap**, **Theme** and **Syntax
   colours** tabs. Defaults are Consolas 14, wrap off/100 columns, System and
   Match theme.
2. On Font choose `Cascadia Mono` and size `18`. On Wrap enable wrap and enter
   `42`. On Theme choose `Dark`. On Syntax colours choose `Light`; confirm the
   keyword/string/comment previews change to the light token colours. Click
   **OK**.
3. Expected: the editor font and solid colours change and the status bar says
   `wrap on`. Existing/new core tabs receive the 42-column default; the basic
   Win32 Edit control wraps at the window edge, not at an exact 42-column
   pixel width. It is also still single-colour; do not expect per-span syntax
   rendering yet.
4. Close and relaunch Notepad. Expected: the values persist and wrap defaults
   apply to restored and newly created core tabs. Inspect the shared file:

```powershell
Get-Content $settings | Select-String 'notepad\.|appearance\.theme'
```

5. Record `$before = (Get-FileHash $settings).Hash`. Press **Ctrl+,**, enter
   font size `7`, and click **OK**. Expected: a validation error and no write.
   Cancel, then compare `(Get-FileHash $settings).Hash` with `$before`.
6. Check keyboard tab navigation, Narrator names/values, 125%/150% DPI and a
   Windows light/dark theme change. **The dialog, theme registry read and all
   visual behavior are unverified until this physical test runs.**

## Test 12 — Open Recent and relative paths

```powershell
$recentA = "$env:USERPROFILE\Desktop\recent-a.txt"
$recentB = "$env:USERPROFILE\Desktop\recent-b.txt"
Set-Content $recentA "alpha"
Set-Content $recentB "beta"
& $NP $recentA
```

1. Drag `recent-b.txt` onto the window, then press **Ctrl+R**. Expected: the
   Open recent palette lists `recent-b.txt` before `recent-a.txt`.
2. Type `recent-b`, press **Enter**. Expected: `recent-b.txt` opens and moves to
   the front. Press **Ctrl+R** again and open `recent-a.txt`; it moves to the
   front. Up/Down changes the selection and **Escape** closes without opening.
3. Close Notepad. From the Desktop run `& $NP .\recent-a.txt`, then **Ctrl+R**.
   Expected: the entry is the absolute path, not a relative path that later
   breaks when the working directory changes.
4. Inspect `$env:APPDATA\LyfeOS\Notepad\recent.json`: version 1, absolute paths,
   no duplicates, at most 20 entries. Core tests cover the cap, MRU
   deduplication, corrupt JSON and atomic-write failure injection.

## Test 13 — Editor and vault command palette

1. Press **Ctrl+Shift+P**, type `wrap`, and press **Enter**. Expected: the
   active tab toggles wrap and the status bar changes. Repeat for `zoom in`
   and `zoom out`; the status percentage changes.
2. Open the palette and run **Settings…**, **Open recent…**, **New tab** and
   **Save active tab**. Settings opens Test 11's dialog; Open recent changes
   to recent mode; New tab creates an untitled tab; Save saves, or asks
   for a name when the tab has none. Type a few words, then run Undo and Redo;
   the words go and come back.
3. Run **Open default vault** and **Rebuild vault index**. Expected: the status
   bar shows the open/rebuild notice and no file outside the cache is changed.
   Run **Open today's daily note** and confirm `Daily/YYYY-MM-DD.md` opens
   without overwriting an existing note.
4. Press **Ctrl+O**. Expected: Vault quick switch opens directly and includes
   disposable `Inbox/` notes from Test 10. Type a title, use Up/Down and Enter;
   the note opens. Escape closes the palette.
   Then press **Ctrl+Shift+T**. Expected: every unticked `- [ ]` in the vault is
   listed with its note and line; Enter opens the note at that line.
5. Press **Ctrl+Shift+P**, run **Search vault full text…**, type a unique word
   from a disposable note, and press **Enter**. Expected: the matching note
   opens. Run **Show vault graph** (or Ctrl+G) and confirm Test 8 still works.
6. Save a note with `#flashcards` and the lines `neko :: cat` and `umi :: sea`.
   Press **Ctrl+Shift+P**, run **Practise flashcards**. Expected: a second
   window shows `neko` in the middle. **Space** shows `cat`. Press **Not yet**:
   `neko` comes back after `umi`. Answer both with **I knew it**: the window
   says **Nothing left today**. Close it and open it again: still nothing left.
   Try a question in Japanese characters: they are drawn, not empty boxes.
7. Check Narrator focus/announcements and keyboard routing at 125%/150% DPI.
   **No palette window, shortcut or command has run on Windows.**

---

## Rollback

Close Notepad and every other LyfeOS app, then:

```powershell
Remove-Item -Recurse -Force "$env:APPDATA\LyfeOS\Notepad"   # session, autosave, vault cache, recent history
if ($settingsExisted) {
    New-Item -ItemType Directory -Force (Split-Path $settings) | Out-Null
    Copy-Item $settingsBackup $settings -Force             # restore all shared values
} elseif (Test-Path $settings) {
    Write-Warning "Settings did not exist before the test. Review $settings and remove only values created for this test; do not delete other apps' settings."
}
Remove-Item -Recurse -Force "$env:USERPROFILE\Documents\LyfeOS Notes"  # only if you created it for testing
```

The vault folder contains only plain Markdown and attachment files you created;
the app never deletes anything there itself. Uninstall = delete the Notepad
data folder + the binary, and restore or clean the shared Settings values as
above.

## Test 14 — Typing

1. Open a small text file and type, including accents, AltGr characters, an
   emoji (Win+.) and Japanese IME input if installed. Expected: everything
   appears once, and the status bar shows `[modified]` after a short pause.
2. Press **Ctrl+Z** several times, then **Ctrl+Y**. Expected: words disappear
   and return in small steps with the caret at the change.
3. Copy text from a web page and press **Ctrl+V**. Expected: normal text paste.
   Copy an image and paste in a vault note: the image link appears instead.
4. Press **Ctrl+N**, type something, press **Ctrl+S**, and choose a name.
   Expected: the file exists with that text.
5. Press **Ctrl+N**, type something, and close the window at once. Expected: no
   question, and the text is back in its tab at the next start.
   Then open a file, type, press **Ctrl+S**, type more and close. Expected: at
   the next start the file has both texts once, and is marked `[modified]`.
   With Notepad open, select three text files in Explorer and open them.
   Expected: still one Notepad window, with three more tabs.
6. Open a file here and change it in another editor, then type here and press
   **Ctrl+S**. Expected: Notepad asks before replacing the other version.
7. With Narrator on, move by character and line. Expected: it reads the text
   and says it is an edit field.

## Test 16: Tabs

1. Open three text files. Press **Ctrl+T**, **Ctrl+Tab**, **Ctrl+Shift+Tab**,
   **Ctrl+1**, **Ctrl+9** and **Ctrl+W**. Expected: each does what it does in
   Windows Notepad.
2. Type in one tab. Expected: a dot on that tab. Drag it to the front, close the
   window and start again. Expected: same tabs, same order, the text is there.
3. Rest the pointer on a tab. Expected: the full path.
4. Close tabs with the cross and with the middle button; double-click the empty
   strip. Expected: an unsaved tab asks first.
5. With Narrator on, move through the tabs. Expected: it reads each name, says
   which is selected and which are unsaved, and choosing one switches to it.
6. At 150% display scaling, and with a contrast theme, the strip stays readable.

## Test 15: Board

1. Open a `TODO.md` with a few `- [ ]` lines and press **Ctrl+Shift+B**.
   Expected: the tasks are cards, also with display scaling at 150%.
2. Drag a card to Doing, then press **Ctrl+Right**. Expected: it is in Done, and
   the file has that change and no other one.
3. Press **Ctrl+Z** twice. Expected: the file is as it was.
4. Let Claude Code or another editor add a task to the file while the board is
   open. Expected: the card appears within two seconds, and nothing is lost.
5. Type in the note without saving, then change the file elsewhere. Expected:
   the board says it is not up to date and changes nothing.
6. With Narrator on, move through the cards with the arrow keys. Expected: it
   reads each card.
