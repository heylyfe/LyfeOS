# Automated GUI stress/smoke test for the Explorer candidate.
# Creates a synthetic fixture, drives real window messages (no OCR), checks the
# address bar after navigation, resizes, toggles views and measures UI message
# responsiveness. Runs under whatever CPU contention the machine has.
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [int]$Iterations = 200,
    [int]$TimeoutMs = 2000
)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class Gui {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", SetLastError=true)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hwnd, int x, int y, int width, int height, bool repaint);
  public static IntPtr Find(uint target) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == target) { var sb = new StringBuilder(256); GetWindowTextW(h, sb, 256); if (sb.Length > 0) { found = h; return false; } }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr SendMessageText(IntPtr h, uint m, IntPtr w, string l);
  public static string Text(IntPtr h) { var sb = new StringBuilder(2048); SendMessage(h, 0x000D, (IntPtr)2048, sb); return sb.ToString(); }
}
"@
$fixture = Join-Path $env:TEMP ("lyfe-stress-" + $PID)
if (Test-Path $fixture) { Remove-Item $fixture -Recurse -Force }
$sub = Join-Path $fixture 'aaa'
New-Item -ItemType Directory -Force $sub | Out-Null
1..40 | ForEach-Object { Set-Content (Join-Path $fixture ("file{0:D2}.txt" -f $_)) ("x" * ($_ * 10)) }
1..30 | ForEach-Object { Set-Content (Join-Path $sub ("inner{0:D2}.bin" -f $_)) ("y" * ($_ * 20)) }
New-Item -ItemType Directory -Force (Join-Path $fixture 'bbb') | Out-Null

