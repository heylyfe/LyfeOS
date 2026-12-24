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
[P]::Glyphs("$o\glyphs.png")
Get-Content probe/words.txt -Encoding UTF8 | ForEach-Object { "{0} {1} {2}" -f [P]::Width($_,12,$false), [P]::Width($_,14,$false), $_ }
$rel = "$env:CARGO_TARGET_DIR\debug"
New-Item -Force "HKCU:\Software\Classes\AppUserModelId\LyfeOS.Notifications" | New-ItemProperty -Name DisplayName -Value LyfeOS | Out-Null
foreach ($how in "none", "sta", "late") { & "$rel\examples\probe.exe" $how }
"== clock"
$c = Start-Process "$rel\clock.exe" -PassThru; Start-Sleep 3
$w = [P]::Win($c.Id); [P]::SetForegroundWindow($w) | Out-Null; Start-Sleep 1
[P]::Press($w, "Start"); Start-Sleep 3
[P]::Shot($w, "$o\clock.png")
$c.Modules.ModuleName -match "ctf|combase|text" -join " "
Stop-Process -Id $c.Id
"== calculator"
$c = Start-Process "$rel\calculator.exe" -PassThru; Start-Sleep 3
$w = [P]::Win($c.Id); [P]::SetForegroundWindow($w) | Out-Null; Start-Sleep 1
foreach ($k in 0x37,0x38,0x6B,0x35,0x32,0x08) { [P]::Key($k) }
Start-Sleep 1; [P]::Shot($w, "$o\calculator-keys.png")
foreach ($k in 0x0D,0x6B,0x31) { [P]::Key($k) }
Start-Sleep 1; [P]::Shot($w, "$o\calculator-enter.png")
Stop-Process -Id $c.Id
"== print screen"
$k = "HKCU:\Control Panel\Keyboard"
foreach ($v in "zero", "told", "explorer", "one") {
  Set-ItemProperty $k PrintScreenKeyForSnippingEnabled $(if ($v -eq "one") { 1 } else { 0 }) -Type DWord
  if ($v -eq "told") { [P]::Tell() }
  if ($v -eq "explorer") { Stop-Process -Name explorer -Force; Start-Sleep 6; if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep 5 } }
  Start-Sleep 1
  $s = Start-Process "$rel\screenshot.exe" -PassThru; Start-Sleep 3
  [P]::Screen("$o\$v-before.png")
  [P]::Key(0x2C); Start-Sleep 3
  "-- $v; screenshot alive: $(-not $s.HasExited)"; [P]::List()
  [P]::Screen("$o\$v-after.png")
  [P]::Key(0x1B); Start-Sleep 1
  Stop-Process -Id $s.Id -ErrorAction SilentlyContinue
  Get-Process SnippingTool, ScreenClippingHost -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep 1
}
