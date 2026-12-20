# measure.ps1 - Memory and CPU measurement for a running lyfe-search process
#
# Samples WorkingSet64, PrivateMemorySize64 and CPU time for the lyfe-search
# process in two scenarios:
#   1. hidden-idle: process started with --hidden, left idle for >=5 seconds
#   2. hidden-active: process kept hidden while queries are posted to it
#
# Prints a Markdown table with working set, private bytes, and idle CPU percent.
#
# Usage:
#   powershell -File apps/search/scripts/measure.ps1
#
# The script builds the release binary first (same target dir as gui-bench),
# then spawns the process with a temp config and LYFE_SEARCH_HISTORY in temp
# so the real user profile is untouched.

[CmdletBinding()]
param(
    [string]$CargoTargetDir = 'D:\LyfeOS\build\cargo-target-b',
    [int]$IdleSeconds = 6,
    [int]$ActiveSeconds = 4,
    [int]$SampleIntervalMs = 500
)

$ErrorActionPreference = 'Stop'
$script:RepoRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSCommandPath)))
$script:AppDir = Join-Path $script:RepoRoot 'apps\search'

function Write-Info([string]$msg) { Write-Host "[measure] $msg" -ForegroundColor Cyan }

# ---------------------------------------------------------------------------
# 1. Build the release binary
# ---------------------------------------------------------------------------
Write-Info "Building release binary..."
$env:CARGO_TARGET_DIR = $CargoTargetDir
$env:CARGO_INCREMENTAL = '0'
Push-Location $script:AppDir
try {
    $prevErrorAction = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $buildOutput = & cargo build --release 2>&1
    $ErrorActionPreference = $prevErrorAction
    if ($LASTEXITCODE -ne 0) {
        Write-Error "cargo build --release failed:`n$buildOutput"
        exit 1
    }
} finally {
    Pop-Location
}
$exe = Join-Path $CargoTargetDir 'release\lyfe-search.exe'
if (-not (Test-Path $exe)) {
    Write-Error "Expected binary not found at $exe"
    exit 1
}
Write-Info "Binary: $exe"

# ---------------------------------------------------------------------------
# 2. Temp workspace
# ---------------------------------------------------------------------------
$work = Join-Path $env:TEMP ("lyfe-search-measure-" + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $work -Force

$tree = Join-Path $work 'tree'
$null = New-Item -ItemType Directory -Path $tree -Force
1..30 | ForEach-Object {
    $null = New-Item -ItemType File -Path (Join-Path $tree "file-$_.txt") -Force
}

$configPath = Join-Path $work 'config.txt'
@"
tray=0
hide_on_blur=0
show_on_start=0
recent=0
file_roots=$tree
scan_budget_ms=200
"@ | Set-Content -Path $configPath -Encoding ASCII

$historyPath = Join-Path $work 'history.txt'
$env:LYFE_SEARCH_HISTORY = $historyPath

# ---------------------------------------------------------------------------
# 3. Helper: sample a process over a duration
# ---------------------------------------------------------------------------
function Sample-Process {
    param(
        [System.Diagnostics.Process]$Proc,
        [int]$DurationSeconds,
        [int]$IntervalMs
    )
    $samples = @()
    $cpuStart = 0.0
    $cpuEnd = 0.0
    try { $cpuStart = $Proc.TotalProcessorTime.TotalMilliseconds } catch {}
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.Elapsed.TotalSeconds -lt $DurationSeconds) {
        if ($Proc.HasExited) { break }
        try {
            $Proc.Refresh()
            $cpuEnd = $Proc.TotalProcessorTime.TotalMilliseconds
        } catch {}
        $samples += [PSCustomObject]@{
            WorkingSet64       = $Proc.WorkingSet64
            PrivateMemorySize64 = $Proc.PrivateMemorySize64
            Timestamp          = $sw.Elapsed.TotalSeconds
        }
        Start-Sleep -Milliseconds $IntervalMs
    }
    $sw.Stop()
    if ($cpuEnd -lt $cpuStart) { $cpuEnd = $cpuStart }
    $wallMs = $sw.Elapsed.TotalMilliseconds
    $cpuPercent = if ($wallMs -gt 0) { ($cpuEnd - $cpuStart) / $wallMs * 100 } else { 0 }

    $wsValues = $samples | ForEach-Object { $_.WorkingSet64 }
    $privValues = $samples | ForEach-Object { $_.PrivateMemorySize64 }

    return [PSCustomObject]@{
        WorkingSetAvgMB  = [math]::Round(($wsValues | Measure-Object -Average).Average / 1MB, 2)
        WorkingSetMaxMB  = [math]::Round(($wsValues | Measure-Object -Maximum).Maximum / 1MB, 2)
        PrivateAvgMB     = [math]::Round(($privValues | Measure-Object -Average).Average / 1MB, 2)
        PrivateMaxMB     = [math]::Round(($privValues | Measure-Object -Maximum).Maximum / 1MB, 2)
        CpuPercent       = [math]::Round($cpuPercent, 2)
        SampleCount      = $samples.Count
        DurationSeconds  = [math]::Round($sw.Elapsed.TotalSeconds, 1)
    }
}

