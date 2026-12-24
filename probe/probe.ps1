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
$f = New-Object F; $f.Text = "Probe"; $null = $f.Handle
Start-Process notepad; Start-Sleep 2
foreach ($v in 0, 1) {
  "== value $v"
  Value $v; [K]::Pump(1500)
  "hidden form: $($f.Take(0x4000))"; Go "hidden"; $f.Drop()
  "hidden, no NOREPEAT: $($f.Take(0))"; Go "hidden, 0"
  $f.Show(); [K]::SetForegroundWindow($f.Handle); [K]::Pump(500); Go "then in front"
  Go "again"
  $n = (Get-Process notepad)[0].MainWindowHandle; [K]::SetForegroundWindow($n); [K]::Pump(500); Go "notepad in front"
  $f.Drop(); "dropped, retaken: $($f.Take(0x4000))"; Go "retaken behind"
  $f.Drop(); [K]::SetForegroundWindow($f.Handle); [K]::Pump(300); "retaken in front: $($f.Take(0x4000))"; Go "retaken in front"
  [K]::SetForegroundWindow($n); [K]::Pump(300); Go "notepad in front"
  $f.Drop(); $f.Hide()
}
"== value 0 with waits"
Value 0; [K]::Pump(1000); "take $($f.Take(0x4000))"; foreach ($i in 1..6) { [K]::Pump(8000); Go "after $($i*10)s" }
"== kill the text input host, explorer"
$f.Drop(); Stop-Process -Name explorer -Force; Start-Sleep 5; "explorer: $((Get-Process explorer -ErrorAction SilentlyContinue).Id)"; "take $($f.Take(0x4000))"; Go "after explorer"
