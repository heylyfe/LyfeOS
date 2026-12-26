# Builds every LyfeOS app that has a window and packs them into one folder with
# setup.exe at the top (docs/setup/PACK.md). Normal user, no admin rights.
#
#   powershell -ExecutionPolicy Bypass -File scripts\build-pack.ps1
#
# Run it again after pulling: use a higher -Version to update installed apps.
param(
    [string]$Version = "0.1.0",
    [string]$Out = "D:\LyfeOS\build",
    [string]$Key = "D:\LyfeOS\keys\release-key.txt",
    # The photos for Settings, and startup-cat.txt if Cat is your own. They are never in Git (apps/backgrounds/README.md).
    [string]$Pictures = "D:\LyfeOS\pictures"
)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$pack = Join-Path $Out "LyfeOS-pack-$Version"
if (-not (Test-Path (Join-Path $Pictures "*.jpg"))) { Write-Warning "No photos in $Pictures, so Settings will only offer the flower as a wallpaper." }
if (Test-Path $pack) { throw "$pack already exists. Pick a higher -Version, or delete that folder first." }

# One shared build folder, so common dependencies are built once.
$env:CARGO_TARGET_DIR = Join-Path $Out "target"
$release = Join-Path $env:CARGO_TARGET_DIR "release"

# Smaller programs for every app (docs/performance/WINRUST-IDEAS.md). Explorer,
# Search, Storage and JARVIS already ask for the same in their own Cargo.toml.
$env:CARGO_PROFILE_RELEASE_LTO = "thin"
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "1"

function Invoke-Cargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $args failed" }
}
function Write-Utf8($path, $text) {
    # Windows PowerShell's own UTF-8 output starts with a BOM, which JSON readers reject.
    [IO.File]::WriteAllText($path, $text, (New-Object Text.UTF8Encoding $false))
}

# id, crate folder, built exe.
$apps = @(
    @("archive", "apps/archive", "archive"),
    @("automation", "apps/automation/app", "automation"),
    @("browser-setup", "apps/browser-setup", "browser-setup"),
    @("calculator", "apps/calculator", "calculator"),
    @("calendar", "apps/calendar", "calendar"),
    @("clipboard", "apps/clipboard", "clipboard"),
    @("clock", "apps/clock", "clock"),
    @("control-centre", "apps/control-centre", "control-centre"),
    @("explorer", "apps/explorer", "lyfe-explorer"),
    @("helper", "apps/helper", "helper"),
    @("launcher", "apps/launcher", "launcher"),
    @("mail", "apps/mail", "mail"),
    @("media", "apps/media", "media"),
    @("network", "apps/network", "network"),
    @("notepad", "apps/notepad", "notepad"),
    @("notes", "apps/notes", "notes"),
    @("preview", "apps/preview", "preview"),
    @("recovery", "apps/recovery", "recovery"),
    @("review", "apps/review", "review"),
    @("screenshot", "apps/screenshot", "screenshot"),
    @("game-library", "apps/game-library", "game-library"),
    @("search", "apps/search", "lyfe-search"),
    @("session", "apps/session", "session"),
    @("settings", "apps/settings/app", "settings"),
    @("packages", "apps/packages/app", "packages"),
    @("sketch", "apps/sketch", "sketch"),
    @("storage", "apps/storage", "storage-prototype"),
    @("updates", "apps/updater/app", "updates"),
    @("weather", "apps/weather", "weather"),
    @("widgets", "apps/widgets", "widgets"),
    @("workspaces", "apps/workspaces/app", "workspaces")
)

New-Item -ItemType Directory -Force $Out, (Split-Path -Parent $Key) | Out-Null

