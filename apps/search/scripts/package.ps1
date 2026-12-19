# package.ps1 - Build, screenshot, and package LyfeOS Search for distribution.
#
# Usage:
#   powershell -File apps/search/scripts/package.ps1
#
# What it does:
#   1. cargo build --release (zero external crates)
#   2. Assembles D:\LyfeOS\dist\search\LyfeOS-Search-<version>\ with:
#        - lyfe-search.exe
#        - config.txt (commented sample)
#        - available docs (README.md, DESIGN.md, SEARCH_API.md, THIRD_PARTY.md, BENCHMARKS.md)
#        - screenshots/*.png (empty state, local results, file results)
#   3. Screenshots are captured by running the app with a scripted GUI scenario
#      (--hidden --dry-run --config ... --test-script ... --log ...) that saves
#      BMPs, then converting BMP -> PNG via System.Drawing.
#   4. Zips the folder to D:\LyfeOS\dist\search\LyfeOS-Search-<version>-win64.zip
#   5. Prints the file list with sizes.
#
# Environment:
#   CARGO_TARGET_DIR  build output directory (default: D:\LyfeOS\build\cargo-target-c)
#   CARGO_INCREMENTAL set to 0 for reproducible builds
#
# No binaries or build output are written into the Git repository; everything
# goes under D:\LyfeOS\dist and D:\LyfeOS\build.

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$env:CARGO_TARGET_DIR = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'D:\LyfeOS\build\cargo-target-c' }
$env:CARGO_INCREMENTAL = '0'

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$appDir = Split-Path -Parent $scriptDir

$distRoot = 'D:\LyfeOS\dist\search'

# ---------------------------------------------------------------------------
# 1. Read version from Cargo.toml
# ---------------------------------------------------------------------------
$cargoToml = Get-Content (Join-Path $appDir 'Cargo.toml') -Raw
$versionMatch = [regex]::Match($cargoToml, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $versionMatch.Success) {
    throw "Could not read version from Cargo.toml"
}
$version = $versionMatch.Groups[1].Value
$packageName = "LyfeOS-Search-$version"
$packageDir = Join-Path $distRoot $packageName
$zipPath = Join-Path $distRoot "$packageName-win64.zip"

Write-Host "== LyfeOS Search packaging ==" -ForegroundColor Cyan
Write-Host "  version:   $version"
Write-Host "  package:   $packageDir"
Write-Host "  zip:       $zipPath"
Write-Host ""

# ---------------------------------------------------------------------------
# 2. Build --release
# ---------------------------------------------------------------------------
Write-Host "-- Building release binary..." -ForegroundColor Yellow
Push-Location $appDir
try {
    $savedEA = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & cargo build --release 2>&1 | ForEach-Object { Write-Host $_ }
    $buildExit = $LASTEXITCODE
    $ErrorActionPreference = $savedEA
    if ($buildExit -ne 0) {
        throw "cargo build --release failed with exit code $buildExit"
    }
} finally {
    Pop-Location
}

$exePath = Join-Path $env:CARGO_TARGET_DIR 'release\lyfe-search.exe'
if (-not (Test-Path $exePath)) {
    throw "Expected binary not found at $exePath"
}
Write-Host "   built: $exePath" -ForegroundColor Green
Write-Host ""

# ---------------------------------------------------------------------------
# 3. Clean and create the package directory
# ---------------------------------------------------------------------------
if (Test-Path $packageDir) {
    Remove-Item -Recurse -Force $packageDir
}
New-Item -ItemType Directory -Path $packageDir -Force | Out-Null
$screenshotsDir = Join-Path $packageDir 'screenshots'
New-Item -ItemType Directory -Path $screenshotsDir -Force | Out-Null

# ---------------------------------------------------------------------------
# 4. Copy the binary
# ---------------------------------------------------------------------------
Copy-Item $exePath (Join-Path $packageDir 'lyfe-search.exe')
Write-Host "-- Copied lyfe-search.exe" -ForegroundColor Green

