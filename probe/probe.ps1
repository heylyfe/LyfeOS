Add-Type -ReferencedAssemblies System.Drawing,System.Windows.Forms -TypeDefinition @'
using System; using System.Drawing; using System.Text; using System.Windows.Forms; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class P {
  delegate bool E(IntPtr w, IntPtr d);
  [StructLayout(LayoutKind.Sequential)] struct R { public int L,T,Ri,B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(E e, IntPtr d);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint id);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out R r);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr w, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, IntPtr extra);
  public static void Chord(byte vk){ foreach(byte k in new byte[]{0x11,0x12,vk}) keybd_event(k,0,0,IntPtr.Zero); foreach(byte k in new byte[]{vk,0x12,0x11}) keybd_event(k,0,2,IntPtr.Zero); }
  public static void CtrlA(){ keybd_event(0x11,0,0,IntPtr.Zero); Key(0x41); keybd_event(0x11,0,2,IntPtr.Zero); System.Threading.Thread.Sleep(100);}
  public static void Key(byte vk) { keybd_event(vk,0,0,IntPtr.Zero); System.Threading.Thread.Sleep(60); keybd_event(vk,0,2,IntPtr.Zero); System.Threading.Thread.Sleep(120);}
  public static string List() { var o=new StringBuilder(); EnumWindows((w,d)=>{ R r; uint id; if(IsWindowVisible(w)&&GetWindowRect(w,out r)&&r.Ri>r.L&&r.B>r.T){ GetWindowThreadProcessId(w,out id); var c=new StringBuilder(200); GetClassName(w,c,200); var t=new StringBuilder(200); GetWindowText(w,t,200); string n="?"; try{n=System.Diagnostics.Process.GetProcessById((int)id).ProcessName;}catch{} o.AppendLine((w==GetForegroundWindow()?"* ":"  ")+n+" | "+c+" | "+t+" | "+(r.Ri-r.L)+"x"+(r.B-r.T)); } return true;},IntPtr.Zero); return o.ToString(); }
  public static IntPtr Win(int pid){ IntPtr b=IntPtr.Zero; EnumWindows((w,d)=>{uint id; GetWindowThreadProcessId(w,out id); R r; if(id==pid&&IsWindowVisible(w)&&GetWindowRect(w,out r)&&r.Ri-r.L>100) b=w; return true;},IntPtr.Zero); return b; }
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr w,uint m,IntPtr a,string b,uint f,uint t,out IntPtr r);
  public static void Tell(){ IntPtr r; SendMessageTimeout((IntPtr)0xffff,0x1A,IntPtr.Zero,"Control Panel\\Keyboard",2,1000,out r); }
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p,IntPtr a,string c,string t);
  public static void Press(IntPtr w,string t){ var b=FindWindowEx(w,IntPtr.Zero,null,t); Console.WriteLine("button "+b); PostMessage(b,0xF5,IntPtr.Zero,IntPtr.Zero); }
  public static void Shot(IntPtr w,string f){ R r; GetWindowRect(w,out r); using(var b=new Bitmap(r.Ri-r.L,r.B-r.T)){ using(var g=Graphics.FromImage(b)){ var dc=g.GetHdc(); PrintWindow(w,dc,2); g.ReleaseHdc(dc);} b.Save(f);} }
  public static void Screen(string f){ var s=System.Windows.Forms.Screen.PrimaryScreen.Bounds; using(var b=new Bitmap(s.Width,s.Height)){ using(var g=Graphics.FromImage(b)) g.CopyFromScreen(0,0,0,0,b.Size); b.Save(f);} }
  public static void Glyphs(string f){ using(var b=new Bitmap(700,300)) using(var g=Graphics.FromImage(b)) { g.Clear(Color.White); int y=5; foreach(var face in new[]{"Yu Gothic UI","Segoe UI"}) foreach(int cp in new[]{0x5C,0x2216,0x29F5,0xFF3C,0xFE68}) { using(var ft=new Font(face,14,GraphicsUnit.Pixel)) TextRenderer.DrawText(g,face+" "+cp.ToString("X")+"  C:"+(char)cp+"Users"+(char)cp+"Marie"+(char)cp+"Documents",ft,new Point(5,y),Color.Black,TextFormatFlags.NoPrefix); y+=28; } b.Save(f);} }
  public static int Width(string t,int px,bool bold){ using(var b=new Bitmap(10,10)) using(var g=Graphics.FromImage(b)) using(var ft=new Font("Yu Gothic UI",px,bold?FontStyle.Bold:FontStyle.Regular,GraphicsUnit.Pixel)) return TextRenderer.MeasureText(g,t,ft,new Size(9999,99),TextFormatFlags.NoPadding|TextFormatFlags.NoPrefix|TextFormatFlags.SingleLine).Width; }
}
'@
$o = "$env:RUNNER_TEMP\probe"; New-Item -ItemType Directory -Force $o | Out-Null
$pack = "$env:RUNNER_TEMP\build\LyfeOS-pack-0.1.0\setup.exe"; $root = "$env:LOCALAPPDATA\Programs\LyfeOS"
$k = "HKCU:\Control Panel\Keyboard"
function Ours { Get-Process helper, session, launcher, notepad, archive, screenshot -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$root*" } | ForEach-Object { "   $($_.Name) $($_.Id)" } }
function Look { [P]::List() -split "`n" | Where-Object { $_ -match '\S' -and $_ -notmatch "Progman|Shell_Tray|Narrator|EdgeUi" } }
function Try-Key($name) {
  "-- $name"; [P]::Key(0x2C); Start-Sleep 4; Look
  "   processes: $((Get-Process screenshot, SnippingTool, ScreenClippingHost -ErrorAction SilentlyContinue).Name)"
  [P]::Key(0x1B); Start-Sleep 1; [P]::Key(0x1B)
  Get-Process SnippingTool, ScreenClippingHost, screenshot -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
}
& $pack install --yes --plain | Select-Object -Last 3
foreach ($a in "helper", "session", "launcher") { & $pack features $a --on startup --yes --plain | Select-Object -Last 1 }
Set-ItemProperty $k PrintScreenKeyForSnippingEnabled 1 -Type DWord
foreach ($a in "session", "helper", "launcher") { & "$root\$a\launch.exe"; Start-Sleep 2 }
"== print screen"
Ours; Look
"-- Ctrl+Alt+T"; [P]::Chord(0x54); Start-Sleep 4; Look; Get-Process screenshot -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
Try-Key "on, Snipping Tool"
$set = (Get-ChildItem "$root\settings\releases\*\payload\settings\settings.exe")[0].FullName
Set-ItemProperty $k PrintScreenKeyForSnippingEnabled 0 -Type DWord; Start-Sleep 3
Try-Key "off without a word to Helper"
Start-Process $set "--print-screen" -Wait; Start-Sleep 2
Try-Key "after Settings said so"
Try-Key "again"
"== repair"
& "$root\notepad\launch.exe"; Start-Sleep 3; Ours
& $pack repair helper session launcher notepad --yes --plain 2>$null; "exit $LASTEXITCODE"; Start-Sleep 5; Ours
Try-Key "after the repair"
"== repair, nothing open"
Get-Process helper, session, launcher -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$root*" } | Stop-Process -Force; Start-Sleep 1
& $pack repair helper session launcher --yes --plain | Select-Object -Last 3; Start-Sleep 5; Ours
"== archive"
$arc = (Get-ChildItem "$root\archive\releases\*\payload\archive\archive.exe")[0].FullName
"hi" | Set-Content D:\a.txt; Compress-Archive D:\a.txt D:\a.zip
Start-Process $arc "D:\a.zip"; Start-Sleep 4; [P]::List()
& $pack repair archive --yes --plain 2>$null; "exit $LASTEXITCODE"
Get-Process archive | Stop-Process
Push-Location D:\; & $arc extract D:\a.zip D:\out; "extract exit $LASTEXITCODE"; Get-ChildItem D:\out -Recurse -Name; Pop-Location
