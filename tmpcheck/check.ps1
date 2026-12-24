$ErrorActionPreference="Continue"
$exe="apps\settings\app\target\debug\settings.exe"; $out="$env:RUNNER_TEMP\out"; mkdir $out -Force|Out-Null
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;using System.Text;using System.Drawing;using System.Collections.Generic;using System.Runtime.InteropServices;
public static class L{ public delegate bool E(IntPtr w,IntPtr d);
[StructLayout(LayoutKind.Sequential)]public struct R{public int L,T,Ri,B;}
[DllImport("user32.dll")]static extern bool EnumChildWindows(IntPtr p,E e,IntPtr d);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]static extern int GetWindowText(IntPtr w,StringBuilder s,int n);
[DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr FindWindow(string c,string t);
[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr w,IntPtr a,int x,int y,int cx,int cy,uint f);
[DllImport("user32.dll")]public static extern IntPtr GetForegroundWindow();[DllImport("user32.dll")]public static extern uint GetWindowThreadProcessId(IntPtr w,out uint p);
public static string Front(){uint p;R r;var w=GetForegroundWindow();GetWindowThreadProcessId(w,out p);GetWindowRect(w,out r);return p+" "+r.L+","+r.T+","+r.Ri+","+r.B;}
[DllImport("user32.dll")]static extern bool GetWindowRect(IntPtr w,out R r);
[DllImport("user32.dll")]static extern bool PrintWindow(IntPtr w,IntPtr dc,uint f);
[DllImport("user32.dll")]static extern bool SetCursorPos(int x,int y);
[DllImport("user32.dll")]static extern void mouse_event(uint f,int x,int y,int d,IntPtr e);
[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr w,uint m,IntPtr a,IntPtr b);
public static List<string> Names(IntPtr w){var l=new List<string>();EnumChildWindows(w,(c,d)=>{var s=new StringBuilder(300);GetWindowText(c,s,300);if(s.Length>0)l.Add(c+"|"+s);return true;},IntPtr.Zero);return l;}
public static void Click(int x,int y){SetCursorPos(x,y);System.Threading.Thread.Sleep(100);mouse_event(2,0,0,0,IntPtr.Zero);mouse_event(4,0,0,0,IntPtr.Zero);System.Threading.Thread.Sleep(1500);}
public static void Press(IntPtr c){PostMessage(c,0x201,(IntPtr)1,(IntPtr)0x00080008);PostMessage(c,0x202,(IntPtr)0,(IntPtr)0x00080008);System.Threading.Thread.Sleep(2500);}
public static void Shot(IntPtr w,string f){R r;GetWindowRect(w,out r);using(var b=new Bitmap(r.Ri-r.L,r.B-r.T)){using(var g=Graphics.FromImage(b)){var dc=g.GetHdc();PrintWindow(w,dc,2);g.ReleaseHdc(dc);}b.Save(f);}}
}
'@
function Reg($p,$n){ "$n = " + (Get-ItemProperty "Registry::$p" -ErrorAction SilentlyContinue).$n }
"=== measure"
foreach($t in @(@(0,85,"steady 10 ms"),@(20,85,"every 20th 30 ms"),@(0,30,"closed early"))){
  $g=Start-Process tmpcheck\game.exe -ArgumentList $t[0],$t[1] -PassThru -WindowStyle Hidden; Start-Sleep 2
  "game $($g.Id) gone=$($g.HasExited) code=$($g.ExitCode); in front: $([L]::Front())"
  $p=New-Object Diagnostics.ProcessStartInfo $exe,"--measure"; $p.UseShellExecute=$false; $p.CreateNoWindow=$true; $p.RedirectStandardError=$true
  $m=[Diagnostics.Process]::Start($p); $said=$m.StandardError.ReadToEnd(); $m.WaitForExit()
  $c=[BitConverter]::ToUInt32([BitConverter]::GetBytes($m.ExitCode),0); "$($t[2]): code $c average $([math]::Floor($c/65536)/10) slow $(($c -band 0xffff)/10)"; $said
  if(!$g.HasExited){$g.Kill()}
  if($c -eq 2){ break }
}
logman query -ets | Select-String LyfeOS
"=== senders"
& $exe --tracking -recall -paint -tips -remote | Out-Null; Start-Sleep 2
Reg "HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI" DisableAIDataAnalysis
Reg "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint" DisableCocreator
Reg "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer" AllowOnlineTips
Reg "HKLM\SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services" fAllowToGetHelp
Start-Process $exe -ArgumentList "--tracking +recall +paint +tips +remote" -Wait
"after: " + (Reg "HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI" DisableAIDataAnalysis) + (Reg "HKLM\SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services" fAllowToGetHelp)
"=== whole pc"
$net="HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}"
Get-ChildItem "Registry::$net" -ErrorAction SilentlyContinue | %{ "$($_.PSChildName) $($_.GetValue('DriverDesc')) EEE=$($_.GetValue('*EEE'))" }
Set-ItemProperty "Registry::$net\0000" "*EEE" "1"
foreach($w in "-cable-sleep","+cable-sleep","-fast-start","+fast-start"){ Start-Process $exe -ArgumentList "--whole-pc $w" -Wait; "$w -> " + (Reg "$net\0000" "*EEE") + "; " + (Reg "HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Power" HiberbootEnabled) }
$bad=Start-Process $exe -ArgumentList "--whole-pc -WinDefend" -Wait -PassThru; "wrong word ends with $($bad.ExitCode)"
"=== event log"
$q="*[System[(Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID=41) and TimeCreated[timediff(@SystemTime) <= 2592000000]]]"
foreach($p in "Microsoft-Windows-WER-SystemErrorReporting","Microsoft-Windows-WHEA-Logger","Microsoft-Windows-Kernel-Power","EventLog"){ "$p " + @(Get-WinEvent -LogName System -FilterXPath "*[System[(Provider[@Name='$p']) and TimeCreated[timediff(@SystemTime) <= 2592000000]]]" -ErrorAction SilentlyContinue | Group-Object Id | %{ "$($_.Name)x$($_.Count)" }) }
"=== a made-up sudden stop, written through the provider"
try{ New-WinEvent -ProviderName Microsoft-Windows-Kernel-Power -Id 41 -Payload @() -ErrorAction Stop }catch{ "$_".Substring(0,[Math]::Min(200,"$_".Length)) }
"=== window"
$p=Start-Process $exe -PassThru; Start-Sleep 6
$w=[L]::FindWindow("LyfeOS.Settings.Window",[NullString]::Value); [L]::SetWindowPos($w,[IntPtr]::Zero,0,0,1000,760,0x4)|Out-Null; Start-Sleep 1
[L]::Shot($w,"$out\home.png")
$places=@{sound=228;games=536;privacy=580;checkup=668}
function State { foreach($s in @(@("SUB_SLEEP","94ac6d29-73ce-41a6-809f-6363ba21b47e","hybrid"),@("2a737441-1930-4402-8d77-b2bebba308a3","48e6b7a6-50f5-4782-a5d4-53bb8f07e226","usb"),@("SUB_PCIEXPRESS","ee12f906-d277-404b-b6da-e5fa1a576df5","link"))){ "$($s[2]): " + ((powercfg /q SCHEME_CURRENT $s[0] $s[1] | Select-String "AC Power|GUID Alias|Power Setting GUID") -join " / ") }
 "overlay: " + (Reg "HKLM\SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes" ActiveOverlayAcPowerScheme); "games: " + (Reg "HKCU\Software\Microsoft\DirectX\UserGpuPreferences" DirectXUserGlobalSettings) }
State
foreach($n in "checkup","sound","games","privacy"){
  [L]::SetWindowPos($w,[IntPtr]::Zero,0,0,1000,760,0x4)|Out-Null; Start-Sleep 1
  [L]::Click(120,$places[$n]); [L]::SetWindowPos($w,[IntPtr]::Zero,0,0,1000,1400,0x404)|Out-Null; Start-Sleep 2; [L]::Shot($w,"$out\$n.png")
  $all=[L]::Names($w); "--- $n"; $all | ?{ $_ -match "USB|SSD|copy of my|Power mode|window|cable|Start faster|Measure|search for" }
  foreach($want in "USB devices","copy of my work","Graphics card and SSD","Power mode of Windows","Less delay"){ $hit=@($all|?{ $_ -match $want }); if($hit.Count){ $c=$hit[$hit.Count-1]; if($want -match "Graphics|Power"){ $c=@($hit|?{$_ -match "Off|Fastest"})[0] }; if($c){ "press $c"; [L]::Press([IntPtr][int64]($c.Split("|")[0])) } } }
  [L]::Shot($w,"$out\$n-after.png")
}
State
$p.Kill()