# ---------------------------------------------------------------------------
# 5. Write a commented sample config.txt
# ---------------------------------------------------------------------------
$sampleConfig = @"
# LyfeOS Search configuration
# Location: %APPDATA%\LyfeOS\Search\config.txt
# Format: key=value, one per line. Lines starting with # or ; are comments.
# Unknown keys produce a warning in the log but never prevent startup.

# Global hotkey to toggle the launcher window.
# Modifiers: alt, ctrl, shift, win. Key: letter, digit, space, enter, escape,
# tab, backspace, delete, insert, up, down, left, right, home, end, pageup,
# pagedown, f1-f24, or ` ; '
# Default: Alt+Space
#hotkey=Alt+Space

# Visual theme: auto (follow system), light, or dark.
#theme=auto

# Which result sources to enable: any of apps, settings, files (comma-separated).
#sources=apps,settings,files

# Directories to scan for file results, separated by semicolons.
# Scanning is bounded by scan_budget_ms and cancellable.
#file_roots=C:\Users\You\Documents;D:\Data

# Maximum milliseconds spent per file-system scan pass (20-5000).
#scan_budget_ms=300

# Maximum file results kept per query (1-500).
#scan_max_results=40

# Maximum total results shown in the list (5-500).
#result_limit=60

# Hide the window when it loses focus (1) or keep it visible (0).
#hide_on_blur=1

# Show the window immediately on startup (1) or start hidden (0).
#show_on_start=1

# Show a tray icon (1) or run without one (0).
#tray=1

# Query a running Everything index via WM_COPYDATA IPC (1) or skip it (0).
#everything=1

# Enable the bounded local file-system scan provider (1) or disable it (0).
#file_scan=1

# Include the shell's recent documents in local matching (1/0).
#recent=1

# Remember searches and launches for the empty-query view (1/0).
#history=1

# Optional versioned read-only storage feed exported from Explorer's
# storage engine. Search streams it and never builds a second index.
#storage_feed=D:\LyfeOS\dist\storage-feed.txt

# Reject a storage feed older than this many hours (0 = no age check).
#storage_max_age_hours=24
"@
# Write without BOM: the Rust config parser does not strip U+FEFF, and a BOM
# on the first line would make the key unparseable.
[System.IO.File]::WriteAllText((Join-Path $packageDir 'config.txt'), $sampleConfig)
Write-Host "-- Wrote sample config.txt" -ForegroundColor Green

# ---------------------------------------------------------------------------
# 6. Copy available docs (tolerate missing ones)
# ---------------------------------------------------------------------------
Write-Host "-- Copying documentation..." -ForegroundColor Yellow
$docCandidates = @(
    @{ Name = 'README.md';        Paths = @((Join-Path $appDir 'README.md')) },
    @{ Name = 'DESIGN.md';        Paths = @((Join-Path $appDir 'DESIGN.md')) },
    @{ Name = 'SEARCH_API.md';    Paths = @((Join-Path $appDir 'SEARCH_API.md')) },
    @{ Name = 'THIRD_PARTY.md';   Paths = @((Join-Path $appDir 'THIRD_PARTY.md')) },
    @{ Name = 'BENCHMARKS.md';    Paths = @((Join-Path $appDir 'BENCHMARKS.md')) },
    @{ Name = 'STORAGE_ADAPTER.md'; Paths = @((Join-Path $appDir 'STORAGE_ADAPTER.md')) }
)

foreach ($doc in $docCandidates) {
    $found = $null
    foreach ($candidatePath in $doc.Paths) {
        if (Test-Path $candidatePath) {
            $found = $candidatePath
            break
        }
    }
    if ($found) {
        Copy-Item $found (Join-Path $packageDir $doc.Name)
        Write-Host "   + $($doc.Name)" -ForegroundColor Green
    } else {
        Write-Host "   - $($doc.Name) (not found, skipped)" -ForegroundColor DarkGray
    }
}
Write-Host ""

