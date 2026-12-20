# Reproduces the Explorer "Not Responding" hang deterministically:
# 1. put text in the search/filter box (an EN_CHANGE notification),
# 2. press Tab to switch the active pane, which re-syncs the filter edit while
#    the UI thread holds the App lock.
# If the window stops answering WM_NULL within 1 s, the hang is reproduced.
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Path = 'C:\Program Files',
    [int]$WaitMs = 10000
)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class HangProbe {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", SetLastError=true)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);
  public static IntPtr Find(uint target) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == target) { var sb = new StringBuilder(256); GetWindowTextW(h, sb, 256); if (sb.Length > 0) { found = h; return false; } }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
"@
$p = Start-Process $Exe -ArgumentList @("`"$Path`"", '--no-session') -PassThru
try {
    $hwnd = [IntPtr]::Zero
    $deadline = (Get-Date).AddMilliseconds($WaitMs)
    while ($hwnd -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250
        $hwnd = [HangProbe]::Find([uint32]$p.Id)
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw 'main window not found' }
    $filter = [HangProbe]::GetDlgItem($hwnd, 101)
    if ($filter -eq [IntPtr]::Zero) { throw 'filter edit not found' }
    [void][HangProbe]::SendMessage($filter, 0x000C, [IntPtr]::Zero, 'xyz')  # WM_SETTEXT
    Start-Sleep -Milliseconds 300
    [void][HangProbe]::PostMessage($hwnd, 0x0100, [IntPtr]9, [IntPtr]::Zero)  # WM_KEYDOWN VK_TAB
    Start-Sleep -Milliseconds 1200
    $result = [IntPtr]::Zero
    $ok = [HangProbe]::SendMessageTimeout($hwnd, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, 1000, [ref]$result)
    if ($ok -eq [IntPtr]::Zero) {
        'HANG REPRODUCED: the UI thread did not answer WM_NULL within 1 s after filter change + Tab.'
    } else {
        'No hang: the window answered WM_NULL.'
    }
} finally {
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
}