$env:LYFE_EXPLORER_STATE = Join-Path $env:TEMP ("lyfe-stress-state-" + $PID + ".txt")
$p = Start-Process $Exe -ArgumentList @("`"$fixture`"", '--no-session') -PassThru
$fail = $null
$lat = New-Object System.Collections.Generic.List[double]
try {
    $hwnd = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(10)
    while ($hwnd -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 200
        $hwnd = [Gui]::Find([uint32]$p.Id)
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw 'window not found' }
    # The window exists before the message loop starts (cache load + initial
    # listing happen first). Wait until it answers before asserting responsiveness.
    $ready = $false
    for ($i = 0; $i -lt 40 -and -not $ready; $i++) {
        $res = [IntPtr]::Zero
        if ([Gui]::SendMessageTimeout($hwnd, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, 2000, [ref]$res) -ne [IntPtr]::Zero) { $ready = $true }
        else { Start-Sleep -Milliseconds 500 }
    }
    if (-not $ready) { throw 'window never became responsive during startup' }
    $addr = [Gui]::GetDlgItem($hwnd, 100)
    $filter = [Gui]::GetDlgItem($hwnd, 102) # placeholder, not used
    if ($addr -eq [IntPtr]::Zero) { throw 'address edit not found' }

    function Click-At([int]$x, [int]$y, [bool]$double) {
        $lp = [IntPtr](($x -band 0xFFFF) -bor (($y -band 0xFFFF) -shl 16))
        [void][Gui]::PostMessage($hwnd, 0x0201, [IntPtr]::Zero, $lp)
        if ($double) { [void][Gui]::PostMessage($hwnd, 0x0203, [IntPtr]::Zero, $lp) }
    }
    function Press([int]$vk) { [void][Gui]::PostMessage($hwnd, 0x0100, [IntPtr]$vk, [IntPtr]::Zero) }
    function Probe([string]$where) {
        $res = [IntPtr]::Zero
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $ok = [Gui]::SendMessageTimeout($hwnd, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, [uint32]$TimeoutMs, [ref]$res)
        $sw.Stop()
        $lat.Add($sw.Elapsed.TotalMilliseconds)
        if ($ok -eq [IntPtr]::Zero) { throw "HANG at $where (no WM_NULL answer in $TimeoutMs ms)" }
    }

    Probe 'startup'
    $first = ''
    for ($i = 0; $i -lt 10 -and [string]::IsNullOrEmpty($first); $i++) {
        Start-Sleep -Milliseconds 300
        $first = [Gui]::Text($addr)
    }
    if (-not $first.ToLower().Contains('lyfe-stress-')) { throw "address not at fixture: '$first'" }

    # Double-click the first row (aaa sorts before files) and verify navigation.
    Click-At 420 196 $true
    Start-Sleep -Milliseconds 700
    Probe 'double-click navigation'
    $after = [Gui]::Text($addr)
    if (-not $after.ToLower().EndsWith('aaa')) { throw "double-click did not enter aaa: $after" }

    # Up button.
    Click-At 96 52 $false
    Start-Sleep -Milliseconds 500
    Probe 'up button'
    if (-not ([Gui]::Text($addr)).ToLower().Contains('lyfe-stress-')) { throw "up did not return to fixture: $([Gui]::Text($addr))" }

    # Rename through F2 + address bar + Go: the rename and focus are queued
    # outside the App lock.
    Press 0x71
    Start-Sleep -Milliseconds 300
    Probe 'rename focus'
    [void][Gui]::SendMessageText($addr, 0x000C, [IntPtr]::Zero, 'aaa-renamed')
    Click-At 1125 52 $false
    Start-Sleep -Milliseconds 800
    Probe 'rename go'
    if (-not (Test-Path (Join-Path $fixture 'aaa-renamed'))) { throw 'rename did not apply' }

    # Slow/unavailable path: start a non-routable UNC navigation, immediately
    # navigate back, and keep probing. The worker may block; the UI must not.
    [void][Gui]::SendMessageText($addr, 0x000C, [IntPtr]::Zero, '\\192.0.2.1\share')
    Click-At 1125 52 $false
    Start-Sleep -Milliseconds 200
    [void][Gui]::SendMessageText($addr, 0x000C, [IntPtr]::Zero, $fixture)
    Click-At 1125 52 $false
    for ($i = 0; $i -lt 10; $i++) {
        Start-Sleep -Milliseconds 200
        Probe "slow path $i"
    }
    if (-not ([Gui]::Text($addr)).ToLower().Contains('lyfe-stress-')) { throw "stale slow-path result applied: $([Gui]::Text($addr))" }

    # Storage/icon toggles.
    Press 0x73; Start-Sleep -Milliseconds 150; Probe 'view toggle 1'
    Press 0x73; Start-Sleep -Milliseconds 150; Probe 'view toggle 2'
    Press 0x72; Start-Sleep -Milliseconds 150; Probe 'preview toggle'

    # Resize.
    [void][Gui]::MoveWindow($hwnd, 100, 100, 1200, 760, $true); Start-Sleep -Milliseconds 300; Probe 'resize small'
    [void][Gui]::MoveWindow($hwnd, 100, 100, 1500, 950, $true); Start-Sleep -Milliseconds 300; Probe 'resize large'

    $keys = @(9, 0x72, 0x73, 0x26, 0x28, 8, 13, 27)
    $rand = [Random]::new(1234)
    for ($i = 0; $i -lt $Iterations; $i++) {
        $kind = $rand.Next(0, 100)
        if ($kind -lt 55) {
            Press $keys[$rand.Next(0, $keys.Count)]
        } elseif ($kind -lt 85) {
            Click-At ($rand.Next(260, 900)) ($rand.Next(190, 700)) ($rand.Next(0, 100) -lt 10)
        } elseif ($kind -lt 95) {
            Click-At ($rand.Next(30, 180)) ($rand.Next(160, 520)) $false
        } else {
            [void][Gui]::MoveWindow($hwnd, 100, 100, $rand.Next(1000, 1520), $rand.Next(700, 980), $true)
        }
        if ($i % 5 -eq 0) { Probe "iteration $i" }
        Start-Sleep -Milliseconds 5
    }
    Probe 'final'
    "PASS: $Iterations events; max response {0:N1} ms, median {1:N1} ms" -f ($lat | Measure-Object -Maximum).Maximum, ($lat | Sort-Object)[[int]($lat.Count / 2)]
} catch {
    $fail = $_
} finally {
    if (-not $p.HasExited) {
        $null = $p.CloseMainWindow()
        if (-not $p.WaitForExit(3000)) { $p.Kill() }
    }
    Remove-Item $fixture -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $env:LYFE_EXPLORER_STATE -ErrorAction SilentlyContinue
}
if ($fail) { "FAIL: $fail"; exit 1 }