# ---------------------------------------------------------------------------
# 7. Generate screenshots via a scripted GUI scenario
# ---------------------------------------------------------------------------
Write-Host "-- Generating screenshots..." -ForegroundColor Yellow

# Create a temp workspace with known files for the file-results screenshot.
$workDir = Join-Path $env:TEMP "lyfe-search-pkg-$(Get-Random)"
New-Item -ItemType Directory -Path $workDir -Force | Out-Null
$fileTree = Join-Path $workDir 'tree'
New-Item -ItemType Directory -Path $fileTree -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $fileTree 'photos') -Force | Out-Null
Set-Content -Path (Join-Path $fileTree 'budget-report.pdf') -Value 'x' -Encoding ASCII
Set-Content -Path (Join-Path $fileTree 'photos\cat.png') -Value 'x' -Encoding ASCII
Set-Content -Path (Join-Path $fileTree 'meeting-notes.txt') -Value 'x' -Encoding ASCII

$shotDir = Join-Path $workDir 'shots'
New-Item -ItemType Directory -Path $shotDir -Force | Out-Null

# Config for the screenshot run: no tray, no recent history, file scan enabled
# against our temp tree, show on start.
$shotConfig = @"
tray=0
hide_on_blur=0
show_on_start=1
recent=0
file_roots=$fileTree
scan_budget_ms=300
result_limit=40
"@
$configPath = Join-Path $workDir 'config.txt'
[System.IO.File]::WriteAllText($configPath, $shotConfig)

function Invoke-ShotScenario {
    param([string]$ConfigPath, [string]$ScriptContent, [string]$LogPath, [string]$Label, [string[]]$ExtraArgs = @())
    $scriptPath = Join-Path $workDir "$Label-script.txt"
    [System.IO.File]::WriteAllText($scriptPath, $ScriptContent)
    Write-Host "   running $Label scenario..." -ForegroundColor DarkGray
    Start-Process -FilePath $exePath `
        -ArgumentList (@('--hidden', '--dry-run', '--config', "`"$ConfigPath`"", '--test-script', "`"$scriptPath`"", '--log', "`"$LogPath`"") + $ExtraArgs) `
        -NoNewWindow -PassThru -Wait | Out-Null
    if (Test-Path $LogPath) {
        $logContent = Get-Content $LogPath -Raw
        Write-Host "   $Label log tail:" -ForegroundColor DarkGray
        $logContent -split "`n" | Select-Object -Last 8 | ForEach-Object { Write-Host "     $_" -ForegroundColor DarkGray }
        if ($logContent -notmatch 'EXIT 0') {
            Write-Host "   WARNING: $Label scenario did not report EXIT 0" -ForegroundColor Red
            $logContent -split "`n" | ForEach-Object { Write-Host "     $_" -ForegroundColor Red }
        }
    } else {
        Write-Host "   WARNING: no log file produced for $Label" -ForegroundColor Red
    }
}

# Light scenario: empty state, local results, action strip, file results.
# The app renders each screenshot as a BMP via its real paint code; we convert
# to PNG afterwards. Escapes: close actions, return focus to input, clear query.
$lightScript = @"
# Screenshot scenario for packaging
wait 300
screenshot $shotDir\01-empty.bmp
type display
waitfor selected.icon == shell 3000
wait 100
screenshot $shotDir\02-list.bmp
key down
key tab
wait 100
screenshot $shotDir\03-actions.bmp
key esc
key esc
key esc
filter files
type budget
wait 500
screenshot $shotDir\04-files.bmp
key esc
filter all
type T3 Code Nightly
waitfor first.icon == shell 3000
screenshot $shotDir\08-t3-icon.bmp
quit
"@
Invoke-ShotScenario -ConfigPath $configPath -ScriptContent $lightScript -LogPath (Join-Path $workDir 'light-log.txt') -Label 'light'

