# Makes the two downloads of a LyfeOS release from one pack, plus checksums:
#
#   LyfeOS-<version>.zip                 the OS: turns your own Windows stick into a LyfeOS one
#   LyfeOS-Windows-addons-<version>.zip  the apps, for the Windows you already have
#
#   powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1 -Version 0.1.0
#
# Neither holds Windows files. Nothing is published: attach the files yourself.
param(
    [Parameter(Mandatory)][string]$Version,
    [string]$Out = "D:\LyfeOS\build"
)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$pack = Join-Path $Out "LyfeOS-pack-$Version"
$release = Join-Path $Out "release-$Version"
if (Test-Path $release) { throw "$release already exists. Pick a higher -Version, or delete that folder first." }
if (-not (Test-Path $pack)) { & (Join-Path $PSScriptRoot "build-pack.ps1") -Version $Version -Out $Out }

$os = Join-Path $release "LyfeOS-$Version"
New-Item -ItemType Directory $os | Out-Null
Copy-Item (Join-Path $repo "os/*") $os
Copy-Item (Join-Path $repo "docs/setup/USB.md") (Join-Path $os "Read me first.md")
Copy-Item $pack (Join-Path $os "pack") -Recurse
Compress-Archive $os "$os.zip"
Remove-Item -Recurse $os
Compress-Archive $pack (Join-Path $release "LyfeOS-Windows-addons-$Version.zip")

Get-ChildItem $release *.zip | ForEach-Object { "$((Get-FileHash $_.FullName).Hash.ToLower())  $($_.Name)" } |
    Set-Content -Encoding ascii (Join-Path $release "SHA256SUMS.txt")
Write-Host "Done. Both downloads are in $release"