# ---------------------------------------------------------------------------
# 4. Scenario A: hidden-idle (>=5 s)
# ---------------------------------------------------------------------------
Write-Info "Scenario A: hidden-idle for $IdleSeconds seconds..."
$logIdle = Join-Path $work 'idle.log'
$procIdle = Start-Process -FilePath $exe -ArgumentList @(
    '--hidden',
    '--dry-run',
    '--no-everything',
    '--config', $configPath,
    '--log', $logIdle
) -NoNewWindow -PassThru

Start-Sleep -Seconds 1  # let it initialise
$procIdle.Refresh()
$idleResult = Sample-Process -Proc $procIdle -DurationSeconds $IdleSeconds -IntervalMs $SampleIntervalMs

# Stop the idle process.
try { $procIdle.Kill() } catch {}
Wait-Process -Id $procIdle.Id -ErrorAction SilentlyContinue
Write-Info "Idle process stopped."

# ---------------------------------------------------------------------------
# 5. Scenario B: visible with active query
# ---------------------------------------------------------------------------
Write-Info "Scenario B: hidden + active query for $ActiveSeconds seconds..."
$logActive = Join-Path $work 'active.log'
$scriptPath = Join-Path $work 'active-script.txt'
@"
wait 300
type display
wait 200
type report
wait 200
latency
wait $($ActiveSeconds * 1000)
quit
"@ | Set-Content -Path $scriptPath -Encoding ASCII

$procActive = Start-Process -FilePath $exe -ArgumentList @(
    '--hidden',
    '--dry-run',
    '--no-everything',
    '--config', $configPath,
    '--test-script', $scriptPath,
    '--log', $logActive
) -NoNewWindow -PassThru

Start-Sleep -Seconds 1  # let the window appear and the script start typing
$procActive.Refresh()
$activeResult = Sample-Process -Proc $procActive -DurationSeconds $ActiveSeconds -IntervalMs $SampleIntervalMs

Wait-Process -Id $procActive.Id -ErrorAction SilentlyContinue
Write-Info "Active process exited."

# ---------------------------------------------------------------------------
# 6. Emit Markdown table
# ---------------------------------------------------------------------------
$out = New-Object System.Collections.Generic.List[string]
$pipe = [char]124

$out.Add('')
$out.Add('## Process memory and CPU (lyfe-search release)')
$out.Add('')
$out.Add('Machine: Windows 11 Pro, Ryzen 5 9600X, 16 GB RAM')
$out.Add("Samples taken every $SampleIntervalMs ms.")
$out.Add('')
$out.Add("${pipe} Scenario ${pipe} Duration ${pipe} Samples ${pipe} WorkingSet avg ${pipe} WorkingSet max ${pipe} Private avg ${pipe} Private max ${pipe} CPU % ${pipe}")
$out.Add("${pipe}---${pipe}---:${pipe}---:${pipe}---:${pipe}---:${pipe}---:${pipe}---:${pipe}---:${pipe}---:${pipe}")
$out.Add("${pipe} Hidden idle ${pipe} $($idleResult.DurationSeconds)s ${pipe} $($idleResult.SampleCount) ${pipe} $($idleResult.WorkingSetAvgMB) MB ${pipe} $($idleResult.WorkingSetMaxMB) MB ${pipe} $($idleResult.PrivateAvgMB) MB ${pipe} $($idleResult.PrivateMaxMB) MB ${pipe} $($idleResult.CpuPercent) ${pipe}")
$out.Add("${pipe} Hidden + active query ${pipe} $($activeResult.DurationSeconds)s ${pipe} $($activeResult.SampleCount) ${pipe} $($activeResult.WorkingSetAvgMB) MB ${pipe} $($activeResult.WorkingSetMaxMB) MB ${pipe} $($activeResult.PrivateAvgMB) MB ${pipe} $($activeResult.PrivateMaxMB) MB ${pipe} $($activeResult.CpuPercent) ${pipe}")
$out.Add('')

$out | ForEach-Object { Write-Output $_ }

# Also dump the active log's LATENCY line for cross-reference.
if (Test-Path $logActive) {
    $latencyLine = Get-Content -Path $logActive | Where-Object { $_ -match '^LATENCY ' }
    if ($latencyLine) {
        Write-Output "Active-run log: $latencyLine"
        Write-Output ""
    }
}

# ---------------------------------------------------------------------------
# 7. Cleanup
# ---------------------------------------------------------------------------
Remove-Item -Path $work -Recurse -Force -ErrorAction SilentlyContinue
Write-Info "Cleaned up $work"
