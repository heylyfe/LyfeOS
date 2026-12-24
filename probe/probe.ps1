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
$rel = "$env:CARGO_TARGET_DIR\debug"
New-Item -Force "HKCU:\Software\Classes\AppUserModelId\LyfeOS.Notifications" | New-ItemProperty -Name DisplayName -Value LyfeOS | Out-Null
function Open($exe) { $p = Start-Process $exe -PassThru; $null = $p.Handle; Start-Sleep 3; $w = [P]::Win($p.Id); [P]::SetForegroundWindow($w) | Out-Null; Start-Sleep 1; @{ P = $p; W = $w } }
function End($a) { Stop-Process -Id $a.P.Id -Force -ErrorAction SilentlyContinue }

"== clock"
$a = Open "$rel\clock.exe"; [P]::Press($a.W, "Start"); Start-Sleep 3; [P]::Shot($a.W, "$o\clock.png"); End $a

"== media, closed as soon as its window is there"
foreach ($exe in "D:\old\debug\media.exe", "$rel\media.exe") {
  $codes = foreach ($wait in 0,0,30,60,100,150,200,250,300,400,600) {
    $p = Start-Process $exe -PassThru; $null = $p.Handle
    $t = [Diagnostics.Stopwatch]::StartNew(); $w = [IntPtr]::Zero
    while ($w -eq [IntPtr]::Zero -and $t.Elapsed.TotalSeconds -lt 8) { $w = [P]::Win($p.Id) }
    Start-Sleep -Milliseconds $wait
    [P]::PostMessage($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    if ($p.WaitForExit(5000)) { "{0}ms:{1:X}" -f $wait, $p.ExitCode } else { "${wait}ms:stays"; $p.Kill() }
  }
  "$exe  $($codes -join '  ')"
}

"== automation"
$calc = Open "$rel\calculator.exe"
$auto = Open "$rel\automation.exe"
[P]::SetForegroundWindow($calc.W) | Out-Null; Start-Sleep 1
[P]::Chord(0x78); Start-Sleep 2
[P]::SetForegroundWindow($calc.W) | Out-Null; Start-Sleep 1
foreach ($k in 0x37,0x38,0x6B,0x35) { [P]::Key($k) }
Start-Sleep 1; [P]::Chord(0x78); Start-Sleep 3
[P]::Shot($auto.W, "$o\automation-recorded.png"); [P]::Shot($calc.W, "$o\automation-calc1.png")
[P]::SetForegroundWindow($calc.W) | Out-Null; Start-Sleep 1
[P]::Chord(0x79); Start-Sleep 7
[P]::Shot($auto.W, "$o\automation-played.png"); [P]::Shot($calc.W, "$o\automation-calc2.png")

"== workspaces"
& "$rel\examples\probe-ws.exe"
End $auto; End $calc

"== pictures"
foreach ($n in "archive", "recovery", "settings", "preview", "clipboard") {
  $a = Open "$rel\$n.exe"; if ($a.W -ne [IntPtr]::Zero) { [P]::Shot($a.W, "$o\$n.png") } else { "$n no window" }
  if ($n -eq "settings") {
    foreach ($k in 0x41,0x42,0x43) { [P]::Key($k) }; [P]::CtrlA(); [P]::Key(0x58); Start-Sleep 1; [P]::Shot($a.W, "$o\settings-ctrl-a.png")
  }
  End $a
}

"== control centre"
$a = Open "$rel\control-centre.exe"; [P]::Shot($a.W, "$o\cc-before.png")
$s = Start-Process "$rel\session.exe" -PassThru; Start-Sleep 4; [P]::Shot($a.W, "$o\cc-after.png"); "session alive $(-not $s.HasExited)"
Stop-Process -Id $s.Id -ErrorAction SilentlyContinue; End $a

"== print screen"
$k = "HKCU:\Control Panel\Keyboard"
"before: $((Get-ItemProperty $k).PrintScreenKeyForSnippingEnabled)"
$p = Start-Process "$rel\settings.exe" "--print-screen" -PassThru -Wait; "exit $($p.ExitCode)"
"after: $((Get-ItemProperty $k).PrintScreenKeyForSnippingEnabled)"
$s = Start-Process "$rel\screenshot.exe" -PassThru; Start-Sleep 3
[P]::Key(0x2C); Start-Sleep 3; [P]::List(); [P]::Key(0x1B); Stop-Process -Id $s.Id -ErrorAction SilentlyContinue
