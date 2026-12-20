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
$engineAssembly = [Microsoft.WinGet.Client.Engine.PSObjects.PSCatalogPackage].Assembly
$factoryType = $engineAssembly.GetType('Microsoft.WinGet.Client.Engine.Helpers.ManagementDeploymentFactory', $true)
$flags = [Reflection.BindingFlags]::Public -bor [Reflection.BindingFlags]::Static -bor [Reflection.BindingFlags]::Instance
$factory = $factoryType.GetProperty('Instance', $flags).GetValue($null)
$manager = $null

function Invoke-Factory([string]$Name) {
    $method = $factoryType.GetMethods($flags) | Where-Object { $_.Name -eq $Name -and $_.GetParameters().Count -eq 0 } | Select-Object -First 1
    if ($null -eq $method) {
        throw "COM factory method not found: $Name"
    }
    return $method.Invoke($factory, @())
}

function Connect-Catalog($CatalogReference) {
    if ($null -eq $CatalogReference.PSObject.Properties['AcceptSourceAgreements']) {
        throw 'Catalog does not expose the source-agreement safety property.'
    }
    $CatalogReference.AcceptSourceAgreements = $false
    $result = $CatalogReference.Connect()
    if ($result.Status.ToString() -ne 'Ok') {
        throw "Catalog connection failed: $($result.Status)"
    }
    return $result.PackageCatalog
}

function New-FindOptions([string]$Value, [string]$Field, [string]$Match, [bool]$UseSelector, [Nullable[uint32]]$Limit) {
    $options = Invoke-Factory 'CreateFindPackagesOptions'
    $filter = Invoke-Factory 'CreatePackageMatchFilter'
    $filter.Field = [Microsoft.Management.Deployment.PackageMatchField]::$Field
    $filter.Option = [Microsoft.Management.Deployment.PackageFieldMatchOption]::$Match
    $filter.Value = $Value
    if ($UseSelector -and $null -ne $options.PSObject.Properties['Selectors']) {
        $null = $options.Selectors.Add($filter)
    } else {
        $null = $options.Filters.Add($filter)
    }
    if ($null -ne $Limit -and $null -ne $options.PSObject.Properties['ResultLimit']) {
        $options.ResultLimit = $Limit.Value
    }
    return $options
}

function Find-CatalogPackages($Catalog, $Options) {
    $result = $Catalog.FindPackages($Options)
    if ($result.Status.ToString() -ne 'Ok') {
        throw "FindPackages failed: $($result.Status)"
    }
    return @($result.Matches)
}

function New-Row($Package) {
    $installed = $Package.InstalledVersion
    $available = $Package.DefaultInstallVersion
    $current = ''
    if ($null -ne $installed) {
        $current = [string]$installed.Version
    }
    $availableVersion = ''
    $sourceName = ''
    $publisher = ''
    if ($null -ne $available) {
        $availableVersion = [string]$available.Version
        $publisher = [string]$available.Publisher
        if ($null -ne $available.PackageCatalog) {
            $sourceName = [string]$available.PackageCatalog.Info.Name
        }
    }
    return [pscustomobject]@{
        id = [string]$Package.Id
        name = [string]$Package.Name
        current_version = $current
        available_version = $availableVersion
        source = $sourceName
        publisher = $publisher
        update_available = [bool]$Package.IsUpdateAvailable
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

$manager = Invoke-Factory 'CreatePackageManager'
$rows = @()
$proxy = $null
$detail = 'com-catalog'
switch ($Operation) {
    'list-installed' {
        $reference = $manager.GetLocalPackageCatalog([Microsoft.Management.Deployment.LocalPackageCatalog]::InstalledPackages)
        $catalog = Connect-Catalog $reference
        $options = New-FindOptions '' 'CatalogDefault' 'ContainsCaseInsensitive' $true $null
        $matches = @(Find-CatalogPackages $catalog $options)
        foreach ($match in $matches) {
            $rows += New-Row $match.CatalogPackage
        }
    }
    'search' {
        $references = @($manager.GetPackageCatalogs() | Where-Object { $_.Info.Name -eq $Source })
        if ($references.Count -eq 0) {
            throw "Source catalog not found: $Source"
        }
        foreach ($reference in $references) {
            $catalog = Connect-Catalog $reference
            $options = New-FindOptions $Query 'CatalogDefault' 'ContainsCaseInsensitive' $true 20
            $matches = @(Find-CatalogPackages $catalog $options)
            foreach ($match in $matches) {
                $rows += New-Row $match.CatalogPackage
            }
        }
    }
    'show' {
        $references = @($manager.GetPackageCatalogs() | Where-Object { $_.Info.Name -eq $Source })
        if ($references.Count -eq 0) {
            throw "Source catalog not found: $Source"
        }
        foreach ($reference in $references) {
            $catalog = Connect-Catalog $reference
            $options = New-FindOptions $PackageId 'Id' 'Equals' $false 2
            $matches = @(Find-CatalogPackages $catalog $options)
            foreach ($match in $matches) {
                $rows += New-Row $match.CatalogPackage
            }
        }
        if ($rows.Count -eq 0) {
            throw 'No exact package was returned.'
        }
        $detail = 'com-default-install-version'
    }
    'check-updates' {
        $references = @($manager.GetPackageCatalogs() | Where-Object { $_.Info.Name -eq $Source })
        if ($references.Count -eq 0) {
            throw "Source catalog not found: $Source"
        }
        $compositeOptions = Invoke-Factory 'CreateCreateCompositePackageCatalogOptions'
        $compositeOptions.CompositeSearchBehavior = [Microsoft.Management.Deployment.CompositeSearchBehavior]::RemotePackagesFromAllCatalogs
        foreach ($reference in $references) {
            $null = $compositeOptions.Catalogs.Add($reference)
        }
        $compositeReference = $manager.CreateCompositePackageCatalog($compositeOptions)
        $catalog = Connect-Catalog $compositeReference
        $options = New-FindOptions '' 'CatalogDefault' 'ContainsCaseInsensitive' $true $null
        $matches = @(Find-CatalogPackages $catalog $options)
        foreach ($match in $matches) {
            if ($match.CatalogPackage.IsUpdateAvailable) {
                $rows += New-Row $match.CatalogPackage
            }
        }
        $detail = 'com-composite-is-update-available'
    }
    'install-startup' {
        $null = Invoke-Factory 'CreateInstallOptions'
        $proxy = 'com-install-options'
        $detail = 'startup only; no install method was invoked'
    }
    'uninstall-startup' {
        $null = Invoke-Factory 'CreateUninstallOptions'
        $proxy = 'com-uninstall-options'
        $detail = 'startup only; no uninstall method was invoked'
    }
}
Write-Envelope $rows $proxy $detail
