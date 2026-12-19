param([Parameter(Mandatory)][string]$Release)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$false
$dir=Join-Path $env:TEMP ("feed-acl-"+[guid]::NewGuid())
$root=Join-Path $dir 'root'
$child=Join-Path $root 'child'
New-Item -ItemType Directory $child | Out-Null
Set-Content "$root\public.txt" 'fixture'
Set-Content "$child\private.txt" 'fixture'
$me=[Security.Principal.WindowsIdentity]::GetCurrent().User
function Test-ReadDenied([string]$Path,[scriptblock]$Test) {
    $original=Get-Acl -LiteralPath $Path
    $blocked=Get-Acl -LiteralPath $Path
    $blocked.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($me,'ReadData','Deny'))
    try {
        Set-Acl -LiteralPath $Path -AclObject $blocked
        & $Test
    } finally { Set-Acl -LiteralPath $Path -AclObject $original }
}
function New-TestSnapshot {
    & "$Release\storage-cli.exe" scan $root --cache "$dir\snapshot"
    if ($LASTEXITCODE) { throw 'scan failed' }
}
function Test-Rejected {
    & "$Release\storage-feed.exe" "$dir\snapshot" "$dir\rejected" 2>&1 | Out-String | Write-Output
    if (!$LASTEXITCODE -or (Test-Path "$dir\rejected")) { throw 'unsafe publication' }
}
New-TestSnapshot
Test-ReadDenied "$dir\snapshot" { Test-Rejected }
1..2 | ForEach-Object {
    & "$Release\storage-feed.exe" "$dir\snapshot" "$dir\feed"
    if ($LASTEXITCODE) {throw 'export failed'}
    $acl=Get-Acl "$dir\feed"
    $rules=$acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])
    if (!$acl.AreAccessRulesProtected -or $rules.Count -ne 1 -or $rules[0].IdentityReference.Value -ne 'S-1-3-4' -or $acl.GetOwner([Security.Principal.SecurityIdentifier]).Value -ne $me.Value) {throw "unexpected ACL $($acl.Sddl)"}
    Write-Output "Protected owner-only feed $_"
}
Test-ReadDenied $child { New-TestSnapshot; Test-Rejected }
Test-ReadDenied $root { New-TestSnapshot; Test-Rejected }
