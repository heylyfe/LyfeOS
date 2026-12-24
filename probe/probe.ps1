Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class K {
  [StructLayout(LayoutKind.Sequential)] public struct MSG { public IntPtr h; public uint m; public IntPtr w; public IntPtr l; public uint t; public int x; public int y; public uint z; }
  [DllImport("user32.dll",SetLastError=true)] public static extern bool RegisterHotKey(IntPtr w,int id,uint mod,uint vk);
  [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr w,int id);
  [DllImport("user32.dll")] static extern bool PeekMessage(out MSG m,IntPtr w,uint a,uint b,uint r);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk,byte s,uint f,IntPtr e);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr w,uint m,IntPtr a,string b,uint f,uint t,out IntPtr r);
  public static void Tell(string s){ IntPtr r; SendMessageTimeout((IntPtr)0xffff,0x1A,IntPtr.Zero,s,2,1000,out r); }
  public static string Take(){ return RegisterHotKey(IntPtr.Zero,7,0x4000,0x2C)?"free":"taken "+Marshal.GetLastWin32Error(); }
  public static void Drop(){ UnregisterHotKey(IntPtr.Zero,7); }
  public static bool Press(){ MSG m; while(PeekMessage(out m,IntPtr.Zero,0,0,1)){} keybd_event(0x2C,0,0,IntPtr.Zero); Thread.Sleep(60); keybd_event(0x2C,0,2,IntPtr.Zero); bool got=false; for(int i=0;i<25;i++){ Thread.Sleep(80); while(PeekMessage(out m,IntPtr.Zero,0,0,1)) if(m.m==0x312) got=true; } return got; }
  public static void Esc(){ keybd_event(0x1B,0,0,IntPtr.Zero); keybd_event(0x1B,0,2,IntPtr.Zero); }
}
'@
$k = "HKCU:\Control Panel\Keyboard"
function Value($v) { Set-ItemProperty $k PrintScreenKeyForSnippingEnabled $v -Type DWord }
$sw = [Diagnostics.Stopwatch]::StartNew()
function Clip { Get-Process ScreenClippingHost, SnippingTool -ErrorAction SilentlyContinue }
function Kill-Clip { [K]::Esc(); Start-Sleep -Milliseconds 500; Clip | Stop-Process -Force; Start-Sleep -Milliseconds 500 }
function Watch($name, $n) { $r = foreach ($i in 1..$n) { $x = [K]::Take(); if ($x -eq "free") { [K]::Drop() }; $x; Start-Sleep -Milliseconds 700 }; "{0,6:n1}s {1}: {2}" -f $sw.Elapsed.TotalSeconds, $name, ($r -join ",") }
function Test-Key($name) { $t = [K]::Take(); $got = [K]::Press(); "{0,6:n1}s {1}: {2}, we got it: {3}, clip: {4}" -f $sw.Elapsed.TotalSeconds, $name, $t, $got, ((Clip).Name -join " "); Kill-Clip; [K]::Drop() }
"value at the start: $((Get-ItemProperty $k).PrintScreenKeyForSnippingEnabled)"
Watch "fresh" 3; Test-Key "fresh"
Value 1; Watch "1" 5; Test-Key "1"; Test-Key "1 again"
Value 0; Watch "0" 12; Test-Key "0"; Watch "0 after a press" 6; Test-Key "0 again"
Value 1; Watch "1" 8; Test-Key "1"
Value 0; [K]::Tell("TraySettings"); Watch "0 TraySettings" 5; Test-Key "0 told"; Test-Key "0 told again"
"-- held while it changes"
Value 1; Start-Sleep 3; "take: $([K]::Take())"; "got: $([K]::Press()) clip: $((Clip).Name)"; Kill-Clip
Value 0; Start-Sleep 3; "still held, 0. got: $([K]::Press()) clip: $((Clip).Name)"; Kill-Clip
[K]::Drop(); "taken again: $([K]::Take())  got: $([K]::Press()) clip: $((Clip).Name)"; Kill-Clip
[K]::Drop(); Start-Sleep 1; "after 1 s: $([K]::Take())  got: $([K]::Press()) clip: $((Clip).Name)"; Kill-Clip
[K]::Drop(); Start-Sleep 5; "after 5 s: $([K]::Take())  got: $([K]::Press()) clip: $((Clip).Name)"; Kill-Clip; [K]::Drop()
