#Requires -Version 5.1
# Offline checks. Run from a non-elevated 64-bit PowerShell session.
$ErrorActionPreference = 'Stop'
$launcher = Join-Path $PSScriptRoot 'Start-Monitor.ps1'

function Assert-MonitorRejection([scriptblock] $Action, [string] $Message) {
    try { & $Action }
    catch {
        if ($_.Exception.Message -like "*$Message*") { return }
        throw
    }
    throw "Expected rejection containing '$Message'."
}

Assert-MonitorRejection { & $launcher } 'absolute local path'
Assert-MonitorRejection { & $launcher -Path '.\Argus.exe' } 'absolute local path'
Assert-MonitorRejection { & $launcher -Path '\\server\share\Argus.exe' } 'absolute local path'
Assert-MonitorRejection { & $launcher -Path 'C:\x:Argus.exe' } 'absolute local path'
Assert-MonitorRejection { & $launcher -Path 'C:\Argus_0.9.1_x64-setup.exe' } 'Setup is unsupported'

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

    # Supply release metadata only inside this scope. The fixture is never executable.
    & {
        function Get-FileHash($InputStream, $Algorithm) {
            if (!$InputStream.CanRead -or $Algorithm -ne 'SHA256') { throw 'Unexpected hash request.' }
            [pscustomobject]@{ Hash = $digestForTest }
        }
        function Test-Path($LiteralPath) { return $privileged }
        $privileged = $false
        foreach ($digestForTest in @(
            '5A31D747612D70AAA94B4EA3822DEFB1CA948F0C1AA236446DC56589CD53D541'
            'CCBDD00E3EB15DE7643AF1C1BE4555E1BB2D155B7F01A16E1F401D69706CB77D'
        )) {
            $result = & $launcher -Path $fixture
            if ($result -notlike 'Verified Argus 0.9.1*') { throw 'Expected verification only.' }
            & $launcher -Path $fixture -Launch -WhatIf
        }
        $privileged = $true
        Assert-MonitorRejection { & $launcher -Path $fixture -Launch -WhatIf } 'privileged components'
    }
}
finally {
    [IO.File]::Delete($fixture)
    [IO.Directory]::Delete($folder)
}

'All Monitor launcher checks passed.'
