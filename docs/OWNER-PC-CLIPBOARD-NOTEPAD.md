# Owner PC steps — Clipboard config and Notepad vault

**Nothing ran on Windows for these follow-ups.** The agent ran Linux tests only
and did not execute these commands, create notes on your PC, or open Notepad.
These are manual steps for you, not agent results.

Use only disposable history stores and fake text. Do not use real passwords,
real password-manager exports, or an important notes folder.

## 1. Check out and test on your PC

Open PowerShell yourself. Use Rust 1.85 or newer.

```powershell
cd D:\LyfeOS
rustc --version
git status --short
git fetch origin
git checkout vibe/notepad-followups-5b1843
git pull --ff-only origin vibe/notepad-followups-5b1843
```

Stop if the status output contains changes you need to preserve. Do not reset or
clean them.

Run the shared-config, Settings, and Clipboard tests, then build Clipboard:

```powershell
cd D:\LyfeOS\crates\clipboard-config
cargo test --locked --all-targets

cd D:\LyfeOS\apps\settings
cargo test --locked --all-targets

cd D:\LyfeOS\apps\clipboard
cargo test --locked --all-targets
cargo build --locked --release
```

These tests include proof that the app and `clipboard-config` use the same
`HistoryConfig` type. Record the actual Windows output.

## 2. Create a disposable history and custom vault

```powershell
$root = "D:\LyfeOS"
$clip = "$root\apps\clipboard\target\release\clipboard.exe"
$test = Join-Path $env:TEMP ("LyfeOSClipboardNotepadOwner-" + [DateTime]::UtcNow.ToString("yyyyMMdd-HHmmss"))
$history = Join-Path $test "history.json"
$pins = Join-Path $test "pins.json"
$vault = Join-Path $test "Custom Vault"
New-Item -ItemType Directory -Force $test | Out-Null

"owner note body" | & $clip --file $history --pins-file $pins capture --stdin --app editor
& $clip --file $history --pins-file $pins list
```

Expected: entry `1` is captured from `editor`.

## 3. Verify Markdown creation, UTC date, and no overwrite

Run the first export:

```powershell
$firstOutput = & $clip --file $history --pins-file $pins send-to-notepad 1 --folder $vault --title "Owner / Note"
$firstOutput
$firstPath = ($firstOutput -replace "^created Notepad note ", "").Trim()
$firstName = Split-Path $firstPath -Leaf
[DateTime]::UtcNow.ToString("yyyy-MM-dd")
$firstName
Get-Content $firstPath -Raw
```

Expected:

- The command reports `created Notepad note`.
- The filename starts with the current **UTC** `yyyy-MM-dd` and contains
  `clipboard-1-owner-note`.
- The file contains frontmatter and `owner note body`.

Run the same export again and compare paths and the first file's hash:

```powershell
$firstHash = (Get-FileHash $firstPath).Hash
$secondOutput = & $clip --file $history --pins-file $pins notepad-vault 1 --folder $vault --title "Owner / Note"
$secondOutput
$secondPath = ($secondOutput -replace "^created Notepad note ", "").Trim()
$firstPath -ne $secondPath
$firstHash -eq (Get-FileHash $firstPath).Hash
```

Expected: two `True` results. The second name has a numeric suffix such as `-2`;
the first file is byte-for-byte unchanged.

## 4. Optional default-folder check

This creates a real test note under your user profile. Skip this section if you
do not want a file there.

```powershell
& $clip --file $history --pins-file $pins send-to-notepad 1 --title "Owner default folder test"
```

Expected default:

```text
%USERPROFILE%\Documents\LyfeOS Notes\Inbox
```

The command prints the exact path. Existing files are not overwritten. If your
Documents folder is redirected, use `--folder` with that location instead.
After inspection, delete only the specific test note printed by the command if
you no longer want it; do not remove the whole Inbox.

## 5. Verify image export into Attachments

Use a new disposable vault and history. Copy a disposable image from Paint or
Snipping Tool, then run:

```powershell
$imageVault = Join-Path $test "Image Vault"
$imageHistory = Join-Path $test "image-history.json"
$imagePins = Join-Path $test "image-pins.json"
& $clip --file $imageHistory --pins-file $imagePins capture --app Paint
$imageOutput = & $clip --file $imageHistory --pins-file $imagePins send-to-notepad 1 --folder "$imageVault\Inbox" --title "Owner Image"
$imageOutput
$imageNote = ($imageOutput -replace "^created Notepad note ", "").Trim()
Get-Content $imageNote -Raw
Get-ChildItem "$imageVault\Attachments"
$firstPng = Get-ChildItem "$imageVault\Attachments" | Select-Object -First 1
$firstPngHash = (Get-FileHash $firstPng).Hash
```

Expected: entry `1` is an image, the command creates a UTC-dated note in
`Image Vault\Inbox`, the note links to `../Attachments/…`, and a PNG exists in
`Image Vault\Attachments`.

Repeat the same export and compare:

```powershell
& $clip --file $imageHistory --pins-file $imagePins send-to-notepad 1 --folder "$imageVault\Inbox" --title "Owner Image"
$firstPngHash -eq (Get-FileHash $firstPng).Hash
@(Get-ChildItem "$imageVault\Inbox").Count
@(Get-ChildItem "$imageVault\Attachments").Count
```

Expected: `True`, `2`, `2`. The second note and PNG have numeric suffixes and
the first PNG is unchanged. Also try `--folder $imageVault` with an image:
expected: a clear `Inbox`-folder error and no image file.

## 6. Verify an excluded legacy source is skipped

This uses ordinary fake text and only a disposable policy file. It temporarily
allows then re-excludes KeePassXC so the selected history item predates the
current exclusion.

```powershell
$excludedHistory = Join-Path $test "excluded-history.json"
$excludedPins = Join-Path $test "excluded-pins.json"
$excludedVault = Join-Path $test "Excluded Vault"

& $clip --file $excludedHistory --pins-file $excludedPins allow-app KeePassXC
"ordinary legacy text" | & $clip --file $excludedHistory --pins-file $excludedPins capture --stdin --app KeePassXC
& $clip --file $excludedHistory --pins-file $excludedPins exclude-app KeePassXC
& $clip --file $excludedHistory --pins-file $excludedPins send-to-notepad 1 --folder $excludedVault
Test-Path $excludedVault
```

Expected: the export reports `skipped: source application is excluded`, no note
is created, and `Test-Path` returns `False`. No real password-manager copy is
needed.

### Change copied text

Copy `https://example.com/a?id=1&utm_source=x`, open the popup and
pick **Change text**, **Remove tracking from links**. Paste in a text file.
Expected: `https://example.com/a?id=1`. Long links may be left out of history, which takes them for a password.
Do the same with a paragraph over several lines and **Join into one line**.

## 7. Report actual Windows observations

Send the following with your results:

```text
Windows 11 version/build:
Rust version:
Shared-config, Settings, and Clipboard test results:
Custom vault path and filename:
UTC date shown by PowerShell and the note filename:
First/second paths and hash comparison:
Default-folder result (if tested):
Excluded-source output and Test-Path result:
Image note/PNG paths, link, repeat counts, and hash comparison:
Any errors or unexpected behavior:
```

Until you run these steps, Windows behavior remains unverified. **Nothing ran
on Windows in the agent sandbox.**
