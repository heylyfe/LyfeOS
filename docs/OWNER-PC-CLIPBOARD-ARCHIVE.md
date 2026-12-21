# Owner PC steps — Clipboard and Archive

**Nothing ran on Windows for this task.** The agent ran Linux tests only and
did not execute these steps, the Clipboard popup, or the Archive CLI on your PC.
The commands below are for you to run manually. They are not agent results.

Use disposable test files only. Do not use a real password, a real password-
manager export, an important archive, or a destination containing valuable
files.

## 1. Check out and build on your PC

Open PowerShell yourself. These steps require Rust 1.93 or newer for Archive.

```powershell
cd D:\LyfeOS
rustc --version
git status --short
git fetch origin
git checkout vibe/polish-clipboard-archive-64f74d
git pull --ff-only origin vibe/polish-clipboard-archive-64f74d
```

Stop if `git status --short` showed changes that are not yours to lose. Do not
reset or clean them.

Build and test both crates on Windows:

```powershell
cd D:\LyfeOS\apps\clipboard
cargo test --locked --all-targets
cargo build --locked --release

cd D:\LyfeOS\apps\archive
cargo test --locked --all-targets
cargo build --locked --release
```

Record the actual output. A Linux result or an MSVC compile-check is not a
substitute for these Windows runs.

## 2. Clipboard daily-use checks

Set up isolated stores in your temporary directory:

```powershell
$root = "D:\LyfeOS"
$clip = "$root\apps\clipboard\target\release\clipboard.exe"
$test = Join-Path $env:TEMP "LyfeOSClipboardOwner"
New-Item -ItemType Directory -Force $test | Out-Null
$history = Join-Path $test "history.json"
$pins = Join-Path $test "pins.json"
```

Capture and pin an ordinary item:

```powershell
"owner greeting" | & $clip --file $history --pins-file $pins capture --stdin --app editor
& $clip --file $history --pins-file $pins pin 1 --label "Owner email" --category Emails
& $clip --file $history --pins-file $pins pins
```

Expected: capture succeeds, pin creation succeeds, and `pins` lists `Owner email`
in `Emails`.

Check the default password-manager exclusions using fake data:

```powershell
"ordinary text" | & $clip --file $history --pins-file $pins capture --stdin --app KeePassXC.exe
"Title,Username,Password,URL`nexample,user,fake-value,https://example.test" | & $clip --file $history --pins-file $pins capture --stdin --app editor
& $clip --file $history --pins-file $pins list
```

Expected: the first capture reports an excluded application; the second reports
a password-manager export; `list` still contains only the ordinary greeting.
No real password-manager data is needed for this check.

Check `clear-all`:

```powershell
& $clip --file $history --pins-file $pins clear-all
& $clip --file $history --pins-file $pins list
& $clip --file $history --pins-file $pins pins --query Owner
```

Expected: history is removed and `list` is empty; `Owner email` and its category
remain. `clear-all` intentionally preserves pins and categories.

Optional popup check, only if you want to test the visible UI yourself:

```powershell
& $clip --file $history --pins-file $pins popup
```

Use **Ctrl+Alt+V**, search for the pinned item, paste it with its number key,
and hide the popup. Confirm the status says listening stops while hidden. The
agent did not open or automate this popup.

## 3. Archive progress and overwrite checks

Set up a small disposable archive:

```powershell
$root = "D:\LyfeOS"
$archiveExe = "$root\apps\archive\target\release\archive.exe"
$test = Join-Path $env:TEMP "LyfeOSArchiveOwner"
$source = Join-Path $test "source"
$dest = Join-Path $test "dest"
New-Item -ItemType Directory -Force $source, $dest | Out-Null
Set-Content -Path (Join-Path $source "a.txt") -Value "original"
Compress-Archive -Path "$source\*" -DestinationPath (Join-Path $test "sample.zip")
& $archiveExe extract (Join-Path $test "sample.zip") $dest
```

Expected: the CLI shows hashing, planning, entry/byte progress, and completion;
`dest\a.txt` contains `original`.

Check **no** at an overwrite prompt:

```powershell
$before = (Get-FileHash (Join-Path $dest "a.txt")).Hash
& $archiveExe extract (Join-Path $test "sample.zip") $dest
```

When asked, type `no` and press Enter. Expected: the entry is skipped and the
file hash is unchanged:

```powershell
$after = (Get-FileHash (Join-Path $dest "a.txt")).Hash
$before -eq $after
```

Expected: `True`.

Check **yes** with a new disposable archive:

```powershell
Set-Content -Path (Join-Path $source "a.txt") -Value "replacement"
Compress-Archive -Path "$source\*" -DestinationPath (Join-Path $test "sample-v2.zip")
& $archiveExe extract (Join-Path $test "sample-v2.zip") $dest
Get-Content (Join-Path $dest "a.txt")
```

Type `yes` only at the prompt for this disposable file. Expected: the content
becomes `replacement`.

Check **cancel** at another prompt:

```powershell
& $archiveExe extract (Join-Path $test "sample-v2.zip") $dest
```

Type `cancel` and press Enter. Expected: the command reports cancellation and
`dest\a.txt` still contains `replacement`.

## 4. Archive large-file cancellation

Use a large disposable zip that you created yourself. Do not download one for
this test. Extract it to a new empty directory:

```powershell
$bigArchive = "D:\path\to\your-disposable-big.zip"
$bigDest = Join-Path $test "big-dest"
New-Item -ItemType Directory -Force $bigDest | Out-Null
& $archiveExe extract $bigArchive $bigDest
```

While hashing or extraction is shown, type `cancel` and press Enter. Expected:

- The command reports `extraction cancelled by user`.
- A partially written current file or temporary replacement is removed.
- Files completed before cancellation remain.
- No temporary replacement remains:

```powershell
Get-ChildItem $bigDest -Recurse -Filter "*.lyfeos-*.tmp"
```

Expected: no files listed. Cancellation during metadata planning is handled
when that phase completes; hashing and streaming are polled every 64 KiB.

For the replacement case, run the same large archive into a directory containing
a disposable existing file, answer `yes`, then type `cancel` during streaming.
The original should remain unchanged and no `.lyfeos-*.tmp` file should remain.

## 5. Report what you actually observed

Send the owner results with:

```text
Windows 11 version/build:
Rust version:
Clipboard commands and observed output:
Archive commands and observed output:
Cancellation timing and remaining files:
Overwrite prompt responses and before/after hashes:
Any errors or unexpected behavior:
```

Until you run these steps, Windows behavior remains unverified. **Nothing ran
on Windows in the agent sandbox.**
