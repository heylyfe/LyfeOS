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
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f,int x,int y,int d,IntPtr e);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w,int h);
  public static void Click(IntPtr w,int x,int y){ R r; GetWindowRect(w,out r); SetCursorPos(r.L+x,r.T+y); System.Threading.Thread.Sleep(100); mouse_event(2,0,0,0,IntPtr.Zero); mouse_event(4,0,0,0,IntPtr.Zero); System.Threading.Thread.Sleep(300);}
  public static void Key(byte vk) { keybd_event(vk,0,0,IntPtr.Zero); System.Threading.Thread.Sleep(60); keybd_event(vk,0,2,IntPtr.Zero); System.Threading.Thread.Sleep(120);}
  public static string List() { var o=new StringBuilder(); EnumWindows((w,d)=>{ R r; uint id; if(IsWindowVisible(w)&&GetWindowRect(w,out r)&&r.Ri>r.L&&r.B>r.T){ GetWindowThreadProcessId(w,out id); var c=new StringBuilder(200); GetClassName(w,c,200); var t=new StringBuilder(200); GetWindowText(w,t,200); string n="?"; try{n=System.Diagnostics.Process.GetProcessById((int)id).ProcessName;}catch{} o.AppendLine((w==GetForegroundWindow()?"* ":"  ")+n+" | "+c+" | "+t+" | "+(r.Ri-r.L)+"x"+(r.B-r.T)); } return true;},IntPtr.Zero); return o.ToString(); }
  public static IntPtr Win(int pid){ IntPtr b=IntPtr.Zero; EnumWindows((w,d)=>{uint id; GetWindowThreadProcessId(w,out id); R r; if(id==pid&&IsWindowVisible(w)&&GetWindowRect(w,out r)&&r.Ri-r.L>100) b=w; return true;},IntPtr.Zero); return b; }
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr w,uint m,IntPtr a,string b,uint f,uint t,out IntPtr r);
  public static void Tell(){ IntPtr r; SendMessageTimeout((IntPtr)0xffff,0x1A,IntPtr.Zero,"Control Panel\\Keyboard",2,1000,out r); }
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p,IntPtr a,string c,string t);
  public static void Press(IntPtr w,string t){ var b=FindWindowEx(w,IntPtr.Zero,null,t); Console.WriteLine("button "+b); PostMessage(b,0xF5,IntPtr.Zero,IntPtr.Zero); }
  public static void Shot(IntPtr w,string f){ R r; GetWindowRect(w,out r); using(var b=new Bitmap(r.Ri-r.L,r.B-r.T)){ using(var g=Graphics.FromImage(b)){ var dc=g.GetHdc(); PrintWindow(w,dc,2); g.ReleaseHdc(dc);} b.Save(f);} }
  public static void Screen(string f){ var s=System.Windows.Forms.Screen.PrimaryScreen.Bounds; using(var b=new Bitmap(s.Width,s.Height)){ using(var g=Graphics.FromImage(b)) g.CopyFromScreen(0,0,0,0,b.Size); b.Save(f);} }
  [StructLayout(LayoutKind.Sequential)] struct AB { public int cb; public IntPtr h; public uint m; public uint e; public R r; public IntPtr l; }
  [DllImport("shell32.dll")] static extern IntPtr SHAppBarMessage(uint m, ref AB d);
  public static string Taskbar(){ var d=new AB(); d.cb=Marshal.SizeOf(typeof(AB)); var s=SHAppBarMessage(4,ref d).ToInt64(); R r; var w=FindWindowEx(IntPtr.Zero,IntPtr.Zero,"Shell_TrayWnd",null); GetWindowRect(w,out r); var a=new R(); SPIR(0x30,0,ref a,0); return "state="+s+" (1=hides) taskbar="+w+" "+r.T+"-"+r.B+" work area "+(a.Ri-a.L)+"x"+(a.B-a.T); }
  [DllImport("user32.dll",EntryPoint="SystemParametersInfoW")] static extern bool SPIR(uint a,uint b,ref R c,uint d);
  public static IntPtr Class(string c){ return FindWindowEx(IntPtr.Zero,IntPtr.Zero,c,null); }
  public static string Bar(){ var w=Class("LyfeOS.Widgets.Bar"); R r; GetWindowRect(w,out r); return "bar "+w+" visible="+IsWindowVisible(w)+" "+r.L+","+r.T+" "+(r.Ri-r.L)+"x"+(r.B-r.T); }
  public static void At(int x,int y,bool right){ SetCursorPos(x-3,y); System.Threading.Thread.Sleep(60); SetCursorPos(x,y); System.Threading.Thread.Sleep(500); uint d=right?8u:2u; mouse_event(d,0,0,0,IntPtr.Zero); mouse_event(d*2,0,0,0,IntPtr.Zero); System.Threading.Thread.Sleep(900);}
  public static void Over(int x,int y){ SetCursorPos(x-3,y); System.Threading.Thread.Sleep(60); SetCursorPos(x,y); System.Threading.Thread.Sleep(1200);}
  [StructLayout(LayoutKind.Sequential)] struct HC { public int cb; public int f; public IntPtr s; }
  [DllImport("user32.dll",EntryPoint="SystemParametersInfoW")] static extern bool SPI(uint a,uint b,ref HC c,uint d);
  public static void Contrast(bool on){ var h=new HC(); h.cb=Marshal.SizeOf(typeof(HC)); SPI(0x42,(uint)h.cb,ref h,0); h.f=on?(h.f|1):(h.f&~1); SPI(0x43,(uint)h.cb,ref h,2); }
  public static void Glyphs(string f){ using(var b=new Bitmap(700,300)) using(var g=Graphics.FromImage(b)) { g.Clear(Color.White); int y=5; foreach(var face in new[]{"Yu Gothic UI","Segoe UI"}) foreach(int cp in new[]{0x5C,0x2216,0x29F5,0xFF3C,0xFE68}) { using(var ft=new Font(face,14,GraphicsUnit.Pixel)) TextRenderer.DrawText(g,face+" "+cp.ToString("X")+"  C:"+(char)cp+"Users"+(char)cp+"Marie"+(char)cp+"Documents",ft,new Point(5,y),Color.Black,TextFormatFlags.NoPrefix); y+=28; } b.Save(f);} }
  public static int Width(string t,int px,bool bold){ using(var b=new Bitmap(10,10)) using(var g=Graphics.FromImage(b)) using(var ft=new Font("Yu Gothic UI",px,bold?FontStyle.Bold:FontStyle.Regular,GraphicsUnit.Pixel)) return TextRenderer.MeasureText(g,t,ft,new Size(9999,99),TextFormatFlags.NoPadding|TextFormatFlags.NoPrefix|TextFormatFlags.SingleLine).Width; }
}
'@