# Dark scenario: same window, dark theme, for the design reference.
$darkConfigPath = Join-Path $workDir 'config-dark.txt'
[System.IO.File]::WriteAllText($darkConfigPath, ($shotConfig + "`ntheme=dark`n"))
$darkScript = @"
wait 300
type display
waitfor selected.icon == shell 3000
wait 100
screenshot $shotDir\05-dark.bmp
quit
"@
Invoke-ShotScenario -ConfigPath $darkConfigPath -ScriptContent $darkScript -LogPath (Join-Path $workDir 'dark-log.txt') -Label 'dark'

# DPI scenarios: the same UI rendered at 150% and 200% (simulated DPI so no
# display settings are touched). Used to verify scaling in the design docs.
foreach ($dpi in 150, 200) {
    $dpiName = if ($dpi -eq 150) { '06-dpi-150' } else { '07-dpi-200' }
    $dpiScript = @"
wait 300
type display
waitfor selected.icon == shell 3000
wait 100
screenshot $shotDir\$dpiName.bmp
quit
"@
    Invoke-ShotScenario -ConfigPath $configPath -ScriptContent $dpiScript -LogPath (Join-Path $workDir "dpi-$dpi-log.txt") -Label "dpi$dpi" -ExtraArgs @('--dpi', "$dpi")
}

# ---------------------------------------------------------------------------
# 8. Convert BMP screenshots to PNG with System.Drawing
# ---------------------------------------------------------------------------
Write-Host "-- Converting BMP to PNG..." -ForegroundColor Yellow
Add-Type -AssemblyName System.Drawing

$bmpFiles = Get-ChildItem -Path $shotDir -Filter '*.bmp' -ErrorAction SilentlyContinue
if ($bmpFiles.Count -eq 0) {
    Write-Host "   WARNING: no BMP screenshots were captured" -ForegroundColor Red
} else {
    foreach ($bmp in $bmpFiles) {
        $pngName = [System.IO.Path]::GetFileNameWithoutExtension($bmp.Name) + '.png'
        $pngPath = Join-Path $screenshotsDir $pngName
        $image = [System.Drawing.Image]::FromFile($bmp.FullName)
        try {
            $image.Save($pngPath, [System.Drawing.Imaging.ImageFormat]::Png)
            $size = (Get-Item $pngPath).Length
            Write-Host "   + screenshots\$pngName ($size bytes)" -ForegroundColor Green
        } finally {
            $image.Dispose()
        }
    }
}

# ---------------------------------------------------------------------------
# 9. Clean up temp workspace
# ---------------------------------------------------------------------------
Remove-Item -Recurse -Force $workDir -ErrorAction SilentlyContinue

# ---------------------------------------------------------------------------
# 10. Zip the package
# ---------------------------------------------------------------------------
Write-Host ""
Write-Host "-- Creating zip..." -ForegroundColor Yellow
if (Test-Path $zipPath) {
    Remove-Item -Force $zipPath
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($packageDir, $zipPath)
Write-Host "   created: $zipPath" -ForegroundColor Green

# ---------------------------------------------------------------------------
# 11. Print file list with sizes
# ---------------------------------------------------------------------------
Write-Host ""
Write-Host "== Package contents: $packageName ==" -ForegroundColor Cyan
$totalSize = 0
Get-ChildItem -Path $packageDir -Recurse -File | ForEach-Object {
    $relativePath = $_.FullName.Substring($packageDir.Length + 1)
    $size = $_.Length
    $totalSize += $size
    $sizeStr = if ($size -gt 1MB) { '{0:N1} MB' -f ($size / 1MB) }
               elseif ($size -gt 1KB) { '{0:N1} KB' -f ($size / 1KB) }
               else { '{0} bytes' -f $size }
    Write-Host ("  {0,-40} {1,10}" -f $relativePath, $sizeStr)
}
Write-Host ("  {0,-40} {1,10}" -f '---', ('{0:N1} KB total' -f ($totalSize / 1KB)))
$zipSize = (Get-Item $zipPath).Length
Write-Host ("  {0,-40} {1,10}" -f "$packageName-win64.zip", ('{0:N1} KB' -f ($zipSize / 1KB)))
Write-Host ""
Write-Host "Done." -ForegroundColor Green