# The release key: made once, kept out of Git. The public half goes into setup.exe.
$packManifest = Join-Path $repo "apps/setup/pack/Cargo.toml"
$public = "$Key.pub"
if (-not (Test-Path $Key)) {
    $made = Invoke-Cargo run --locked --release --manifest-path $packManifest '--' keygen $Key
    $line = $made | Select-String "LYFEOS_RELEASE_KEY=([0-9a-f]{64})"
    Write-Utf8 $public $line.Matches[0].Groups[1].Value
}
if (-not (Test-Path $public)) { throw "$public is missing; it holds the 64-digit public key printed when $Key was made." }
$env:LYFEOS_RELEASE_KEY = (Get-Content -Raw $public).Trim()

$payloads = Join-Path $Out "payloads"
if (Test-Path $payloads) { Remove-Item -Recurse -Force $payloads }

$components = @('{"id":"setup","name":"Setup","exe":"bin/setup.exe"}')
foreach ($app in $apps) {
    $id, $crate, $exe = $app
    Write-Host "Building $id"
    # Preview's window is optional in its crate, and it reads files in a second, sandboxed program.
    $features = if ($id -eq "preview") { @("--features", "ui") } else { @() }
    Invoke-Cargo build --locked --release --manifest-path (Join-Path $repo "$crate/Cargo.toml") @features
    $component = Get-Content -Raw (Join-Path $repo "$crate/setup-component.json")
    $dir = Join-Path $payloads "$id/$id"
    New-Item -ItemType Directory -Force $dir | Out-Null
    # The component says the installed name: <id>.exe, or <id>-app.exe where
    # Windows has a program called <id>.exe.
    $name = Split-Path -Leaf ($component | ConvertFrom-Json).exe
    Copy-Item (Join-Path $release "$exe.exe") (Join-Path $dir $name)
    if ($id -eq "preview") { Copy-Item (Join-Path $release "preview-worker.exe") $dir }
    # Agents start the first at each event; the second shows the cards.
    if ($id -eq "workspaces") { Copy-Item (Join-Path $release "workspaces-hook.exe"), (Join-Path $release "workspaces-cards.exe") $dir }
    if ($id -eq "settings" -and (Test-Path $Pictures)) {
        New-Item -ItemType Directory -Force (Join-Path $dir "pictures") | Out-Null
        Copy-Item (Join-Path $Pictures "*") (Join-Path $dir "pictures") -Include "*.jpg", "startup-cat.txt"
    }
    if ($id -eq "automation") {
        # Routines run each step in a second program.
        Invoke-Cargo build --locked --release --manifest-path (Join-Path $repo "apps/automation/Cargo.toml") --bin automation-worker
        Copy-Item (Join-Path $release "automation-worker.exe") $dir
    }
    $components += $component
}

Write-Host "Building setup"
Invoke-Cargo build --locked --release --manifest-path (Join-Path $repo "apps/setup/cli/Cargo.toml")
Invoke-Cargo build --locked --release --manifest-path (Join-Path $repo "apps/setup/launcher/Cargo.toml")
$bin = Join-Path $payloads "setup/bin"
New-Item -ItemType Directory -Force $bin | Out-Null
Copy-Item (Join-Path $release "setup.exe"), (Join-Path $release "launch.exe") $bin
Write-Utf8 (Join-Path $payloads "setup/catalogue.json") ('{"format":"lyfeos-catalogue-v1","components":[' + ($components -join ",") + "]}")

# No program of ours may be named like a program of Windows (setup.exe excepted:
# every installer is called that).
$windows = Get-Content (Join-Path $repo "apps/setup/windows-exe-names.txt") | Where-Object { $_ -notlike "#*" }
$clashes = @(Get-ChildItem $payloads -Recurse -Filter *.exe | Where-Object { $_.Name -ne "setup.exe" -and $windows -contains $_.Name })
if ($clashes) { throw "Named like programs of Windows: $($clashes.Name -join ', ')" }

foreach ($id in @("setup") + @($apps | ForEach-Object { $_[0] })) {
    Invoke-Cargo run --locked --release --manifest-path $packManifest '--' add $Key $pack $id $Version (Join-Path $payloads $id)
}
Write-Host "`nDone. Double-click $pack\setup.exe"
