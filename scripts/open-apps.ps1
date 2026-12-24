# Opens every installed LyfeOS app like a person would, one after the other,
# and writes down how long the window takes, the memory, and what the app still
# does when nobody touches it. A picture of each window goes next to the table.
#
#   powershell -ExecutionPolicy Bypass -File scripts\open-apps.ps1 -Out D:\LyfeOS\opened
#
# GitHub runs it on a fresh Windows for each change (.github/workflows/open-apps.yml).
# On your own PC it closes the apps it opened, and leaves alone what already runs.
param(
    [string]$Out = "D:\LyfeOS\opened",
    [string]$Root = "$env:LOCALAPPDATA\Programs\LyfeOS",
    [int]$IdleSeconds = 10,
    # The least that must be installed, so that an empty folder is no success.
    [int]$Expect = 1
)
$ErrorActionPreference = "Stop"

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;
public static class Look {
    delegate bool Each(IntPtr window, IntPtr data);
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint id);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr window, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    // The largest window that a person can see, or zero.
    public static IntPtr Window(int process) {
        IntPtr best = IntPtr.Zero; long most = 40 * 40;
        EnumWindows((window, data) => {
            uint id; Rect r; GetWindowThreadProcessId(window, out id);
            if (id == process && IsWindowVisible(window) && GetWindowRect(window, out r)) {
                long size = (long)(r.R - r.L) * (r.B - r.T);
                if (size > most) { most = size; best = window; }
            }
            return true;
        }, IntPtr.Zero);
        return best;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, System.Text.StringBuilder name, int size);
    // Whether it is only a message, such as what went wrong.
    public static bool Message(IntPtr window) {
        var name = new System.Text.StringBuilder(20); GetClassName(window, name, 20);
        return name.ToString() == "#32770";
    }
    public static void Close(IntPtr window) { PostMessage(window, 0x10, IntPtr.Zero, IntPtr.Zero); }
    // Returns how many different colours a sample of the picture has: 1 is an empty window.
    public static int Picture(IntPtr window, string file) {
        Rect r; GetWindowRect(window, out r);
        using (var picture = new Bitmap(Math.Max(1, r.R - r.L), Math.Max(1, r.B - r.T))) {
            using (var g = Graphics.FromImage(picture)) {
                IntPtr dc = g.GetHdc();
                PrintWindow(window, dc, 2);
                g.ReleaseHdc(dc);
            }
            picture.Save(file);
            var colours = new System.Collections.Generic.HashSet<int>();
            for (int y = 40; y < picture.Height - 8; y += 3)
                for (int x = 8; x < picture.Width - 8; x += 3) colours.Add(picture.GetPixel(x, y).ToArgb());
            return colours.Count;
        }
    }
}
'@
[Look]::SetProcessDPIAware() | Out-Null
$said = Join-Path ([IO.Path]::GetTempPath()) "lyfeos-open-apps.txt" # what an app says when it fails
New-Item -ItemType Directory -Force $Out | Out-Null

# The program itself, because launch.exe starts it and ends at once.
function Find-Exe($folder) {
    $exe = (Get-Content -Raw (Join-Path $folder "launch.json") | ConvertFrom-Json).exe
    $release = (Get-Content -Raw (Join-Path $folder "current.json") | ConvertFrom-Json).release
    Join-Path $folder "releases/$release/payload/$exe"
}
# How often each thread of the program was woken so far.
function Get-Wakes($id) {
    $wakes = @{}
    Get-CimInstance Win32_PerfRawData_PerfProc_Thread -Filter "IDProcess = $id" |
        ForEach-Object { $wakes[$_.IDThread] = $_.ContextSwitchesPersec }
    $wakes
}
# Starts it and waits for its window. No window after ten seconds: it works in the background.
function Open-App($exe) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process $exe -PassThru -RedirectStandardError $said
    $null = $process.Handle # or its exit code is lost
    $window = [IntPtr]::Zero
    while ($clock.Elapsed.TotalSeconds -lt 10 -and -not $process.HasExited) {
        $window = [Look]::Window($process.Id)
        if ($window -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 5
    }
    if ($window -ne [IntPtr]::Zero -and [Look]::Message($window)) {
        [Look]::Close($window)
        $process.WaitForExit(5000) | Out-Null
    }
    [pscustomobject]@{ Process = $process; Window = $window; Ms = [int]$clock.ElapsedMilliseconds }
}
function Close-App($app) {
    if ($app.Window -ne [IntPtr]::Zero) { [Look]::Close($app.Window) }
    else { Stop-Process -Id $app.Process.Id -Force -ErrorAction SilentlyContinue }
    if ($app.Process.WaitForExit(5000)) { return $true }
    Stop-Process -Id $app.Process.Id -Force -ErrorAction SilentlyContinue
    $false
}

