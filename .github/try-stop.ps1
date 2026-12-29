$ErrorActionPreference = "Stop"
. ./.github/try-common.ps1
$p = Start-Process apps/desktop-agent/target/debug/desktop-agent.exe -ArgumentList serve -PassThru -RedirectStandardOutput shots/out.txt -RedirectStandardError shots/err.txt
Start-Sleep 6
Get-Content shots/out.txt, shots/err.txt
[W]::Screen(1024, 768, "shots/1-before.png")
$keys = 0x11, 0x12, 0x10, 0x45
foreach ($k in $keys) { [W]::keybd_event($k, 0, 0, [UIntPtr]::Zero) }
foreach ($k in $keys) { [W]::keybd_event($k, 0, 2, [UIntPtr]::Zero) }
Start-Sleep -Milliseconds 700
[W]::Screen(1024, 768, "shots/2-stopped.png")
"runs: $(-not $p.HasExited)"
Get-Content shots/out.txt, shots/err.txt
Stop-Process -Id $p.Id
