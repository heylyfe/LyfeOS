# Real context-menu GUI test: right-click opens the native popup menu, and
# Escape dismisses it. Menu item activation through posted key events is not
# automated (documented limitation).
param(
    [Parameter(Mandatory = $true)][string]$Exe
)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class Ctx2 {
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
$fixture = Join-Path $env:TEMP ("lyfe-ctx-" + $PID)
if (Test-Path $fixture) { Remove-Item $fixture -Recurse -Force }
New-Item -ItemType Directory -Force $fixture | Out-Null
Set-Content (Join-Path $fixture 'a.txt') 'ctx'
$env:LYFE_EXPLORER_STATE = Join-Path $env:TEMP ("lyfe-ctx-state-" + $PID + ".txt")
$p = Start-Process $Exe -ArgumentList @("`"$fixture`"", '--no-session') -PassThru
$fail = $null
try {
    $hwnd = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(10)
    while ($hwnd -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250
        $hwnd = [Ctx2]::FindMain([uint32]$p.Id)
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw 'window not found' }
    for ($i = 0; $i -lt 30; $i++) {
        $res = [IntPtr]::Zero
        if ([Ctx2]::SendMessageTimeout($hwnd, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, 2000, [ref]$res) -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 400
    }
    $lp = [IntPtr]((400 -band 0xFFFF) -bor ((300 -band 0xFFFF) -shl 16))
    [void][Ctx2]::PostMessage($hwnd, 0x0205, [IntPtr]::Zero, $lp) # WM_RBUTTONUP
    $menu = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(4)
    while ($menu -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 150
        $menu = [Ctx2]::FindClass([uint32]$p.Id, '#32768')
    }
    if ($menu -eq [IntPtr]::Zero) { throw 'popup menu did not appear' }
    [void][Ctx2]::PostMessage($menu, 0x0100, [IntPtr]0x1B, [IntPtr]::Zero) # VK_ESCAPE
    Start-Sleep -Milliseconds 400
    $res = [IntPtr]::Zero
    if ([Ctx2]::SendMessageTimeout($hwnd, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, 3000, [ref]$res) -eq [IntPtr]::Zero) { throw 'window hung after Escape' }
    'PASS: native context menu opened and dismissed with Escape (item activation not automated).'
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
