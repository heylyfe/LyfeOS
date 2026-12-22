# Preview owner test — Windows 11 PC

**Nothing in this change ran on Windows.** The agent ran Linux tests and MSVC compile-checks only. No Windows window, worker, Notepad, Media, Sketch, Narrator, DPI, default-app, or handoff behavior has been verified. Every step below is an acceptance test for the owner, not a reported result.

Use a physical Windows 11 x64 PC and a standard, non-elevated account. Use disposable, non-sensitive files. Do not commit executables, personal files, or test media. Record the PR head SHA, Windows build, commands, actual results, and failures. An unrun or blocked step is **not verified**, not a pass.

## 1. Build matching Preview executables

Start from the PR branch and record its exact head:

```powershell
cd D:\LyfeOS
git rev-parse HEAD
cd apps/preview
cargo test --locked --all-targets
cargo test --locked --features ui --all-targets
cargo build --locked --release --bin preview-worker
cargo build --locked --release --features ui --bin preview
```

Expected: both test suites pass on Windows and both executables are newly built in `apps/preview/target/release` (or the workspace `target/release`). Protocol v3 requires the matching new `preview-worker.exe` and `preview.exe`; an older worker must fail closed, not be treated as compatible.

Also complete [WINDOWS_SANDBOX.md](WINDOWS_SANDBOX.md) before using untrusted files. Record the parent self-test and real worker results separately.

## 2. Create disposable fixtures and hashes

```powershell
$test = "$env:USERPROFILE\Desktop\preview-owner-test"
New-Item -ItemType Directory -Force $test | Out-Null
$fence = [string]::new([char]96, 3)
@"
# Title

<script>alert(1)</script>

[Safe](javascript:alert(1)) ![Alt](https://invalid.example/image)

${fence}rust
fn main() { let answer = 42; }
${fence}
"@ | Set-Content "$test\note.md"
@'
fn main() {
    std::fs::write("preview-code-executed", b"bad").unwrap();
    let answer = 42;
    println!("{answer}");
}
'@ | Set-Content "$test\main.rs"
Add-Type -AssemblyName System.Drawing
$bitmap = New-Object System.Drawing.Bitmap 2, 2
$bitmap.SetPixel(0, 0, [System.Drawing.Color]::FromArgb(0x18, 0x45, 0xF5))
$bitmap.SetPixel(1, 0, [System.Drawing.Color]::FromArgb(0xA6, 0xC9, 0xF5))
$bitmap.SetPixel(0, 1, [System.Drawing.Color]::FromArgb(0xC4, 0xB5, 0xED))
$bitmap.SetPixel(1, 1, [System.Drawing.Color]::FromArgb(0xF5, 0xF5, 0xF2))
$bitmap.Save("$test\pixel.png", [System.Drawing.Imaging.ImageFormat]::Png)
$bitmap.Dispose()
Get-ChildItem $test -File | Get-FileHash | Format-Table -AutoSize
```

Record the before hashes. Do not use personal photos or documents.

## 3. Verify worker-side Markdown and code previews

Define a helper that sends one versioned Explorer open request. It computes the real file identity; do not substitute the current time for the file timestamp.

```powershell
$preview = Resolve-Path "D:\LyfeOS\apps\preview\target\release\preview.exe"
function Open-PreviewFile([string]$Path) {
    $file = Get-Item $Path
    $modified = [DateTimeOffset]::new($file.LastWriteTimeUtc).ToUnixTimeMilliseconds()
    $request = @{
        version = 1
        request = @{
            type = "open"
            request_id = 1
            generation = 1
            file = @{
                path = $file.FullName
                size = $file.Length
                modified_unix_ms = $modified
            }
        }
    }
    (ConvertTo-Json $request -Compress -Depth 6) | & $preview
}
Open-PreviewFile "$test\note.md"
```

Expected for `note.md`:

1. The heading and fence markers are visible as inert, selectable text with shared syntax colors; the Rust fence receives Rust keyword/number colors.
2. Raw HTML tags and the `javascript:` / `https://` targets are omitted; any remaining text is inert. Clicking text opens nothing.
3. There is no editor, save button, script execution, network request, or `preview-code-executed` file.
4. Light, dark, and high-contrast themes keep every syntax scope readable. Actual colors and any gap: ______.

Close Preview, then run `Open-PreviewFile "$test\main.rs"`.

Expected for `main.rs`:

1. Rust keywords, function names, strings, and numbers use the shared colors; the text is selectable and read-only.
2. No console output, compilation, or execution occurs, and no `preview-code-executed` marker appears in the test folder or Preview working directory.
3. Unknown code extensions remain plain rather than being guessed as Rust.

Compare all fixture hashes with the before list. Expected: unchanged. Actual: ______.

## 4. Stage per-user handoff targets without overwriting

Notepad and Media are not yet in Setup's catalogue. For this owner test only, stage their built executables at Preview's fixed per-user paths. This does not register an app or change defaults. Production Setup catalogue integration remains separate work.

```powershell
cd D:\LyfeOS\apps\notepad
cargo build --locked --release
cd ..\media
cargo build --locked --release

$root = "$env:LOCALAPPDATA\Programs\LyfeOS"
$targets = @(
    @{ Source = "D:\LyfeOS\apps\notepad\target\release\notepad.exe"; Id = "notepad" },
    @{ Source = "D:\LyfeOS\apps\media\target\release\media.exe"; Id = "media" }
)
foreach ($target in $targets) {
    $folder = Join-Path $root $target.Id
    $destination = Join-Path $folder "launch.exe"
    if (Test-Path $destination) {
        throw "Refusing to overwrite existing $destination"
    }
    New-Item -ItemType Directory -Force $folder | Out-Null
    Copy-Item $target.Source $destination
}
```

Adjust the source paths if Cargo places them in the workspace target directory. Record every file created for rollback. Do not overwrite an existing installation.

## 5. Verify explicit Open in behavior

1. Record current defaults for `.md`, `.rs`, and `.png` in Windows Settings. Optionally save read-only query output:

   ```powershell
   reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.md\UserChoice"
   reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.png\UserChoice"
   ```

2. Open the disposable `note.md` in Preview and choose **Open in → Notepad**. Expected: the Notepad handoff starts for that exact path; Preview says “Opening in Notepad”, which only means that the handoff started. No default-app dialog or association change appears.
3. Open `pixel.png` and choose **Open in → Media**. Expected: Media receives that exact image. Playback, codecs, and window behavior are Media acceptance items, not Preview test evidence.
4. Choose **Open in → Sketch** without installing Sketch. Expected: a clear missing-`sketch\launch.exe` error and no fallback to Photos, Paint, a browser, or another default app.
5. If you separately have an owner-approved Sketch app that accepts a file argument, its installation and testing are a separate prerequisite. Do not rename an arbitrary executable to make the test pass. Otherwise mark Sketch handoff **blocked: app not present on `vibe/main`**.
6. Change a fixture after Preview loads it but before clicking Open in. Expected: the identity check rejects the stale handoff and nothing opens.
7. Compare default-app settings and fixture hashes afterward. Expected: no default change and no Preview-initiated file modification. Remember that Notepad/Media/Sketch themselves run outside the worker sandbox and may modify files.

Actual handoff paths, windows, errors, and default-app comparison: ______.

## 6. Keyboard, Narrator, contrast, and DPI

1. Disconnect the mouse. Open Preview, navigate the Open in menu, cancel it, change themes, and close using only the keyboard. Expected: visible focus and no trapped focus.
2. Run Narrator. Expected: file name, format, status, menu items, and read-only text are announced. Record any unannounced custom-rendered text.
3. Test 100%, 150%, and 200% scaling and Windows high contrast. Expected: no clipped menu/status and readable syntax colors.
4. Enable reduced motion. Expected: no new animation or focus steal. The external target's own focus behavior must be recorded separately.

Actual accessibility and DPI results: ______.

## 7. Rollback and result

Close Preview and all target apps. Remove only the `launch.exe` files and folders created in step 4; do not delete pre-existing installations or user data. Delete only the disposable `$test` folder after recording results. Confirm defaults are unchanged.

| Check | Pass / fail / blocked | Actual evidence |
|---|---|---|
| Windows worker and UI test suites | ______ | ______ |
| Markdown/code highlighting and non-execution | ______ | ______ |
| Notepad handoff | ______ | ______ |
| Media handoff | ______ | ______ |
| Sketch handoff | ______ | ______ |
| Default apps and fixtures unchanged | ______ | ______ |
| Keyboard, Narrator, contrast, DPI | ______ | ______ |

PR head SHA: ______. Windows build: ______. Overall result: ______.
