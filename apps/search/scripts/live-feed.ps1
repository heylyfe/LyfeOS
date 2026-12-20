param([Parameter(Mandatory)][string]$Package,[Parameter(Mandatory)][string]$StorageCli)
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:TEMP ("feed-" + [guid]::NewGuid())
Write-Output "Fixture $dir"
$root = Join-Path $dir 'fixture'
New-Item -ItemType Directory $root | Out-Null
Set-Content "$root\quarterly-live.txt" 'fixture'
& $StorageCli scan $root --cache "$dir\snapshot"
if ($LASTEXITCODE) { throw 'scan failed' }
$hash = (Get-FileHash "$dir\snapshot").Hash
& "$Package\storage-feed.exe" "$dir\snapshot" "$dir\feed"
if ($LASTEXITCODE -or (Get-FileHash "$dir\snapshot").Hash -ne $hash) { throw 'export failed or changed snapshot' }
$epoch = ([DateTimeOffset](Get-Item "$dir\snapshot").LastWriteTimeUtc).ToUnixTimeSeconds()
if ((Get-Content "$dir\feed")[1] -ne "generation $epoch") { throw 'generation mismatch' }
@"
tray=0
hide_on_blur=0
recent=0
history=0
storage_feed=$dir\feed
storage_max_age_hours=1
"@ | Set-Content "$dir\config" -Encoding utf8NoBOM
@"
wait 4000
type quarterly-live
waitfor file.source == storage 3000
waitfor file.first.title contains quarterly-live.txt 3000
quit
"@ | Set-Content "$dir\script" -Encoding utf8NoBOM
$p = Start-Process "$Package\lyfe-search.exe" -WindowStyle Hidden -PassThru -ArgumentList "--hidden --dry-run --no-everything --config ""$dir\config"" --test-script ""$dir\script"" --log ""$dir\log"""
1..3 | ForEach-Object {
    Start-Sleep -Seconds 1
    $p.Refresh()
    Write-Output "Idle $_ s WorkingSet64 $($p.WorkingSet64)"
}
$p.WaitForExit()
Get-Content "$dir\log"
if ($p.ExitCode -ne 0 -or !(Select-String -Path "$dir\log" -SimpleMatch 'EXIT 0')) { throw 'Search failed' }
