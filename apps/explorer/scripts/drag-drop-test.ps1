# Real GUI drag/drop test: drags a file onto a folder row, confirms the
# operation dialog, and verifies the copy. Synthetic fixture only.
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [int]$TimeoutMs = 3000
)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class Drag {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", SetLastError=true)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);
  public static IntPtr FindMain(uint target) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == target) { var sb = new StringBuilder(256); GetWindowTextW(h, sb, 256); if (sb.Length > 0) { found = h; return false; } }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static IntPtr FindClass(uint target, string cls) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == target) { var sb = new StringBuilder(256); GetClassNameW(h, sb, 256); if (sb.ToString() == cls) { found = h; return false; } }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
"@
$fixture = Join-Path $env:TEMP ("lyfe-drag-" + $PID)
if (Test-Path $fixture) { Remove-Item $fixture -Recurse -Force }
New-Item -ItemType Directory -Force (Join-Path $fixture 'target') | Out-Null
Set-Content (Join-Path $fixture 'dropme.txt') 'dragged content'
$env:LYFE_EXPLORER_STATE = Join-Path $env:TEMP ("lyfe-drag-state-" + $PID + ".txt")
$p = Start-Process $Exe -ArgumentList @("`"$fixture`"", '--no-session') -PassThru
$fail = $null
try {
    $hwnd = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(10)
    while ($hwnd -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250
        $hwnd = [Drag]::FindMain([uint32]$p.Id)
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw 'window not found' }
    $ready = $false
    for ($i = 0; $i -lt 30 -and -not $ready; $i++) {
        $res = [IntPtr]::Zero
        if ([Drag]::SendMessageTimeout($hwnd, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, 2000, [ref]$res) -ne [IntPtr]::Zero) { $ready = $true } else { Start-Sleep -Milliseconds 400 }
    }
    if (-not $ready) { throw 'window did not become responsive' }
    $lp = { param($x, $y) [IntPtr](($x -band 0xFFFF) -bor (($y -band 0xFFFF) -shl 16)) }
    # Row geometry at 96 DPI: content top 110 + pane header 28 + columns 19 +
    # group header 26 => row 0 at 183, row 1 at 209 (26 px rows).
    [void][Drag]::PostMessage($hwnd, 0x0201, [IntPtr]::Zero, (& $lp 400 220)) # down on dropme.txt
    Start-Sleep -Milliseconds 150
    [void][Drag]::PostMessage($hwnd, 0x0200, [IntPtr]1, (& $lp 400 195))    # move (MK_LBUTTON) over target
    Start-Sleep -Milliseconds 150
    [void][Drag]::PostMessage($hwnd, 0x0202, [IntPtr]::Zero, (& $lp 400 195)) # drop
    Start-Sleep -Milliseconds 600
    $dlg = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(5)
    while ($dlg -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        $dlg = [Drag]::FindClass([uint32]$p.Id, '#32770')
        if ($dlg -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 200 }
    }
    if ($dlg -eq [IntPtr]::Zero) { throw 'confirmation dialog did not appear' }
    [void][Drag]::PostMessage($dlg, 0x0111, [IntPtr]6, [IntPtr]::Zero) # WM_COMMAND IDYES
    Start-Sleep -Seconds 2
    $res = [IntPtr]::Zero
    $ok = [Drag]::SendMessageTimeout($hwnd, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, [uint32]$TimeoutMs, [ref]$res)
    if ($ok -eq [IntPtr]::Zero) { throw 'window hung after drag/drop' }
    $copied = Join-Path $fixture 'target\dropme.txt'
    if (-not (Test-Path $copied)) { throw "drop did not copy: $copied missing" }
    if ((Get-Content $copied -Raw).Trim() -ne 'dragged content') { throw 'copied content mismatch' }
    'PASS: drag/drop copied dropme.txt into target and the window stayed responsive.'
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