$o = "$env:RUNNER_TEMP\probe"; New-Item -ItemType Directory -Force $o | Out-Null
$exe = "D:\t\release\widgets.exe"
$d = "$env:APPDATA\LyfeOS\Widgets"; New-Item -ItemType Directory -Force "$d\Mine" | Out-Null
function Bar($on, $alone) { [IO.File]::WriteAllText("$d\bar.json", ('{"on":' + $on + ',"alone":' + $alone + ',"places":[],"kept":[{"file":"C:\\Windows\\explorer.exe"}]}')) }
function Say($what) { "{0,-34} {1} | {2} | note {3} | {4} running" -f $what, [P]::Taskbar(), [P]::Bar(), (Test-Path "$d\taskbar.txt"), @(Get-Process widgets -ErrorAction SilentlyContinue).Count }
function Launch { $script:p = Start-Process $exe -PassThru; $null = $p.Handle; Start-Sleep 5 }
function Main { Get-CimInstance Win32_Process -Filter "Name='widgets.exe'" | Where-Object { $_.CommandLine -notmatch 'guard' } | ForEach-Object { $_.ProcessId } }

"== beside"
Bar "true" "false"; Start-Process notepad; Start-Sleep 5; Say "before"; Launch; Say "beside"
Stop-Process -Id (Main) -Force; Start-Sleep 2; Say "killed"
"== away"
Bar "true" "true"; Launch; Say "away"; [P]::Screen("$o\20-away.png")
"== clicks on Notepad: minimise, back"
$x = 0; foreach ($try in 660) { $x = $try }
[P]::List() -split "`n" | Select-String "notepad"
[P]::At(658, 738, $false); [P]::Screen("$o\21-click1.png"); [P]::At(658, 738, $false); [P]::Screen("$o\22-click2.png")
"== mouse at the edge under an island, then between two"
[P]::Over(400, 767); Start-Sleep 1; Say "under an island"; [P]::Screen("$o\23-under.png")
[P]::Over(20, 767); Start-Sleep 1; Say "beside the islands"; [P]::Screen("$o\24-edge.png")
[P]::Over(300, 300); Start-Sleep 3; Say "mouse away"; [P]::Screen("$o\25-gone.png")
"== the arrow"
[P]::At(898, 738, $false); Start-Sleep 1; Say "arrow"; [P]::Screen("$o\26-arrow.png"); [P]::Key(0x1B); [P]::Key(0x1B); [P]::Over(300, 300); Start-Sleep 3; [P]::Screen("$o\27-after.png")
"== maximised window"
$n = Get-Process notepad | Select-Object -First 1; [P]::ShowWindow([P]::Win($n.Id), 3) | Out-Null; Start-Sleep 2; Say "maximised"; [P]::Screen("$o\28-max.png"); [P]::ShowWindow([P]::Win($n.Id), 9) | Out-Null
"== Bar page"
Start-Process $exe; Start-Sleep 4; $w = [P]::Class("LyfeOS.Widgets.Window"); "window $w"; [P]::Click([P]::Win((Main)), 180, 70); Start-Sleep 2; [P]::Screen("$o\29-page.png")
$m = Get-Process -Id (Main); $c = $m.CPU; Start-Sleep 20; $m.Refresh(); "cpu in 20 s with the window: {0:n0} ms, private {1:n1} MB" -f (($m.CPU-$c)*1000), ($m.PrivateMemorySize64/1MB)
[P]::PostMessage([P]::Class("LyfeOS.Widgets.Host"), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep 3; Say "quit"
