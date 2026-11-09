param([string]$mode='all')
# W66 experiment: native caption vs our span strategy on Windows 7 Basic and Classic.
# A plain test window (no Voyager7 code) is painted natively, or with our strategy:
# WM_NCPAINT gets the update region without the span, the span is filled with the
# caption background (theme part or caption gradient), and WM_NCACTIVATE, WM_SETTEXT
# and WM_SETICON run under LockWindowUpdate (or with WS_VISIBLE cleared, as W64 did).
$ErrorActionPreference='Stop'
$base='C:\v7\w66'
$report="$base\acceptance.txt"
Set-Content $report "W66 caption experiment"
function Report($t){Add-Content $report $t}
Add-Type -ReferencedAssemblies System.Drawing @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public class Exp {
 public delegate IntPtr Proc(IntPtr h,uint m,IntPtr w,IntPtr l);
 [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)] struct WndClass { public uint size,style; public Proc proc; public int a,b; public IntPtr inst,icon,cursor,brush; public string menu,name; public IntPtr small; }
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int l,t,r,b; }
 [StructLayout(LayoutKind.Sequential)] public struct Point { public int x,y; }
 [StructLayout(LayoutKind.Sequential)] public struct TitleBar { public int size; public Rect bar; [MarshalAs(UnmanagedType.ByValArray,SizeConst=6)] public int[] state; [MarshalAs(UnmanagedType.ByValArray,SizeConst=24)] public int[] rects; }
 [StructLayout(LayoutKind.Sequential)] public struct MSG { public IntPtr h; public uint m; public IntPtr w,l; public uint t; public int x,y; }
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern ushort RegisterClassExW(ref WndClass c);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr CreateWindowExW(uint ex,string c,string t,uint s,int x,int y,int w,int h,IntPtr p,IntPtr m,IntPtr i,IntPtr a);
 [DllImport("user32.dll")] public static extern IntPtr DefWindowProcW(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern bool PeekMessageW(out MSG m,IntPtr h,uint a,uint b,uint r);
 [DllImport("user32.dll")] public static extern bool TranslateMessage(ref MSG m);
 [DllImport("user32.dll")] public static extern IntPtr DispatchMessageW(ref MSG m);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h,uint m,IntPtr w,ref TitleBar l);
 [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern bool SetWindowTextW(IntPtr h,string t);
 [DllImport("user32.dll")] public static extern IntPtr GetWindowDC(IntPtr h);
 [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h,IntPtr dc);
 [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h,int i);
 [DllImport("user32.dll")] public static extern int SetWindowLongW(IntPtr h,int i,int v);
 [DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr h,IntPtr r,IntPtr g,uint f);
 [DllImport("user32.dll")] public static extern bool LockWindowUpdate(IntPtr h);
 [DllImport("user32.dll")] public static extern bool DestroyWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern int FillRect(IntPtr dc,ref Rect r,IntPtr b);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h,ref Point p);
 [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
 [DllImport("user32.dll")] public static extern bool SystemParametersInfoW(uint a,uint b,ref int v,uint c);
 [DllImport("user32.dll")] public static extern int GetSysColor(int i);
 [DllImport("gdi32.dll")] public static extern IntPtr CreateSolidBrush(int c);
 [DllImport("gdi32.dll")] public static extern IntPtr CreateRectRgn(int a,int b,int c,int d);
 [DllImport("gdi32.dll")] public static extern int CombineRgn(IntPtr d,IntPtr a,IntPtr b,int m);
 [DllImport("gdi32.dll")] public static extern bool DeleteObject(IntPtr o);
 [DllImport("gdi32.dll")] public static extern int SelectClipRgn(IntPtr dc,IntPtr r);
 [DllImport("uxtheme.dll",CharSet=CharSet.Unicode)] public static extern IntPtr OpenThemeData(IntPtr h,string c);
 [DllImport("uxtheme.dll")] public static extern int CloseThemeData(IntPtr t);
 [DllImport("uxtheme.dll")] public static extern int DrawThemeBackground(IntPtr t,IntPtr dc,int p,int s,ref Rect r,ref Rect clip);
 [DllImport("uxtheme.dll")] public static extern bool IsThemeActive();
 [StructLayout(LayoutKind.Sequential)] struct Vertex { public int x,y; public ushort r,g,b,a; }
 [StructLayout(LayoutKind.Sequential)] struct GRect { public uint ul,lr; }
 [DllImport("msimg32.dll")] static extern bool GradientFill(IntPtr dc,Vertex[] v,uint n,ref GRect m,uint c,uint mode);
 public static string Hide="lock"; public static bool Ours=false; public static int Cand=1; public static int GCand=0; public static bool Active=true; public static IntPtr Hwnd; static Proc keep;
 public static int Locks=0, LockFails=0; public static bool Blank=false; public static string Strategy="";
 public static int NameChanges=0, ShellRedraws=0, GetTexts=0; public static uint ShellMsg=0;
 public static TitleBar Bar(IntPtr h){TitleBar t=new TitleBar();t.size=Marshal.SizeOf(typeof(TitleBar));t.state=new int[6];t.rects=new int[24];SendMessageW(h,0x033F,IntPtr.Zero,ref t);return t;}
 [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
 public static int Metric(int i){return GetSystemMetrics(i);}
 public static int ClientTop(IntPtr h){Rect w;GetWindowRect(h,out w);Point o;o.x=0;o.y=0;ClientToScreen(h,ref o);return o.y-w.t;}
 public static int Border(IntPtr h){Rect w;GetWindowRect(h,out w);Point o;o.x=0;o.y=0;ClientToScreen(h,ref o);return o.x-w.l;}
 // The span: from the title bar's left to the leftmost caption button, title bar top to client top.
 public static Rect Span(IntPtr h){Rect w;GetWindowRect(h,out w);TitleBar t=Bar(h);int right=t.bar.r;for(int i=2;i<6;i++){if((t.state[i]&0x8000)==0&&t.rects[i*4+2]>t.rects[i*4])right=Math.Min(right,t.rects[i*4]);}
  Rect s;s.l=t.bar.l-w.l+2;s.t=t.bar.t-w.t;s.r=right-w.l;s.b=IsThemeActive()?ClientTop(h):t.bar.b-w.t-1;return s;}
 static void Background(IntPtr dc,IntPtr h,Rect s){
  Rect w;GetWindowRect(h,out w);int W=w.r-w.l;int border=Border(h),top=ClientTop(h);TitleBar t=Bar(h);int bt=t.bar.t-w.t,bb=t.bar.b-w.t;
  if(IsThemeActive()){IntPtr th=OpenThemeData(IntPtr.Zero,"WINDOW");bool z=IsZoomed(h);Rect p;
   if(!z){p.l=0;p.t=0;p.r=W;p.b=top;}else if(Cand==1){p.l=border;p.t=bt;p.r=W-border;p.b=bb;}else if(Cand==2){p.l=0;p.t=bt;p.r=W;p.b=top;}else if(Cand==3){p.l=border;p.t=bt;p.r=W-border;p.b=top;}else{p.l=border;p.t=border;p.r=W-border;p.b=top;}
   Rect c=s;DrawThemeBackground(th,dc,z?5:1,Active?1:2,ref p,ref c);CloseThemeData(th);}
  else{int grad=0;SystemParametersInfoW(0x1008,0,ref grad,0);int from=GetSysColor(Active?2:3);int to=grad!=0?GetSysColor(Active?27:28):from;
   Rect cap;cap.l=t.bar.l-w.l;cap.r=W-border-3*GetSystemMetrics(30);cap.t=bt;cap.b=top;
   if(cap.r>cap.l){IntPtr cl=CreateRectRgn(s.l,s.t,s.r,s.b);SelectClipRgn(dc,cl);Rect a=s;a.r=cap.l;Solid(dc,a,from);Rect b=s;b.l=cap.r;Solid(dc,b,to);SelectClipRgn(dc,IntPtr.Zero);DeleteObject(cl);}
   if(GCand==1){cap.r=s.r;} if(GCand==2){cap.l=border;cap.r=W-border-0;cap.t=bt;cap.b=bb;}
   IntPtr clip=CreateRectRgn(s.l,s.t,s.r,s.b);SelectClipRgn(dc,clip);Grad(dc,cap,from,to);SelectClipRgn(dc,IntPtr.Zero);DeleteObject(clip);}
 }
 static void Solid(IntPtr dc,Rect r,int c){if(r.r<=r.l)return;IntPtr br=CreateSolidBrush(c);FillRect(dc,ref r,br);DeleteObject(br);}
 static void Grad(IntPtr dc,Rect r,int a,int b){Vertex[] v=new Vertex[2];v[0].x=r.l;v[0].y=r.t;v[0].r=(ushort)((a&0xff)<<8);v[0].g=(ushort)(a&0xff00);v[0].b=(ushort)((a>>8)&0xff00);
  v[1].x=r.r;v[1].y=r.b;v[1].r=(ushort)((b&0xff)<<8);v[1].g=(ushort)(b&0xff00);v[1].b=(ushort)((b>>8)&0xff00);GRect m;m.ul=0;m.lr=1;GradientFill(dc,v,2,ref m,1,0);}
 static void Overlay(IntPtr h){Rect s=Span(h);IntPtr dc=GetWindowDC(h);Background(dc,h,s);ReleaseDC(h,dc);}
 static IntPtr Quiet(IntPtr h,uint m,IntPtr w,IntPtr l){
  IntPtr res;
  if(Hide=="lock"){bool locked=LockWindowUpdate(h);if(locked)Locks++;else LockFails++;res=DefWindowProcW(h,m,w,l);if(locked)LockWindowUpdate(IntPtr.Zero);}
  else if(Hide=="visible"){int st=GetWindowLongW(h,-16);SetWindowLongW(h,-16,st&~0x10000000);res=DefWindowProcW(h,m,w,l);SetWindowLongW(h,-16,st);}
  else {res=DefWindowProcW(h,m,w,l);}
  RedrawWindow(h,IntPtr.Zero,IntPtr.Zero,0x0400|0x1|0x100);return res;}
 static IntPtr Native(IntPtr h,uint m,IntPtr w,IntPtr l){Blank=true;IntPtr r=DefWindowProcW(h,m,w,l);Blank=false;return r;}
 static IntPtr Classic(IntPtr h,uint m,IntPtr w,IntPtr l){
  if(m==0x85){Rect wr;GetWindowRect(h,out wr);Rect s=Span(h);IntPtr r=(w==(IntPtr)1)?CreateRectRgn(wr.l,wr.t,wr.r,wr.b):CreateRectRgn(0,0,0,0);if(w!=(IntPtr)1)CombineRgn(r,w,IntPtr.Zero,5);
    IntPtr sp=CreateRectRgn(wr.l+s.l,wr.t+s.t,wr.l+s.r,wr.t+s.b);CombineRgn(r,r,sp,4);DeleteObject(sp);IntPtr res=DefWindowProcW(h,m,r,l);DeleteObject(r);Overlay(h);return res;}
  if(m==0x86){IntPtr res=DefWindowProcW(h,m,w,(IntPtr)(-1));RedrawWindow(h,IntPtr.Zero,IntPtr.Zero,0x0400|0x1|0x100);return res;}
  if(m==0x0c||m==0x80){int st=GetWindowLongW(h,-16);SetWindowLongW(h,-16,st&~0x10000000);IntPtr res=DefWindowProcW(h,m,w,l);SetWindowLongW(h,-16,st);RedrawWindow(h,IntPtr.Zero,IntPtr.Zero,0x0400|0x1|0x100);return res;}
  return DefWindowProcW(h,m,w,l);}
 public static string XHide="visible"; public static bool XDefer=true, XExcl=true, XFullOnSize=false, NeedFull=true;
 static IntPtr X(IntPtr h,uint m,IntPtr w,IntPtr l){
  if(m==0x85){
   if(!XExcl||(XFullOnSize&&NeedFull)){NeedFull=false;IntPtr r0=DefWindowProcW(h,m,w,l);Overlay(h);return r0;}
   Rect wr;GetWindowRect(h,out wr);Rect s=Span(h);IntPtr r=(w==(IntPtr)1)?CreateRectRgn(wr.l,wr.t,wr.r,wr.b):CreateRectRgn(0,0,0,0);if(w!=(IntPtr)1)CombineRgn(r,w,IntPtr.Zero,5);
   IntPtr sp=CreateRectRgn(wr.l+s.l,wr.t+s.t,wr.l+s.r,wr.t+s.b);CombineRgn(r,r,sp,4);DeleteObject(sp);IntPtr res=DefWindowProcW(h,m,r,l);DeleteObject(r);Overlay(h);return res;}
  IntPtr ret;
  if(XHide=="visible"){int st=GetWindowLongW(h,-16);SetWindowLongW(h,-16,st&~0x10000000);ret=DefWindowProcW(h,m,w,l);SetWindowLongW(h,-16,st);}
  else if(XHide=="lock"){bool k=LockWindowUpdate(h);ret=DefWindowProcW(h,m,w,l);if(k)LockWindowUpdate(IntPtr.Zero);}
  else if(XHide=="minus1"&&m==0x86){ret=DefWindowProcW(h,m,w,(IntPtr)(-1));}
  else {ret=DefWindowProcW(h,m,w,l);Overlay(h);return ret;}
  RedrawWindow(h,IntPtr.Zero,IntPtr.Zero,XDefer?(0x0400u|0x1u):(0x0400u|0x1u|0x100u));return ret;}
 static IntPtr WndProc(IntPtr h,uint m,IntPtr w,IntPtr l){
  if(m==0x86&&h==Hwnd)Active=w!=IntPtr.Zero;
  if(Strategy=="x"&&h==Hwnd&&m==0x0005)NeedFull=true;
  if(Strategy=="x"&&h==Hwnd&&(m==0x85||m==0x86||m==0x0c||m==0x80))return X(h,m,w,l);
  if(h==Hwnd&&(m==0x0D||m==0x0E)){GetTexts++;if(Blank){if(m==0x0D&&w!=IntPtr.Zero&&l!=IntPtr.Zero)Marshal.WriteInt16(l,0);return IntPtr.Zero;}}
  if(ShellMsg!=0&&m==ShellMsg&&(w==(IntPtr)6)&&l==Hwnd)ShellRedraws++;
  if(Strategy=="gettext"&&h==Hwnd&&(m==0x85||m==0x86||m==0x0c||m==0x80))return Native(h,m,w,l);
  if(Strategy=="classic"&&h==Hwnd&&(m==0x85||m==0x86||m==0x0c||m==0x80))return Classic(h,m,w,l);
  if(Ours&&h==Hwnd){
   if(m==0x85){Rect wr;GetWindowRect(h,out wr);Rect s=Span(h);IntPtr r=(w==(IntPtr)1)?CreateRectRgn(wr.l,wr.t,wr.r,wr.b):CreateRectRgn(0,0,0,0);if(w!=(IntPtr)1)CombineRgn(r,w,IntPtr.Zero,5);
    IntPtr sp=CreateRectRgn(wr.l+s.l,wr.t+s.t,wr.l+s.r,wr.t+s.b);CombineRgn(r,r,sp,4);DeleteObject(sp);IntPtr res=DefWindowProcW(h,m,r,l);DeleteObject(r);Overlay(h);return res;}
   if(m==0x86||m==0x0c||m==0x80)return Quiet(h,m,w,l);
  }
  if(m==0x14){return (IntPtr)1;}
  if(m==0x0F){PaintClient(h);return IntPtr.Zero;}
  return DefWindowProcW(h,m,w,l);
 }
 [DllImport("user32.dll")] static extern IntPtr BeginPaint(IntPtr h,byte[] ps);
 [DllImport("user32.dll")] static extern bool EndPaint(IntPtr h,byte[] ps);
 [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out Rect r);
 static IntPtr Dark=CreateSolidBrush(0x342C28);
 static void PaintClient(IntPtr h){byte[] ps=new byte[128];IntPtr dc=BeginPaint(h,ps);Rect r;GetClientRect(h,out r);FillRect(dc,ref r,Dark);EndPaint(h,ps);}
 public static IntPtr Create(string title,int x,int y,bool main){
  if(keep==null){keep=new Proc(WndProc);WndClass c=new WndClass();c.size=(uint)Marshal.SizeOf(typeof(WndClass));c.proc=keep;c.name="W66Exp";RegisterClassExW(ref c);}
  IntPtr h=CreateWindowExW(0,"W66Exp",title,0x00CF0000,x,y,800,300,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero);if(main)Hwnd=h;return h;}
 [DllImport("user32.dll")] public static extern bool RegisterShellHookWindow(IntPtr h);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern uint RegisterWindowMessageW(string s);
 public delegate void WinEvent(IntPtr hook,uint ev,IntPtr h,int obj,int child,uint thread,uint time);
 [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint a,uint b,IntPtr m,WinEvent f,uint p,uint t,uint flags);
 static WinEvent keepEvent;
 public static void Hooks(IntPtr shell){ShellMsg=RegisterWindowMessageW("SHELLHOOK");RegisterShellHookWindow(shell);keepEvent=new WinEvent(OnEvent);SetWinEventHook(0x800C,0x800C,IntPtr.Zero,keepEvent,0,0,0);}
 static void OnEvent(IntPtr hook,uint ev,IntPtr h,int obj,int child,uint thread,uint time){if(h==Hwnd&&obj==0)NameChanges++;}
 public static void Pump(int ms){System.Diagnostics.Stopwatch sw=System.Diagnostics.Stopwatch.StartNew();MSG m;while(sw.ElapsedMilliseconds<ms){while(PeekMessageW(out m,IntPtr.Zero,0,0,1)){TranslateMessage(ref m);DispatchMessageW(ref m);}System.Threading.Thread.Sleep(5);}}
 public static void Save(string path,int x,int y,int w,int h){Bitmap b=new Bitmap(w,h,PixelFormat.Format32bppRgb);using(Graphics g=Graphics.FromImage(b)){g.CopyFromScreen(x,y,0,0,new Size(w,h));}b.Save(path,ImageFormat.Png);b.Dispose();}
}
'@
Add-Type @'
using System;using System.Runtime.InteropServices;
public class Fg { [DllImport("user32.dll")] public static extern IntPtr FindWindow(string c,string t);[DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);}
'@
$null=[Fg]::ShowWindow([Fg]::GetConsoleWindow(),0)
$other=[Exp]::Create('Other',300,620,$false);$null=[Exp]::ShowWindow($other,5);[Exp]::Hooks($other)
function Shot($name,$h){
 $r=New-Object Exp+Rect;$null=[Exp]::GetWindowRect($h,[ref]$r)
 if([Exp]::IsZoomed($h)){[Exp]::Save("$base\$name.png",0,0,1200,40)}else{[Exp]::Save("$base\$name.png",$r.l-4,$r.t-4,808,48)}
 $s=[Exp]::Span($h);Report "SHOT $name $($r.l) $($r.t) $($r.r) $($r.b) span $($s.l) $($s.t) $($s.r) $($s.b) active=$([Exp]::Active) fg=$([Exp]::GetForegroundWindow() -eq $h)"
}
function Away { $null=[Exp]::SetForegroundWindow($other);[Exp]::Pump(700) }
function Variant($name,$ours,$hide,$title,$cand,$gcand,$strategy='',$xh='visible',$xd=$true,$xe=$true){
 [Exp]::XHide=$xh;[Exp]::XDefer=$xd;[Exp]::XExcl=$xe;[Exp]::XFullOnSize=$script:fos;[Exp]::NeedFull=$true;[Exp]::Ours=$ours;[Exp]::Hide=$hide;[Exp]::Cand=$cand;[Exp]::GCand=$gcand;[Exp]::Strategy=$strategy
 $h=[Exp]::Create($title,300,200,$true);$null=[Exp]::ShowWindow($h,5);$null=[Exp]::SetForegroundWindow($h);[Exp]::Pump(1000)
 Shot "$name-active" $h
 Away;Shot "$name-inactive" $h
 [Exp]::NameChanges=0;[Exp]::ShellRedraws=0;[Exp]::GetTexts=0
 $null=[Exp]::SetWindowTextW($h,$title+' ');[Exp]::Pump(300);$null=[Exp]::SetWindowTextW($h,$title);[Exp]::Pump(300);Shot "$name-inactive-settext" $h
 Report "TEXT $name namechange=$([Exp]::NameChanges) shellredraw=$([Exp]::ShellRedraws) gettext=$([Exp]::GetTexts)"
 $null=[Exp]::SetForegroundWindow($h);[Exp]::Pump(600);Shot "$name-reactive" $h
 $null=[Exp]::ShowWindow($h,3);[Exp]::Pump(900);Shot "$name-max" $h
 Away;Shot "$name-maxinactive" $h
 $null=[Exp]::SetForegroundWindow($h);[Exp]::Pump(400);$null=[Exp]::ShowWindow($h,9);[Exp]::Pump(600);Shot "$name-restored" $h
 $null=[Exp]::DestroyWindow($h);[Exp]::Pump(300)
}
function Chrome($tag){
 Report "THEME $tag active=$([Exp]::IsThemeActive()) cxsize=$([Exp]::Metric(30))"
 Variant "$tag-native-nt" $false 'none' '' 1 0
 Variant "$tag-native" $false 'none' 'Voyager7 test' 1 0
 $script:fos=$true
 foreach($xh in 'visible','lock'){ Variant "$tag-x-$xh-defer-excl-fos" $false 'none' '' 3 0 'x' $xh $true $true; Variant "$tag-x-$xh-defer-excl-fos-t" $false 'none' 'Voyager7 test' 3 0 'x' $xh $true $true }
 $script:fos=$false
}
try {
 Chrome 'basic'
 if($mode -eq 'all'){
  Start-Process "C:\Windows\Resources\Ease of Access Themes\classic.theme";Start-Sleep -Seconds 8
  $panel=[Fg]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Fg]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)};Start-Sleep -Seconds 1
  Chrome 'classic'
 }
 Report 'RESULT PASS'
} catch { Report "RESULT FAIL $_" }
finally {
 $null=[Exp]::DestroyWindow($other)
 if($mode -eq 'all'){
  Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8
  $panel=[Fg]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Fg]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
 }
}
