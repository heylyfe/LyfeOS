$ErrorActionPreference = "Stop"
. ./.github/try-common.ps1
$conf = "$env:LOCALAPPDATA\LyfeOS\Settings"; New-Item -ItemType Directory -Force $conf | Out-Null
'{"version":2,"values":{"jarvis.host.model":{"type":"string","value":"qwen3-0.6b"}}}' | Set-Content "$conf\config.json" -Encoding utf8NoBOM
function Open-It {
  $script:p = Start-Process apps/settings/app/target/release/settings.exe -PassThru
  Start-Sleep 4
  $script:w = [W]::FindWindow("LyfeOS.Settings.Window", $null)
  if ($w -eq 0) { throw "no window" }
  [W]::SetWindowPos($w, 0, 0, 0, 1016, 760, 4) | Out-Null
  [W]::PostMessage($w, 0x111, 209, 0) | Out-Null
  Start-Sleep 2
}
function Press($name) {
  $b = [W]::Child($w, $name); if ($b -eq 0) { [W]::Names($w); throw "no button $name" }
  [W]::PostMessage($b, 0xF5, 0, 0) | Out-Null
}
function Rows { [W]::Names($w) | Where-Object { $_ -match "^(Qwen3|llama)" } }
Open-It; [W]::Names($w); [W]::Shot($w, "shots/1-first.png")
Press "Qwen3 0.6B: Download"; Press "llama.cpp b13708: Download"
Start-Sleep -Milliseconds 1200; Rows; [W]::Shot($w, "shots/2-coming.png")
Start-Sleep -Milliseconds 600
if ([W]::Child($w, "Qwen3 0.6B: ") -ne 0) { Press "Qwen3 0.6B: " }
Start-Sleep 1; Rows; [W]::Shot($w, "shots/3-stopped.png")
Get-ChildItem "$env:LOCALAPPDATA\LyfeOS\AI" | Format-Table Name, Length
[W]::PostMessage($w, 0x10, 0, 0) | Out-Null; $p.WaitForExit(5000) | Out-Null
"closed: $($p.HasExited)"
Open-It; Rows; [W]::Shot($w, "shots/4-again.png")
if ([W]::Child($w, "Qwen3 0.6B: Go on") -ne 0) { Press "Qwen3 0.6B: Go on" }
if ([W]::Child($w, "llama.cpp b13708: Go on") -ne 0) { Press "llama.cpp b13708: Go on" }
$until = (Get-Date).AddMinutes(6)
while ((Get-Date) -lt $until) {
  Start-Sleep 1
  if (@(Rows | Where-Object { $_ -match "Remove$" }).Count -eq 2 -and -not (Rows | Where-Object { $_ -match "Go on|Stop|Checking" })) { break }
}
Rows; [W]::Shot($w, "shots/5-here.png")
Get-ChildItem "$env:LOCALAPPDATA\LyfeOS\AI" | Format-Table Name, Length
if (-not (Test-Path "$env:LOCALAPPDATA\LyfeOS\AI\Qwen3-0.6B-Q4_K_M.gguf")) { throw "no model" }
[W]::PostMessage($w, 0x10, 0, 0) | Out-Null