$rows = foreach ($folder in Get-ChildItem $Root -Directory | Where-Object { Test-Path (Join-Path $_.FullName "current.json") }) {
    $id = $folder.Name
    $exe = Find-Exe $folder.FullName
    $row = [ordered]@{ App = $id; Result = "ok"; "First ms" = ""; "Again ms" = ""; "Memory MB" = ""; "Wakes a second" = ""; "Processor %" = ""; Colours = "" }
    if (Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($exe)) -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
        $row.Result = "already open, left alone"
        [pscustomobject]$row
        continue
    }
    Write-Host "Opening $id"
    $first = Open-App $exe
    if ($first.Process.HasExited) {
        $code = $first.Process.ExitCode
        $why = "$(Get-Content -Raw $said)".Trim() -replace '\s+', ' ' -replace '\|', '/'
        # GitHub's machines have no graphics card, and Windows alone has only OpenGL 1.1.
        $row.Result = if ($code -eq 0) { "closed itself" }
            elseif ($why -match "opengl") { "not tried, needs a graphics driver: $why" }
            else { "FAILED: ended with $code $why" }
        [pscustomobject]$row
        continue
    }
    $seen = $first.Window -ne [IntPtr]::Zero
    if ($seen) {
        $row["First ms"] = $first.Ms
        Close-App $first | Out-Null
        $app = Open-App $exe
        if ($app.Window -ne [IntPtr]::Zero) { $row["Again ms"] = $app.Ms }
    } else {
        $row.Result = "ok, in the background"
        $app = $first
    }
    Start-Sleep -Seconds 4 # it may still load
    $app.Process.Refresh()
    if ($app.Process.HasExited) {
        $row.Result = "FAILED: ended by itself with $($app.Process.ExitCode)"
        [pscustomobject]$row
        continue
    }
    # The window may have changed since, for example after a first question.
    $app.Window = [Look]::Window($app.Process.Id)
    if ($app.Window -ne [IntPtr]::Zero) { $row.Colours = [Look]::Picture($app.Window, (Join-Path $Out "$id.png")) }
    $wakes = Get-Wakes $app.Process.Id
    $busy = $app.Process.TotalProcessorTime.TotalSeconds
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $IdleSeconds
    $app.Process.Refresh()
    $time = $clock.Elapsed.TotalSeconds
    if ($app.Process.HasExited) {
        $row.Result = "FAILED: ended by itself with $($app.Process.ExitCode)"
        [pscustomobject]$row
        continue
    }
    $row["Processor %"] = [math]::Round(($app.Process.TotalProcessorTime.TotalSeconds - $busy) / $time * 100, 2)
    # A thread that ended meanwhile is not counted.
    $after = Get-Wakes $app.Process.Id
    $more = ($after.Keys | ForEach-Object { $after[$_] - $wakes[$_] } | Measure-Object -Sum).Sum
    $row["Wakes a second"] = [math]::Round($more / $clock.Elapsed.TotalSeconds, 1)
    $row["Memory MB"] = [math]::Round($app.Process.PrivateMemorySize64 / 1MB, 1)
    if (-not (Close-App $app)) { $row.Result += ", stays when its window closes" }
    [pscustomobject]$row
}
$rows = @($rows)

$names = @($rows[0].PSObject.Properties.Name)
$table = @("| $($names -join ' | ') |", "|$('---|' * $names.Count)")
$table += $rows | ForEach-Object { $row = $_; "| $(($names | ForEach-Object { $row.$_ }) -join ' | ') |" }
$table | Set-Content (Join-Path $Out "apps.md")
$rows | ConvertTo-Json | Set-Content (Join-Path $Out "apps.json")
$table
$bad = @($rows | Where-Object { $_.Result -like "FAILED*" })
if ($rows.Count -lt $Expect) { throw "Only $($rows.Count) apps are installed, expected $Expect" }
if ($bad.Count) { throw "Did not open: $($bad.App -join ', ')" }
