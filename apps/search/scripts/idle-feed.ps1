param([string[]]$Binaries,[string]$Fixture)
$ErrorActionPreference='Stop'
# Measure the same startup interval and query for each fresh process.
foreach ($run in 1..3) {
 foreach ($exe in $Binaries) {
    $log=Join-Path $Fixture "idle-$([guid]::NewGuid()).log"
    $p=Start-Process $exe -WindowStyle Hidden -PassThru -ArgumentList "--hidden --dry-run --no-everything --config ""$Fixture\config"" --test-script ""$Fixture\script"" --log ""$log"""
    foreach ($second in 1..3) {
        $delay=1000*$second-((Get-Date)-$p.StartTime).TotalMilliseconds
        if ($delay -gt 0) { Start-Sleep -Milliseconds ([int]$delay) }
        $p.Refresh()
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
        [pscustomobject]@{Exe=$exe;Run=$run;Second=$second;PID=$p.Id;WS=$ws;Private=$commit;Processes=$ids.Count;TreeWS=$treeWS;TreePrivate=$treeCommit}
    }
    $p.WaitForExit()
    if ($p.ExitCode -ne 0 -or !(Select-String -Path $log -SimpleMatch -Pattern 'EXIT 0')) {throw "Failed $log"}
 }
}
