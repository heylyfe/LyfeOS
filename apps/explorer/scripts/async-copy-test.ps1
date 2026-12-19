# Real GUI test for the async copy/move engine wiring: selects files with the
# mouse, copies via Ctrl+C/Ctrl+V (real Ctrl state via keybd_event), confirms
# the modal dialog, measures UI responsiveness DURING the copy, then verifies
# Ctrl+Z undo and Escape cancellation. Synthetic fixture on D: only.
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [int]$TimeoutMs = 2000,
    [long]$BigSize = 134217728 # 128 MiB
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
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", SetLastError=true)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr SendMessageText(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, IntPtr extra);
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
  public static string Text(IntPtr h) { var sb = new StringBuilder(2048); SendMessage(h, 0x000D, (IntPtr)2048, sb); return sb.ToString(); }
}
"@

$root = "D:\LyfeOS\workers"
if (-not (Test-Path $root)) { New-Item -ItemType Directory -Force $root | Out-Null }
$fixture = Join-Path $root ("guitest-" + $PID)
$src = Join-Path $fixture 'src'
$dst = Join-Path $src 'dest'
if (Test-Path $fixture) { Remove-Item $fixture -Recurse -Force }
New-Item -ItemType Directory -Force $dst | Out-Null
Set-Content (Join-Path $src 'b_small.txt') 'small content'
$big = Join-Path $src 'a_big.bin'
& fsutil file createnew $big $BigSize | Out-Null
if (-not (Test-Path $big)) { throw "fsutil failed to create the big fixture file" }

