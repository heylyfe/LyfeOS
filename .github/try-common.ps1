Add-Type -ReferencedAssemblies System.Drawing, System.Drawing.Common, System.Drawing.Primitives, System.Collections, System.Runtime.InteropServices, System.Windows.Forms, System.Console -TypeDefinition @'
using System; using System.Drawing; using System.Collections.Generic; using System.Text; using System.Runtime.InteropServices;
public static class W {
  public delegate bool Each(IntPtr w, IntPtr d);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Ri,B; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, Each e, IntPtr d);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public static List<string> Names(IntPtr p) { var l=new List<string>(); EnumChildWindows(p,(w,d)=>{var s=new StringBuilder(300);GetWindowText(w,s,300);if(s.Length>0)l.Add(s.ToString());return true;},IntPtr.Zero); return l; }
  public static IntPtr Child(IntPtr p, string start) { IntPtr f=IntPtr.Zero; EnumChildWindows(p,(w,d)=>{var s=new StringBuilder(300);GetWindowText(w,s,300);if(s.ToString().StartsWith(start)){f=w;return false;}return true;},IntPtr.Zero); return f; }
  public static void Shot(IntPtr w, string file) { R r; GetWindowRect(w,out r); using(var b=new Bitmap(r.Ri-r.L,r.B-r.T)){ using(var g=Graphics.FromImage(b)){var dc=g.GetHdc();PrintWindow(w,dc,2);g.ReleaseHdc(dc);} b.Save(file);} }
  public static void Screen(int w, int h, string file) { using(var b=new Bitmap(w,h)){ using(var g=Graphics.FromImage(b)){g.CopyFromScreen(0,0,0,0,new Size(w,h));} b.Save(file);} }
}
'@
[W]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force shots | Out-Null
