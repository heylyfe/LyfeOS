#Requires -Version 5.1
# Offline checks. Run from a non-elevated 64-bit PowerShell session.
$ErrorActionPreference = 'Stop'
$launcher = Join-Path $PSScriptRoot 'Start-Monitor.ps1'

function Assert-MonitorRejection([scriptblock] $Action, [string] $Message) {
    try { & $Action }
    catch {
        if ($_.Exception.Message.IndexOf($Message, [StringComparison]::OrdinalIgnoreCase) -ge 0) { return }
        throw
    }
    throw "Expected rejection containing '$Message'."
}

function Assert-ExclusiveAccess([string] $File) {
    $handle = [IO.File]::Open($File, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    $handle.Dispose()
}

function Assert-ExclusiveRead([string] $File) {
    $handle = [IO.File]::Open($File, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
    $handle.Dispose()
}

# Independent of Get-FileHash so mocked release metadata cannot affect it.
function Get-MonitorManifest([string] $Root) {
    Get-ChildItem -LiteralPath $Root -Recurse -Force | ForEach-Object {
        $relative = $_.FullName.Substring($Root.Length)
        if ($_.PSIsContainer) { "$relative|dir|$($_.Attributes)" }
        else {
            $sha = [Security.Cryptography.SHA256]::Create()
            try { $hash = [BitConverter]::ToString($sha.ComputeHash([IO.File]::ReadAllBytes($_.FullName))) }
            finally { $sha.Dispose() }
            "$relative|file|$($_.Attributes)|$hash"
        }
    } | Sort-Object
}

Assert-MonitorRejection { & $launcher } 'absolute local path'
Assert-MonitorRejection { & $launcher -Path '.\Argus.exe' } 'absolute local path'
Assert-MonitorRejection { & $launcher -Path '\\server\share\Argus.exe' } 'absolute local path'
Assert-MonitorRejection { & $launcher -Path 'C:\x:Argus.exe' } 'absolute local path'
Assert-MonitorRejection { & $launcher -Path 'C:\Argus_0.9.1_x64-setup.exe' } 'Setup is unsupported'

# An unused drive letter is not a fixed local drive.
$usedDrives = [IO.DriveInfo]::GetDrives().Name
$unusedDrive = 90..67 | ForEach-Object { "$([char]$_):\" } | Where-Object { $_ -notin $usedDrives } | Select-Object -First 1
if ($unusedDrive -and [IO.DriveInfo]::new($unusedDrive).DriveType -eq 'NoRootDirectory') {
    Assert-MonitorRejection { & $launcher -Path ($unusedDrive + 'Argus_0.9.1_x64.exe') } 'fixed local drive'
}

$folder = Join-Path $PSScriptRoot ("Monitor test [$(New-Guid)]")
$fixture = Join-Path $folder 'Argus.exe'
[void][IO.Directory]::CreateDirectory($folder)
try {
    Assert-MonitorRejection { & $launcher -Path $fixture } 'Missing or inaccessible'
    [void][IO.Directory]::CreateDirectory($fixture)
    try { Assert-MonitorRejection { & $launcher -Path $fixture } 'Choose the Argus executable file' }
    finally { [IO.Directory]::Delete($fixture) }
    [IO.File]::WriteAllText($fixture, 'Inert test data')

    Assert-MonitorRejection { & $launcher -Path $fixture -Launch } 'SHA-256 mismatch'
    Assert-ExclusiveAccess $fixture

    # A junction in the path is refused. Junctions need a volume that supports them.
    $junction = Join-Path ([IO.Path]::GetTempPath()) ("Monitor junction [$(New-Guid)]")
    $junctionCreated = $false
    try { New-Item -ItemType Junction -Path $junction -Target $folder -ErrorAction Stop | Out-Null; $junctionCreated = $true }
    catch { }
    if ($junctionCreated) {
        try { Assert-MonitorRejection { & $launcher -Path (Join-Path $junction 'Argus.exe') } 'symbolic links or junctions' }
        finally { [IO.Directory]::Delete($junction) }
    }

    # Supply release metadata only inside this scope. The fixture is never executable.
    & {
        function Get-FileHash($InputStream, $Algorithm) {
            if ($Algorithm -ne 'SHA256' -or $InputStream -isnot [IO.FileStream] -or $InputStream.Position -ne 0) {
                throw 'Unexpected hash request.'
            }
            [pscustomobject]@{ Hash = $digestForTest }
        }
        $expectedProbes = 'Argus Privileged', 'Argus Runtime' | ForEach-Object { Join-Path $env:ProgramFiles $_ }
        $probes = New-Object 'System.Collections.Generic.List[string]'
        $privilegedPath = ''
        function Test-Path($LiteralPath) {
            if ($LiteralPath -notin $expectedProbes) { throw "Unexpected path probe: $LiteralPath" }
            $probes.Add($LiteralPath)
            return $LiteralPath -eq $privilegedPath
        }

        $x64Hash = '5A31D747612D70AAA94B4EA3822DEFB1CA948F0C1AA236446DC56589CD53D541'
        $arm64Hash = 'CCBDD00E3EB15DE7643AF1C1BE4555E1BB2D155B7F01A16E1F401D69706CB77D'
        $isArm64 = ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') -or ($env:PROCESSOR_ARCHITEW6432 -eq 'ARM64')
        $user = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
        $elevated = $user.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
        $x64Fixture = Join-Path $folder 'Argus_0.9.1_x64.exe'
        $arm64Fixture = Join-Path $folder 'Argus_0.9.1_arm64.exe'
        [IO.File]::WriteAllText($x64Fixture, 'Inert test data')
        try {
            foreach ($digestForTest in @($x64Hash, $x64Hash.ToLowerInvariant())) {
                if ((& $launcher -Path $fixture) -ne "Verified Argus 0.9.1 at $fixture. Use -Launch to open it.") { throw 'Expected verification only.' }
                if ((& $launcher -Path $fixture -WhatIf) -ne "Verified Argus 0.9.1 at $fixture. Use -Launch to open it.") { throw 'Expected verification with -WhatIf.' }
                if ($probes.Count -ne 0) { throw 'Verification probed privileged folders.' }
                if ((& $launcher -Path $x64Fixture) -ne "Verified Argus 0.9.1 at $x64Fixture. Use -Launch to open it.") { throw 'Expected x64 filename verification.' }
                Assert-ExclusiveAccess $fixture
            }

            # Architecture-specific names pair with their own digest; ARM64 cannot run on x64.
            $digestForTest = $arm64Hash
            Assert-MonitorRejection { & $launcher -Path $x64Fixture } 'SHA-256 mismatch'
            [IO.File]::WriteAllText($arm64Fixture, 'Inert test data')
            try {
                if ($isArm64) {
                    if ((& $launcher -Path $arm64Fixture) -notlike 'Verified Argus 0.9.1*') { throw 'Expected ARM64 filename verification.' }
                    if ((& $launcher -Path $fixture) -notlike 'Verified Argus 0.9.1*') { throw 'Expected generic ARM64 verification.' }
                }
                else {
                    Assert-MonitorRejection { & $launcher -Path $arm64Fixture } 'ARM64 build'
                    Assert-MonitorRejection { & $launcher -Path $fixture } 'ARM64 build'
                }
            }
            finally { [IO.File]::Delete($arm64Fixture) }

            $digestForTest = $x64Hash
            if ($elevated) {
                # Only testable when this session is already elevated; never request it.
                Assert-MonitorRejection { & $launcher -Path $fixture -Launch -WhatIf } 'non-elevated'
            }
            else {
                # Each privileged folder is checked independently.
                foreach ($name in 'Argus Privileged', 'Argus Runtime') {
                    $privilegedPath = Join-Path $env:ProgramFiles $name
                    $probes.Clear()
                    Assert-MonitorRejection { & $launcher -Path $fixture -Launch -WhatIf } 'privileged components'
                    if ($privilegedPath -notin $probes) { throw "Missing privileged-folder probe for $name." }
                }

                # With neither folder present, both are probed and the dry run succeeds.
                $privilegedPath = ''
                $probes.Clear()
                & $launcher -Path $fixture -Launch -WhatIf
                foreach ($probe in $expectedProbes) {
                    if ($probe -notin $probes) { throw "Missing privileged-folder probe for $probe." }
                }
                if ($probes.Count -ne $expectedProbes.Count) { throw 'Unexpected privileged-folder probes.' }
            }

            # A relocated copy is self-contained, leaves no residue and uninstalls cleanly.
            $unicodeName = -join ([char[]]@(0x65E5, 0x672C, 0x8A9E))
            $privateRoot = Join-Path ([IO.Path]::GetTempPath()) ("Monitor package [$(New-Guid)] $unicodeName")
            $package = Join-Path $privateRoot 'package [one]'
            $fixtureDir = Join-Path $privateRoot 'fixture [two]'
            $workingDir = Join-Path $privateRoot 'working'
            $privateTemp = Join-Path $privateRoot 'temp'
            try {
                foreach ($dir in $privateRoot, $package, $fixtureDir, $workingDir, $privateTemp) { [void][IO.Directory]::CreateDirectory($dir) }
                $packageFixture = Join-Path $fixtureDir 'Argus.exe'
                $copiedLauncher = Join-Path $package 'Start-Monitor.ps1'
                [IO.File]::Copy($launcher, $copiedLauncher)
                [IO.File]::WriteAllText($packageFixture, 'Inert test data')
                $oldTemp = $env:TEMP
                $oldTmp = $env:TMP
                $launcherAttributes = [IO.File]::GetAttributes($copiedLauncher)
                $fixtureAttributes = [IO.File]::GetAttributes($packageFixture)
                try {
                    [IO.File]::SetAttributes($copiedLauncher, $launcherAttributes -bor [IO.FileAttributes]::ReadOnly)
                    [IO.File]::SetAttributes($packageFixture, $fixtureAttributes -bor [IO.FileAttributes]::ReadOnly)
                    $before = Get-MonitorManifest $privateRoot
                    $env:TEMP = $privateTemp
                    $env:TMP = $privateTemp
                    $digestForTest = $x64Hash
                    Push-Location -LiteralPath $package
                    try {
                        if ((& '.\Start-Monitor.ps1' -Path $packageFixture) -ne "Verified Argus 0.9.1 at $packageFixture. Use -Launch to open it.") { throw 'Expected relocated verification.' }
                        $probes.Clear()
                        & '.\Start-Monitor.ps1' -Path $packageFixture -WhatIf
                        if ($probes.Count -ne 0) { throw 'Verification probed privileged folders.' }
                        if (!$elevated) {
                            & '.\Start-Monitor.ps1' -Path $packageFixture -Launch -WhatIf
                            if ($probes.Count -ne $expectedProbes.Count) { throw 'Unexpected relocated probes.' }
                        }
                    }
                    finally { Pop-Location }
                    $after = Get-MonitorManifest $privateRoot
                    if (Compare-Object $before $after) { throw 'Launcher left residue during verification.' }
                }
                finally {
                    $env:TEMP = $oldTemp
                    $env:TMP = $oldTmp
                    [IO.File]::SetAttributes($copiedLauncher, $launcherAttributes)
                    [IO.File]::SetAttributes($packageFixture, $fixtureAttributes)
                }
                Assert-ExclusiveRead $packageFixture
                [IO.File]::Delete($copiedLauncher)
                if (Get-ChildItem -LiteralPath $package -Force) { throw 'Removing the launcher left files behind.' }
                foreach ($dir in $workingDir, $privateTemp) {
                    if (Get-ChildItem -LiteralPath $dir -Force) { throw "Unexpected residue in $dir." }
                }
                $remaining = @(Get-ChildItem -LiteralPath $privateRoot -Recurse -Force -File)
                if ($remaining.Count -ne 1 -or $remaining[0].FullName -ne $packageFixture) { throw 'Unexpected files remain after removal.' }
            }
            finally {
                if ([IO.Directory]::Exists($privateRoot)) {
                    try { [IO.Directory]::Delete($privateRoot, $true) }
                    catch { Write-Warning "Package cleanup failed: $_" }
                }
            }
        }
        finally { [IO.File]::Delete($x64Fixture) }
    }
}
finally {
    try { [IO.File]::Delete($fixture) } catch { Write-Warning "Fixture cleanup failed: $_" }
    try { [IO.Directory]::Delete($folder) } catch { Write-Warning "Folder cleanup failed: $_" }
}

# The only process start stays inside the ShouldProcess branch, with no persistence APIs.
$tokens = $null
$parseErrors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile($launcher, [ref] $tokens, [ref] $parseErrors)
if ($parseErrors.Count -ne 0) { throw "Launcher parse error: $($parseErrors[0].Message)" }
$starts = @($ast.FindAll({ param($node) $node -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and $node.Member.Value -eq 'Start' }, $true))
if ($starts.Count -ne 1) { throw "Expected one Process.Start call, found $($starts.Count)." }
$parent = $starts[0].Parent
$guarded = $false
while ($parent) {
    if ($parent -is [System.Management.Automation.Language.IfStatementAst] -and $parent.Clauses[0].Item1.Extent.Text -like '*ShouldProcess*') { $guarded = $true; break }
    $parent = $parent.Parent
}
if (!$guarded) { throw 'Process.Start is not guarded by ShouldProcess.' }
$source = Get-Content -LiteralPath $launcher -Raw
foreach ($pattern in 'New-ItemProperty', 'Set-ItemProperty', 'New-Service', 'Register-ScheduledTask', 'schtasks', 'reg\.exe') {
    if ($source -match $pattern) { throw "Launcher gained persistence-related code: $pattern" }
}

'All Monitor launcher checks passed.'
