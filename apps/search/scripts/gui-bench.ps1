# gui-bench.ps1 - GUI latency benchmark for lyfe-search
#
# Builds the release binary, drives the real window through a scripted
# scenario (representative queries typed character by character), calls the
# `latency` test-script command, then parses the log's STARTUP/SHOW/LATENCY/
# FILES lines into a Markdown summary on stdout.
#
# Usage:
#   powershell -File apps/search/scripts/gui-bench.ps1
#
# Environment:
#   Uses a temp config (tray=0, hide_on_blur=0, recent=0, file_roots pointing
#   at a small temp tree, scan_budget_ms=200) and LYFE_SEARCH_HISTORY in temp
#   so the real user profile is never touched. Runs with --hidden --dry-run
#   --no-everything.

[CmdletBinding()]
param(
    [string]$CargoTargetDir = 'D:\LyfeOS\build\cargo-target-b',
    [int]$CharDelayMs = 30,
    [int]$QuerySettleMs = 150
)

$ErrorActionPreference = 'Stop'
$script:RepoRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSCommandPath)))
$script:AppDir = Join-Path $script:RepoRoot 'apps\search'

function Write-Info([string]$msg) { Write-Host "[gui-bench] $msg" -ForegroundColor Cyan }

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
# 2. Set up temp workspace: config, file tree, history, script, log
# ---------------------------------------------------------------------------
$work = Join-Path $env:TEMP ("lyfe-search-gui-bench-" + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $work -Force

# Small temp file tree for the bounded file scan provider.
$tree = Join-Path $work 'tree'
$null = New-Item -ItemType Directory -Path (Join-Path $tree 'documents') -Force
$null = New-Item -ItemType Directory -Path (Join-Path $tree 'photos') -Force
$null = New-Item -ItemType Directory -Path (Join-Path $tree 'projects') -Force
1..20 | ForEach-Object {
    $null = New-Item -ItemType File -Path (Join-Path $tree "documents\report-$_.txt") -Force
    $null = New-Item -ItemType File -Path (Join-Path $tree "photos\cat-$_.png") -Force
    $null = New-Item -ItemType File -Path (Join-Path $tree "projects\budget-$_.pdf") -Force
}
# A few extra files at the root.
@('notes.txt', 'todo.md', 'invoice-2024.pdf') | ForEach-Object {
    $null = New-Item -ItemType File -Path (Join-Path $tree $_) -Force
}

# Temp config: no tray, no hide-on-blur, no recent items, small file tree.
$configPath = Join-Path $work 'config.txt'
@"
tray=0
hide_on_blur=0
show_on_start=1
recent=0
file_roots=$tree
scan_budget_ms=200
scan_max_results=40
result_limit=40
"@ | Set-Content -Path $configPath -Encoding ASCII

$historyPath = Join-Path $work 'history.txt'
$scriptPath = Join-Path $work 'script.txt'
$logPath = Join-Path $work 'log.txt'

# ---------------------------------------------------------------------------
# 3. Generate the GUI test script
# ---------------------------------------------------------------------------
# Representative queries typed character by character with short waits.
# After each query settles we give the paint loop time to record latency.
$queries = @(
    'chr',       # short prefix -> app match (chrome)
    'display',   # settings match
    'report',    # file match in temp tree
    'budget',    # file match (pdf)
    'zzz',       # no-match query
    'power'      # app match (powershell)
)

$sb = New-Object System.Text.StringBuilder
$null = $sb.AppendLine('# gui-bench generated script')
$null = $sb.AppendLine('wait 300')   # let the window appear and settle

foreach ($q in $queries) {
    # Type each character with a short wait to simulate real typing and to
    # give the EN_CHANGE -> search -> paint pipeline time to record latency.
    foreach ($ch in $q.ToCharArray()) {
        $null = $sb.AppendLine("type $ch")
        $null = $sb.AppendLine("wait $CharDelayMs")
    }
    $null = $sb.AppendLine("wait $QuerySettleMs")
    # Clear the field for the next query: select-all + backspace via keys.
    # The `type` command appends; use key presses to clear.
    # We send Escape which clears the edit when it has focus and text present.
    $null = $sb.AppendLine('key esc')
    $null = $sb.AppendLine("wait 80")
}

# Final latency report and a file-scan status line.
$null = $sb.AppendLine('latency')
$null = $sb.AppendLine('dump')
$null = $sb.AppendLine('quit')

$sb.ToString() | Set-Content -Path $scriptPath -Encoding ASCII
Write-Info "Script written to $scriptPath"

# ---------------------------------------------------------------------------
# 4. Run the benchmark
# ---------------------------------------------------------------------------
Write-Info "Running GUI benchmark..."
$env:LYFE_SEARCH_HISTORY = $historyPath

$argList = @(
    '--hidden',
    '--dry-run',
    '--no-everything',
    '--config', $configPath,
    '--test-script', $scriptPath,
    '--log', $logPath
)

$proc = Start-Process -FilePath $exe -ArgumentList $argList -NoNewWindow -PassThru -Wait
$exitCode = $proc.ExitCode
Write-Info "Process exited with code $exitCode"

# ---------------------------------------------------------------------------
# 5. Parse the log into a Markdown summary
# ---------------------------------------------------------------------------
if (-not (Test-Path $logPath)) {
    Write-Error "Log file not found at $logPath"
    exit 1
}

$logLines = Get-Content -Path $logPath

$startup = $null
$show = $null
$latency = $null
$filesLines = @()

foreach ($line in $logLines) {
    if ($line -match '^STARTUP app-init (\d+) ms') {
        $startup = [int]$Matches[1]
    } elseif ($line -match '^SHOW (\d+) ms') {
        $show = [int]$Matches[1]
    } elseif ($line -match '^LATENCY n=(\d+) p50=(\d+)ms p95=(\d+)ms max=(\d+)ms last_file=(\d+)ms scanned=(\d+)') {
        $latency = @{
            n          = [int]$Matches[1]
            p50        = [int]$Matches[2]
            p95        = [int]$Matches[3]
            max        = [int]$Matches[4]
            last_file  = [int]$Matches[5]
            scanned    = [int]$Matches[6]
        }
    } elseif ($line -match '^FILES (\S+) (\S+) scanned=(\d+) elapsed=(\d+)ms') {
        $filesLines += @{
            source   = $Matches[1]
            status   = $Matches[2]
            scanned  = [int]$Matches[3]
            elapsed  = [int]$Matches[4]
        }
    }
}

# Count PASS/FAIL for context.
$passCount = ($logLines | Where-Object { $_ -match '^PASS ' }).Count
$failCount = ($logLines | Where-Object { $_ -match '^FAIL ' }).Count

# ---------------------------------------------------------------------------
# 6. Emit Markdown summary
# ---------------------------------------------------------------------------
# Build output lines as an array to avoid pipe-character parsing issues.
$out = New-Object System.Collections.Generic.List[string]
$pipe = [char]124

$out.Add('')
$out.Add('## GUI benchmark (lyfe-search release, scripted driver)')
$out.Add('')
$out.Add('Machine: Windows 11 Pro, Ryzen 5 9600X, 16 GB RAM')
$out.Add("Binary: $exe")
$out.Add("Exit code: $exitCode ; script assertions: $passCount passed, $failCount failed")
$out.Add('')
$out.Add("${pipe} Metric ${pipe} Value ${pipe}")
$out.Add("${pipe}---${pipe}---:${pipe}")
if ($null -ne $startup) { $out.Add("${pipe} Startup (app-init) ${pipe} ${startup} ms ${pipe}") }
if ($null -ne $show)    { $out.Add("${pipe} Time to first SHOW ${pipe} ${show} ms ${pipe}") }
if ($null -ne $latency) {
    $out.Add("${pipe} Query latency samples (n) ${pipe} $($latency.n) ${pipe}")
    $out.Add("${pipe} Query latency p50 ${pipe} $($latency.p50) ms ${pipe}")
    $out.Add("${pipe} Query latency p95 ${pipe} $($latency.p95) ms ${pipe}")
    $out.Add("${pipe} Query latency max ${pipe} $($latency.max) ms ${pipe}")
    $out.Add("${pipe} Last file-search elapsed ${pipe} $($latency.last_file) ms ${pipe}")
    $out.Add("${pipe} Last file-search scanned ${pipe} $($latency.scanned) entries ${pipe}")
}
$out.Add('')

if ($filesLines.Count -gt 0) {
    $out.Add('### File-scan provider results')
    $out.Add('')
    $out.Add("${pipe} Source ${pipe} Status ${pipe} Scanned ${pipe} Elapsed ${pipe}")
    $out.Add("${pipe}---${pipe}---${pipe}---:${pipe}---:${pipe}")
    foreach ($f in $filesLines) {
        $out.Add("${pipe} $($f.source) ${pipe} $($f.status) ${pipe} $($f.scanned) ${pipe} $($f.elapsed) ms ${pipe}")
    }
    $out.Add('')
}

$out.Add('### Raw log')
$out.Add('```')
foreach ($line in $logLines) { $out.Add($line) }
$out.Add('```')
$out.Add('')

$out | ForEach-Object { Write-Output $_ }

# ---------------------------------------------------------------------------
# 7. Cleanup
# ---------------------------------------------------------------------------
Remove-Item -Path $work -Recurse -Force -ErrorAction SilentlyContinue
Write-Info "Cleaned up $work"

if ($failCount -gt 0 -or $exitCode -ne 0) {
    Write-Warning "Benchmark completed with failures (exit=$exitCode, fails=$failCount). See raw log above."
    exit 1
}
