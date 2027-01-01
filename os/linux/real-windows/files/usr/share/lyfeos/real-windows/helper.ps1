# Runs hidden inside Windows while LyfeOS shows its programs. It opens what
# lyfeos-real-windows asks for, and tells it which programs were installed.
# \\tsclient\LyfeOS is a folder on the Linux side:
#   do\N          a request: "hello", "start ID" or "open FILE". Gone once it is read
#   files\FILE    the installer or program to open
#   menu          a line with ID, tab, name for each program, then "end"
#   icons\ID.png
#   shown         there when what was asked for has a window, with whose windows there are
#   log           what went wrong here
$ErrorActionPreference = 'Stop'
$share = '\\tsclient\LyfeOS'
$known = "$env:LOCALAPPDATA\LyfeOS-known.txt"
$alive = "$env:LOCALAPPDATA\LyfeOS-alive.txt" # who runs this, written again on each round
$log = "$env:LOCALAPPDATA\LyfeOS-log.txt"
$utf8 = New-Object Text.UTF8Encoding($false)
$apps = @{}
$last = ''
$next = Get-Date
$waiting = [DateTime]::MinValue

Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Icons {
    [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IFactory { void GetImage(long size, int flags, out IntPtr bitmap); }
    [DllImport("shell32", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHCreateItemFromParsingName(string name, IntPtr context, [MarshalAs(UnmanagedType.LPStruct)] Guid id, out IFactory item);
    [DllImport("gdi32")] static extern bool DeleteObject(IntPtr handle);
    public static void Save(string path, string file) {
        IFactory item; IntPtr handle;
        SHCreateItemFromParsingName(path, IntPtr.Zero, typeof(IFactory).GUID, out item);
        item.GetImage(128L << 32 | 128L, 4, out handle);
        using (var flat = Image.FromHbitmap(handle)) {
            // The copy has the transparency, but says that it has none.
            var data = flat.LockBits(new Rectangle(0, 0, flat.Width, flat.Height), ImageLockMode.ReadOnly, flat.PixelFormat);
            using (var icon = new Bitmap(data.Width, data.Height, data.Stride, PixelFormat.Format32bppPArgb, data.Scan0)) {
                icon.Save(file, ImageFormat.Png);
            }
            flat.UnlockBits(data);
        }
        DeleteObject(handle);
    }
}
public static class OpenWindows {
    delegate bool Found(IntPtr window, IntPtr nothing);
    [DllImport("user32")] static extern bool EnumWindows(Found found, IntPtr nothing);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32")] static extern int GetWindowLong(IntPtr window, int index);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("dwmapi")] static extern int DwmGetWindowAttribute(IntPtr window, int what, out int value, int size);
    // The programs that have a window a person can see. Get-Process knows too, but needs a second.
    public static string[] Programs() {
        var names = new List<string>();
        EnumWindows((window, nothing) => {
            int hidden = 0, process;
            DwmGetWindowAttribute(window, 14, out hidden, 4); // the desktop hides some that say they are visible
            if (!IsWindowVisible(window) || hidden != 0 || (GetWindowLong(window, -20) & 0x80) != 0) return true; // 0x80: a helper window
            GetWindowThreadProcessId(window, out process);
            try { names.Add(Process.GetProcessById(process).ProcessName); } catch (ArgumentException) { }
            return true;
        }, IntPtr.Zero);
        return names.ToArray();
    }
}
'@

function Write-Log($text) {
    if ($text -eq $script:said) { return }
    $script:said = $text
    [IO.File]::AppendAllText($log, "$(Get-Date -Format 'HH:mm:ss') $PID $text`n")
    $script:sent = $false
}

function Write-Problem($what) {
    Write-Log "$what $($what.Exception.InnerException) $($what.ScriptStackTrace)"
}

function Update-Menu {
    $script:apps = @{}
    $found = @()
    foreach ($folder in 'CommonPrograms', 'Programs', 'CommonDesktopDirectory', 'Desktop') {
        $found += Get-ChildItem ([Environment]::GetFolderPath($folder)) -Recurse -Filter *.lnk |
            ForEach-Object { @{ Path = $_.FullName; Name = $_.BaseName } }
    }
    # Programs from the Store have no shortcut. Microsoft's own are left out by their
    # maker's number: Windows keeps adding and changing those.
    $found += (New-Object -ComObject Shell.Application).NameSpace('shell:AppsFolder').Items() |
        Where-Object { $_.Path -like '*!*' -and $_.Path -notlike '*_8wekyb3d8bbwe!*' } |
        ForEach-Object { @{ Path = "shell:AppsFolder\$($_.Path)"; Name = $_.Name } }
    $md5 = [Security.Cryptography.MD5]::Create()
    # Many programs are in the Start menu and on the desktop. The first one counts.
    foreach ($app in $found | Group-Object { $_.Name } | ForEach-Object { $_.Group[0] }) {
        $id = [BitConverter]::ToString($md5.ComputeHash($utf8.GetBytes($app.Path))).Replace('-', '').Substring(0, 12).ToLower()
        $script:apps[$id] = $app
    }
    # What came with Windows stays in its own Start menu.
    if (-not (Test-Path $known)) { [IO.File]::WriteAllLines($known, [string[]]$script:apps.Keys) }
    $old = [IO.File]::ReadAllLines($known)
    $new = @($script:apps.Keys | Where-Object { $old -notcontains $_ } | Sort-Object)
    $text = (@($new | ForEach-Object { "$_`t$($script:apps[$_].Name)" }) + 'end') -join "`n"
    if ($text -ceq $script:last) { return }
    New-Item -ItemType Directory -Force "$share\icons" | Out-Null
    foreach ($id in $new) {
        if (-not (Test-Path "$share\icons\$id.png")) {
            # A program without a picture is still one to show.
            try {
                [Icons]::Save($script:apps[$id].Path, "$env:TEMP\LyfeOS.png")
                Copy-Item "$env:TEMP\LyfeOS.png" "$share\icons\$id.png"
            } catch { Write-Problem $_ }
        }
    }
    [IO.File]::WriteAllText("$share\menu", "$text`n", $utf8)
    $script:last = $text
}

if ((Test-Path $log) -and (Get-Item $log).Length -gt 50000) { Remove-Item $log }
Write-Log 'started'

# Each connection starts this again. One is enough, unless that one hangs.
if (Test-Path $alive) {
    $other = Get-Process -Id ([int][IO.File]::ReadAllText($alive)) -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq 'powershell' -and $_.Id -ne $PID }
    if ($other) {
        if ((Get-Item $alive).LastWriteTime -gt (Get-Date).AddSeconds(-30)) { exit }
        Stop-Process $other -Force
        Write-Problem 'The helper before this one was stuck.'
    }
}

while ($true) {
    try {
        [IO.File]::WriteAllText($alive, $PID)
        $asked = Get-Date
        $requests = Get-ChildItem "$share\do" -File
        if (((Get-Date) - $asked).TotalSeconds -gt 2) { Write-Log "LyfeOS took $(((Get-Date) - $asked).TotalSeconds) seconds" }
        foreach ($request in $requests) {
            $what, $name = [IO.File]::ReadAllText($request.FullName).TrimEnd("`n") -split ' ', 2
            $failed = $null
            # Taken: what happens now may take long, and is done once.
            if ($what -ne 'hello') { Remove-Item -LiteralPath $request.FullName }
            try {
                if ($what -ne 'hello') { $waiting = (Get-Date).AddMinutes(5) }
                if ($what -eq 'start') {
                    if (-not $apps.ContainsKey($name)) { Update-Menu }
                    Start-Process $apps[$name].Path
                } elseif ($what -eq 'open') {
                    # Windows distrusts programs in a network folder, so it gets a copy.
                    $file = "$env:USERPROFILE\Downloads\$name"
                    (Get-Item $alive).LastWriteTime = (Get-Date).AddMinutes(30) # A large file is not a hang.
                    Copy-Item -LiteralPath "$share\files\$name" $file -Force
                    Remove-Item -LiteralPath "$share\files\$name"
                    Start-Process -FilePath $file -WorkingDirectory "$env:USERPROFILE\Downloads"
                } else {
                    Update-Menu
                }
            } catch {
                $failed = "$_"
            }
            if ($what -eq 'hello') { Remove-Item -LiteralPath $request.FullName }
            if ($failed) {
                Add-Type -AssemblyName System.Windows.Forms
                [Windows.Forms.MessageBox]::Show($failed, 'Real Windows') | Out-Null
            }
        }
        if (-not $sent) {
            Copy-Item $log "$share\log"
            $sent = $true
        }
        # The menu waits: it takes seconds, and by then that window may be closed again.
        if ($waiting -gt (Get-Date)) {
            $programs = @([OpenWindows]::Programs() | Where-Object { $_ -notin 'rdpinit', 'rdpshell', 'TextInputHost', 'ShellAppRuntime' })
            if ($programs) {
                [IO.File]::WriteAllLines("$share\shown", [string[]]$programs)
                $waiting = [DateTime]::MinValue
            }
        } elseif ((Get-Date) -ge $next) {
            Update-Menu
            $next = (Get-Date).AddSeconds(5)
        }
    } catch {
        Write-Problem $_
        Start-Sleep 2 # Nobody is connected, most likely. Windows notes each error.
    }
    Start-Sleep -Milliseconds 300
}
