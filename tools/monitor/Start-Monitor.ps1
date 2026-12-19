#Requires -Version 5.1
# Verify a user-supplied Argus binary. Starting it always requires -Launch.
[CmdletBinding(SupportsShouldProcess)]
param(
    [string] $Path,
    [switch] $Launch
)

$ErrorActionPreference = 'Stop'
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or ![Environment]::Is64BitProcess) {
    throw 'Use 64-bit PowerShell on Windows.'
}
if ($Path -notmatch '\A[A-Za-z]:\\[^:*?"<>|]+\z') {
    throw 'Supply -Path with an absolute local path to Argus.exe or the official portable executable.'
}

$file = [IO.FileInfo]::new($Path)
if ($file.Name -notin 'Argus.exe', 'Argus_0.9.1_x64.exe', 'Argus_0.9.1_arm64.exe') {
    throw 'Expected Argus.exe or an Argus 0.9.1 portable executable. Setup is unsupported.'
}
$root = $file.Directory.Root.FullName
if ([IO.DriveInfo]::new($root).DriveType -ne 'Fixed') {
    throw 'Choose a trusted folder on a fixed local drive.'
}

# Check the directory chain before following any junction or symbolic link.
$current = $root
foreach ($part in $file.FullName.Substring($root.Length).Split('\')) {
    $current = [IO.Path]::Combine($current, $part)
    try { $attributes = [IO.File]::GetAttributes($current) }
    catch { throw "Missing or inaccessible Argus path '$current'." }
    if ($attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Choose a path without symbolic links or junctions.'
    }
}
if ($attributes -band [IO.FileAttributes]::Directory) {
    throw 'Choose the Argus executable file.'
}

# https://github.com/Ray-lea/Argus/releases/download/v0.9.1/SHA256SUMS.txt
$portableHashes = @{
    'Argus_0.9.1_x64.exe'   = '5A31D747612D70AAA94B4EA3822DEFB1CA948F0C1AA236446DC56589CD53D541' # x64
    'Argus_0.9.1_arm64.exe' = 'CCBDD00E3EB15DE7643AF1C1BE4555E1BB2D155B7F01A16E1F401D69706CB77D' # ARM64
}
$isArm64 = ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') -or ($env:PROCESSOR_ARCHITEW6432 -eq 'ARM64')

# Retain the read handle through process creation to prevent ordinary file replacement.
$stream = $file.OpenRead()
try {
    $digest = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash
    $pinned = $portableHashes[$file.Name]
    if ($pinned) {
        if ($digest -ne $pinned) {
            throw "SHA-256 mismatch. $($file.Name) must match the official $($file.Name) release."
        }
    }
    elseif ($digest -notin $portableHashes.Values) {
        throw 'SHA-256 mismatch. The file must match an official Argus 0.9.1 portable release.'
    }
    if ($digest -eq $portableHashes['Argus_0.9.1_arm64.exe'] -and !$isArm64) {
        throw 'The ARM64 build cannot run on this x64 Windows PC. Use the x64 build.'
    }
    if (!$Launch) {
        return "Verified Argus 0.9.1 at $($file.FullName). Use -Launch to open it."
    }

    $user = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
    if ($user.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Run the launcher from a non-elevated PowerShell session.'
    }
    # Argus can automatically reuse an administrator grant on a normal launch.
    $programFiles = [Environment]::GetFolderPath('ProgramFiles')
    foreach ($folder in 'Argus Privileged', 'Argus Runtime') {
        if (Test-Path -LiteralPath (Join-Path $programFiles $folder)) {
            throw 'Argus privileged components may be configured. Launch declined.'
        }
    }

    if ($PSCmdlet.ShouldProcess($file.FullName, 'Open Argus')) {
        # Repeat after the confirmation: components could appear while a prompt is open.
        foreach ($folder in 'Argus Privileged', 'Argus Runtime') {
            if (Test-Path -LiteralPath (Join-Path $programFiles $folder)) {
                throw 'Argus privileged components may be configured. Launch declined.'
            }
        }
        # Keep the executable in a trusted folder. Argus loads runtime files from this
        # directory, and the checksum cannot cover the path after this check.
        $start = [Diagnostics.ProcessStartInfo]::new()
        $start.FileName = $file.FullName
        $start.WorkingDirectory = $file.DirectoryName
        $start.UseShellExecute = $false
        [Diagnostics.Process]::Start($start).Dispose()
    }
}
finally {
    $stream.Dispose()
}
