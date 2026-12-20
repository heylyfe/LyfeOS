param(
    [ValidateSet('list-installed', 'search', 'show', 'check-updates', 'install-startup', 'uninstall-startup')]
    [string]$Operation,
    [string]$Query,
    [string]$PackageId,
    [string]$Source
)

$ErrorActionPreference = 'Stop'
trap {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 2
}

if ($Operation -notin @('install-startup', 'uninstall-startup') -and $env:PACKAGES_BENCH_ASSUME_SOURCE_AGREEMENTS_ACCEPTED -ne '1') {
    throw 'Source reads require the owner source-agreement attestation.'
}

Import-Module Microsoft.WinGet.Client -ErrorAction Stop

function New-Row($Package) {
    $current = ''
    if ($null -ne $Package.InstalledVersion) {
        $current = [string]$Package.InstalledVersion
    }
    $available = ''
    if ($null -ne $Package.Version) {
        $available = [string]$Package.Version
    } elseif ($null -ne $Package.AvailableVersions -and $Package.AvailableVersions.Count -gt 0) {
        $available = [string]($Package.AvailableVersions | Select-Object -First 1)
    }
    $sourceName = ''
    if ($null -ne $Package.Source) {
        $sourceName = [string]$Package.Source
    }
    $update = $null
    if ($null -ne $Package.IsUpdateAvailable) {
        $update = [bool]$Package.IsUpdateAvailable
    }
    return [pscustomobject]@{
        id = [string]$Package.Id
        name = [string]$Package.Name
        current_version = $current
        available_version = $available
        source = $sourceName
        publisher = ''
        update_available = $update
    }
}

function Write-Envelope($Rows, $Proxy, $Detail) {
    $payload = [pscustomobject]@{
        rows = @($Rows)
        proxy = $Proxy
        detail = $Detail
    }
    Write-Output (ConvertTo-Json -InputObject $payload -Compress -Depth 5)
}

$rows = @()
$proxy = $null
$detail = 'powershell-module'
switch ($Operation) {
    'list-installed' {
        $packages = @(Get-WinGetPackage -Source $Source -ErrorAction Stop)
        foreach ($package in $packages) {
            $rows += New-Row $package
        }
    }
    'search' {
        $packages = @(Find-WinGetPackage -Query $Query -Source $Source -Count 20 -ErrorAction Stop)
        foreach ($package in $packages) {
            $rows += New-Row $package
        }
    }
    'show' {
        $packages = @(Find-WinGetPackage -Id $PackageId -MatchOption Equals -Source $Source -ErrorAction Stop)
        if ($packages.Count -eq 0) {
            throw 'No exact package was returned.'
        }
        $package = $packages[0]
        $row = New-Row $package
        $version = [string]$package.Version
        $details = $package.GetPackageVersionInfo($version)
        $row.publisher = [string]$details.Publisher
        $rows += $row
        $detail = 'find-metadata; reduced show detail'
    }
    'check-updates' {
        $packages = @(Get-WinGetPackage -Source $Source -ErrorAction Stop | Where-Object { $_.IsUpdateAvailable })
        foreach ($package in $packages) {
            $rows += New-Row $package
        }
    }
    'install-startup' {
        $null = Get-Command Install-WinGetPackage -ErrorAction Stop
        $proxy = 'cmdlet-discovery'
        $detail = 'startup only; Install-WinGetPackage was not invoked'
    }
    'uninstall-startup' {
        $null = Get-Command Uninstall-WinGetPackage -ErrorAction Stop
        $proxy = 'cmdlet-discovery'
        $detail = 'startup only; Uninstall-WinGetPackage was not invoked'
    }
}
Write-Envelope $rows $proxy $detail
