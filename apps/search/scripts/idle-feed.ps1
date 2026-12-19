param([string[]]$Binaries,[string]$Fixture,[switch]$AfterDismissal)
$ErrorActionPreference='Stop'
if ($AfterDismissal) {
    $runDir=Join-Path $Fixture ("dismiss-"+[guid]::NewGuid())
    New-Item -ItemType Directory $runDir | Out-Null
    Copy-Item "$Fixture/config" $runDir
    @"
toggle
assert visible == true
type quarterly-live
waitfor file.source == storage 3000
waitfor file.first.title contains quarterly-live.txt 3000
wait 500
toggle
assert visible == false
assert query ==
assert count == 0
wait 5500
quit
"@ | Set-Content "$runDir/script" -Encoding utf8NoBOM
    $Fixture=$runDir
}
# Measure the same startup interval and query for each fresh process.
foreach ($run in 1..3) {
 foreach ($exe in $Binaries) {
    $log=Join-Path $Fixture "idle-$([guid]::NewGuid()).log"
    $p=Start-Process $exe -WindowStyle Hidden -PassThru -ArgumentList "--hidden --dry-run --no-everything --config ""$Fixture\config"" --test-script ""$Fixture\script"" --log ""$log"""
    $origin=$p.StartTime
    if ($AfterDismissal) {
        while (!(Test-Path $log) -or !(Select-String -Path $log -SimpleMatch 'DISMISSED idle')) {
            if ($p.HasExited) { throw "No verified dismissal in $log" }
            Start-Sleep -Milliseconds 15
        }
        Start-Sleep -Milliseconds 500
        $origin=Get-Date
    }
    foreach ($second in 1..3) {
        $delay=1000*$second-((Get-Date)-$origin).TotalMilliseconds
        if ($delay -gt 0) { Start-Sleep -Milliseconds ([int]$delay) }
        $p.Refresh()
        if ($p.HasExited) {throw "Search exited before sample $second"}
        $ws=$p.WorkingSet64
        $commit=$p.PrivateMemorySize64
        $treeWS=$ws
        $treeCommit=$commit
        $ids=@($p.Id)
        $all=Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,WorkingSetSize,PrivatePageCount,CreationDate
        for ($i=0; $i -lt $ids.Count; $i++) {
            foreach ($child in $all) {
                if ($child.ParentProcessId -eq $ids[$i] -and $child.CreationDate -ge $p.StartTime -and $child.ProcessId -notin $ids) {
                    $ids+=$child.ProcessId
                    $treeWS+=$child.WorkingSetSize
                    $treeCommit+=$child.PrivatePageCount
                }
            }
        }
        [pscustomobject]@{Exe=$exe;Dismissed=$AfterDismissal.IsPresent;Log=$log;Run=$run;Second=$second;PID=$p.Id;WS=$ws;Private=$commit;Processes=$ids.Count;TreeWS=$treeWS;TreePrivate=$treeCommit}
    }
    $p.WaitForExit()
    if ($p.ExitCode -ne 0 -or !(Select-String -Path $log -SimpleMatch -Pattern 'EXIT 0')) {throw "Failed $log"}
 }
}
