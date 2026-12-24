param($v)
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms;
public class F : Form { public int Got; public bool Reg; protected override void WndProc(ref Message m){ if(m.Msg==0x312) Got++; base.WndProc(ref m);} 
  public string Take(uint mod){ Reg=K.RegisterHotKey(Handle,9,mod,0x2C); return Reg?"free":"taken "+Marshal.GetLastWin32Error(); } public void Drop(){ K.UnregisterHotKey(Handle,9); } }
public static class K {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w,out uint p);
  public static string Front(){ uint p; GetWindowThreadProcessId(GetForegroundWindow(),out p); try{return System.Diagnostics.Process.GetProcessById((int)p).ProcessName;}catch{return "none";} }
  public static void Pump(int ms){ for(int i=0;i<ms/20;i++){ Application.DoEvents(); Thread.Sleep(20);} }
  public static void Down(){ keybd_event(0x2C,0,0,IntPtr.Zero); Pump(60); keybd_event(0x2C,0,2,IntPtr.Zero); Pump(1800); }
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
function Clip { Get-Process ScreenClippingHost, SnippingTool -ErrorAction SilentlyContinue }
function Kill-Clip { [K]::Esc(); [K]::Pump(500); Clip | Stop-Process -Force; [K]::Pump(500) }
function Go($name) { $f.Got = 0; $front = [K]::Front(); [K]::Down(); "{0}: got {1}, clip: {2}, front before: {3}" -f $name, $f.Got, ((Clip).Name -join " "), $front; Kill-Clip }
"variant $v"
$f = New-Object F; $f.Text = "Probe"; $null = $f.Handle
if ($v -like "*notepad*") { Start-Process notepad; Start-Sleep 3 }
function Retake { $f.Drop(); "retake $($f.Take(0x4000))" }
if ($v -like "null*") {
  Value 0; [K]::Pump(1500)
  foreach ($i in 1..3) { "null take $([K]::Take()) got $([K]::Press()) clip: $((Clip).Name)"; Kill-Clip; [K]::Drop() }
  Retake; Go "form after null"
  exit
}
function Remove { Remove-ItemProperty $k PrintScreenKeyForSnippingEnabled -ErrorAction SilentlyContinue }
Value 1; [K]::Pump(1500); Retake
if ($v -notlike "*nopress*") { Go "1" }
if ($v -like "*remove*") { Remove; [K]::Pump(2500); Retake; if ($v -like "*look*") { Go "removed" } }
Value 0; [K]::Pump(2500); Retake; Go "0"; Go "0 again"; Retake; Go "0 retaken"
Remove; [K]::Pump(2500); Retake; Go "removed"
Value 0; [K]::Pump(2500); Retake; Go "0"
$f.Drop(); Stop-Process -Name explorer -Force; Start-Sleep 5; Retake; Go "after explorer"
Value 1; [K]::Pump(2500); Retake; Go "1 after that"; Value 0; [K]::Pump(2500); Retake; Go "0 after that"
