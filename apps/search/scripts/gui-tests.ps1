# gui-tests.ps1 - Run the full LyfeOS Search test suite.
#
# Usage:
#   powershell -File apps/search/scripts/gui-tests.ps1
#
# The launcher is a single-instance app in normal use; scripted test runs get
# their own per-process instance name, but the suite is still run serially for
# stable timing. This script runs the entire suite (library unit tests,
# integration tests, and the end-to-end GUI tests) and fails on any nonzero
# exit code.
#
# Environment:
#   CARGO_TARGET_DIR  build output directory (default: D:\LyfeOS\build\cargo-target-c)
#   CARGO_INCREMENTAL set to 0 for reproducible, non-incremental builds

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$env:CARGO_TARGET_DIR = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'D:\LyfeOS\build\cargo-target-c' }
$env:CARGO_INCREMENTAL = '0'

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$appDir = Split-Path -Parent $scriptDir

Write-Host "== LyfeOS Search test suite ==" -ForegroundColor Cyan
Write-Host "  app dir:     $appDir"
Write-Host "  target dir:  $env:CARGO_TARGET_DIR"
Write-Host "  threads:     1 (stable timing)"
Write-Host ""

Push-Location $appDir
try {
    # Run the full suite serially. The GUI tests spawn the real lyfe-search.exe
    # and drive it through scripted scenarios; they must not run in parallel
    # because of the session-wide single-instance mutex.
    # Temporarily relax ErrorActionPreference so cargo's stderr (progress
    # lines like "Compiling...") is not treated as a terminating error.
    $savedEA = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $output = & cargo test -- --test-threads=1 2>&1
    $exitCode = $LASTEXITCODE
    $ErrorActionPreference = $savedEA

    # Print cargo output
    $output | ForEach-Object { Write-Host $_ }

    Write-Host ""
    if ($exitCode -eq 0) {
        Write-Host "PASS: all tests succeeded (exit $exitCode)" -ForegroundColor Green
    } else {
        Write-Host "FAIL: cargo test exited with code $exitCode" -ForegroundColor Red
    }

    exit $exitCode
} finally {
    Pop-Location
}
