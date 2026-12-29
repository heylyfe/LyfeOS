$ErrorActionPreference = "Stop"
. ./.github/try-common.ps1
$conf = "$env:LOCALAPPDATA\LyfeOS\Settings"; New-Item -ItemType Directory -Force $conf | Out-Null
[IO.File]::WriteAllText("$conf\config.json", '{"version":2,"values":{"jarvis.host.model":{"type":"string","value":"lfm3-1.7b"}}}')
function Open-It {
  $script:p = Start-Process apps/settings/app/target/release/settings.exe -PassThru
  Start-Sleep 4
  $script:w = [W]::FindWindow("LyfeOS.Settings.Window", [NullString]::Value)
  if ($w -eq [IntPtr]::Zero) { throw "no window" }
  [W]::SetWindowPos($w, [IntPtr]::Zero, 0, 0, 1016, 760, 4) | Out-Null
  [W]::PostMessage($w, 0x111, 209, [IntPtr]::Zero) | Out-Null
  Start-Sleep 2
}
function Press($name) {
  $b = [W]::Child($w, $name); if ($b -eq [IntPtr]::Zero) { [W]::Names($w); throw "no button $name" }
  [W]::PostMessage($b, 0xF5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
}
function Rows { [W]::Names($w) | Where-Object { $_ -match "^(LFM|llama)" } }

function Down { 1..9 | ForEach-Object { [W]::PostMessage($w, 0x20A, [IntPtr](-120 * 65536), [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 300 }
Open-It; Down; [W]::Shot($w, "shots/1-first.png")
Press "LFM 3 1.7B: Download"; Start-Sleep -Milliseconds 900
[W]::Shot($w, "shots/2-coming.png"); Rows
Press "LFM 3 1.7B: "
Start-Sleep -Milliseconds 700; Rows; [W]::Shot($w, "shots/3-stopped.png")
Get-ChildItem "$env:LOCALAPPDATA\LyfeOS\AI" | Format-Table Name, Length
[W]::PostMessage($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; $p.WaitForExit(5000) | Out-Null
"closed: $($p.HasExited)"
Open-It; Down; Rows; [W]::Shot($w, "shots/4-again.png")
Press "LFM 3 1.7B: Go on"
foreach ($i in 1..90) { Start-Sleep 1; if (-not (Rows | Where-Object { $_ -match "Go on|Stop|Checking" })) { break } }
Rows; [W]::Shot($w, "shots/5-here.png")
Get-ChildItem "$env:LOCALAPPDATA\LyfeOS\AI" | Format-Table Name, Length
[W]::PostMessage($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