$env:LYFE_EXPLORER_STATE = Join-Path $env:TEMP ("lyfe-async-state-" + $PID + ".txt")
# The undo journal lives next to the state file (fixed name); clear it so this
# run does not inherit records from earlier runs.
Remove-Item (Join-Path $env:TEMP 'undo.jsonl') -ErrorAction SilentlyContinue
$p = Start-Process $Exe -ArgumentList @("`"$src`"", '--no-session') -PassThru
$fail = $null
try {
    $hwnd = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(10)
    while ($hwnd -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250
        $hwnd = [Gui]::FindMain([uint32]$p.Id)
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw 'window not found' }
    $ready = $false
    for ($i = 0; $i -lt 30 -and -not $ready; $i++) {
        $res = [IntPtr]::Zero
        if ([Gui]::SendMessageTimeout($hwnd, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, 2000, [ref]$res) -ne [IntPtr]::Zero) { $ready = $true } else { Start-Sleep -Milliseconds 400 }
    }
    if (-not $ready) { throw 'window did not become responsive' }
    $addr = [Gui]::GetDlgItem($hwnd, 100)
    if ($addr -eq [IntPtr]::Zero) { throw 'address edit not found' }

    $lp = { param($x, $y) [IntPtr](($x -band 0xFFFF) -bor (($y -band 0xFFFF) -shl 16)) }
    function Click-At([int]$x, [int]$y, [bool]$double, [int]$wk) {
        $l = & $lp $x $y
        [void][Gui]::PostMessage($hwnd, 0x0201, [IntPtr]$wk, $l)
        [void][Gui]::PostMessage($hwnd, 0x0202, [IntPtr]$wk, $l)
        if ($double) {
            [void][Gui]::PostMessage($hwnd, 0x0203, [IntPtr]$wk, $l)
            [void][Gui]::PostMessage($hwnd, 0x0202, [IntPtr]$wk, $l)
        }
    }
    function Ctrl-Click-At([int]$x, [int]$y) {
        # The app reads real GetKeyState(VK_CONTROL) for row clicks, so hold
        # a synthesized real Ctrl around the posted click.
        [Gui]::keybd_event(0x11, 0, 0, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 60
        Click-At $x $y $false 0
        Start-Sleep -Milliseconds 60
        [Gui]::keybd_event(0x11, 0, 2, [IntPtr]::Zero)
    }
    function Press([int]$vk) { [void][Gui]::PostMessage($hwnd, 0x0100, [IntPtr]$vk, [IntPtr]::Zero) }
    function Ctrl-Press([int]$vk) {
        [Gui]::keybd_event(0x11, 0, 0, [IntPtr]::Zero) # Ctrl down
        Start-Sleep -Milliseconds 60
        Press $vk
        Start-Sleep -Milliseconds 60
        [Gui]::keybd_event(0x11, 0, 2, [IntPtr]::Zero) # Ctrl up
    }
    $maxLat = 0.0
    function Probe([string]$where) {
        $res = [IntPtr]::Zero
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $ok = [Gui]::SendMessageTimeout($hwnd, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, [uint32]$TimeoutMs, [ref]$res)
        $sw.Stop()
        if ($sw.Elapsed.TotalMilliseconds -gt $script:maxLat) { $script:maxLat = $sw.Elapsed.TotalMilliseconds }
        if ($ok -eq [IntPtr]::Zero) { throw "HANG at $where (no WM_NULL answer in $TimeoutMs ms)" }
    }
    function Confirm-Dialog {
        $dlg = [IntPtr]::Zero
        $deadline = (Get-Date).AddSeconds(5)
        while ($dlg -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
            $dlg = [Gui]::FindClass([uint32]$p.Id, '#32770')
            if ($dlg -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 150 }
        }
        if ($dlg -eq [IntPtr]::Zero) { throw 'confirmation dialog did not appear' }
        [void][Gui]::PostMessage($dlg, 0x0111, [IntPtr]6, [IntPtr]::Zero) # WM_COMMAND IDYES
    }

    Start-Sleep -Milliseconds 800
    Probe 'startup'
    $first = [Gui]::Text($addr)
    if (-not $first.ToLower().EndsWith('src')) { throw "address not at src: '$first'" }

    # --- Part 1: async copy with responsiveness measured during the copy ---
    # Rows at 96 DPI: row0 = dest folder (y196), row1 = a_big.bin (y222), row2 = b_small.txt (y248)
    Click-At 420 222 $false 0        # select a_big.bin
    Start-Sleep -Milliseconds 200
    Ctrl-Click-At 420 248             # ctrl-click b_small.txt (real Ctrl)
    Start-Sleep -Milliseconds 200
    Ctrl-Press 0x43                  # Ctrl+C
    Start-Sleep -Milliseconds 300
    Click-At 420 196 $true 0         # double-click dest folder
    Start-Sleep -Milliseconds 800
    Probe 'navigation into dest'
    $now = [Gui]::Text($addr)
    if (-not $now.ToLower().EndsWith('dest')) { throw "did not enter dest: '$now'" }
    Ctrl-Press 0x56                  # Ctrl+V
    Start-Sleep -Milliseconds 400
    Confirm-Dialog
    # Poll while the 128 MiB copy runs; the UI must answer WM_NULL throughout.
    $done = $false
    $deadline = (Get-Date).AddSeconds(60)
    while (-not $done -and (Get-Date) -lt $deadline) {
        Probe 'during copy'
        $bigDst = Join-Path $dst 'a_big.bin'
        $smallDst = Join-Path $dst 'b_small.txt'
        if ((Test-Path $bigDst) -and (Test-Path $smallDst)) {
            $fi = Get-Item $bigDst
            if ($fi.Length -eq $BigSize) { $done = $true }
        }
        if (-not $done) { Start-Sleep -Milliseconds 120 }
    }
    if (-not $done) { throw 'copy did not complete within 60 s' }
    if ((Get-Content (Join-Path $dst 'b_small.txt') -Raw).Trim() -ne 'small content') { throw 'small file content mismatch' }
    "PASS part 1: async copy completed; UI responsive during copy (max WM_NULL ${script:maxLat} ms)"

    # --- Part 2: Ctrl+Z undo removes the copied files ---
    Ctrl-Press 0x5A
    Start-Sleep -Milliseconds 900
    Probe 'after first undo'
    Ctrl-Press 0x5A
    Start-Sleep -Milliseconds 900
    Probe 'after second undo'
    $left = @(Get-ChildItem $dst -File | Where-Object { $_.Name -ne '' })
    if ($left.Count -ne 0) { throw "undo left files behind: $($left.Name -join ', ')" }
    'PASS part 2: two Ctrl+Z presses removed both copied files'

    # --- Part 3: Escape cancels a running copy without partial files ---
    Click-At 96 52 $false 0          # Up button back to src
    Start-Sleep -Milliseconds 800
    Probe 'up to src'
    $back = [Gui]::Text($addr)
    if (-not $back.ToLower().EndsWith('src')) { throw "up did not return to src: '$back'" }
    Click-At 420 222 $false 0
    Start-Sleep -Milliseconds 200
    Ctrl-Click-At 420 248
    Start-Sleep -Milliseconds 200
    Ctrl-Press 0x43
    Start-Sleep -Milliseconds 300
    Click-At 420 196 $true 0
    Start-Sleep -Milliseconds 800
    Ctrl-Press 0x56
    Start-Sleep -Milliseconds 400
    Confirm-Dialog
    Start-Sleep -Milliseconds 150    # let the engine start and copy some chunks
    Press 0x1B                       # Escape: cancel the running job
    Start-Sleep -Milliseconds 3000
    Probe 'after cancel'
    $partial = @(Get-ChildItem $dst -File | Where-Object { $_.Length -ne $BigSize -and $_.Name -like 'a_big*' })
    if ($partial.Count -ne 0) { throw "cancel left a partial file: $($partial[0].Name) ($($partial[0].Length) bytes)" }
    'PASS part 3: Escape cancel left no partial files; window responsive'
    "ALL PASS (max WM_NULL latency across run: ${script:maxLat} ms)"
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
