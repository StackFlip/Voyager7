param([string]$exe='voyager7.exe',[string]$tag='after',[string]$what='all')
# W66 (from the W64 probe): title-bar ☰ states (Win7 Basic/Classic, Win10 dark/light), the hidden-strip
# flash on a caption ☰ click (rapid frame capture), and when the Win10 focus ring
# shows. Runs as an interactive scheduled task; closes what it opens.
$ErrorActionPreference='Stop'
$base='C:\v7\w66'
$report="$base\acceptance.txt"
Set-Content $report "W66 $tag"
function Report($text) {
 for($retry=0;$retry -lt 50;$retry++){try{Add-Content $report $text;return}catch{Start-Sleep -Milliseconds 20}}
 throw 'report remains locked'
}
$failures=0
function Check($ok,$name) { if (!$ok) { $script:failures++; Report "FAIL $name" } else { Report "PASS $name" } }
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Native {
 [StructLayout(LayoutKind.Sequential)] public struct GuiInfo { public int size; public uint flags; public IntPtr active,focus,capture,owner,move,caret; public int left,top,right,bottom; }
 [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread,ref GuiInfo info);
 public static GuiInfo Gui(IntPtr h){GuiInfo info=new GuiInfo();info.size=Marshal.SizeOf(typeof(GuiInfo));GetGUIThreadInfo(GetWindowThreadProcessId(h,IntPtr.Zero),ref info);return info;}
 [DllImport("user32.dll",EntryPoint="MapVirtualKeyW")] public static extern uint MapVirtualKey(uint key,uint kind);
 public static void InjectKey(byte key,bool release) {
  uint scan=MapVirtualKey(key,4);
  bool extended=scan>255 || (key>=33 && key<=40) || key==45 || key==46 || key==91 || key==92 || key==163 || key==165;
  keybd_event(key,(byte)scan,(extended?1u:0u)|(release?2u:0u),UIntPtr.Zero);
 }
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk,byte scan,uint flags,UIntPtr extra);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h,string name);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string c,string t);
 [DllImport("user32.dll",EntryPoint="GetWindowThreadProcessId")] static extern uint WindowProcess(IntPtr window,out uint id);
 public static IntPtr[] Tools(int process,string kind) {
  System.Collections.Generic.List<IntPtr> found=new System.Collections.Generic.List<IntPtr>();IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++){after=FindWindowEx(IntPtr.Zero,after,kind,null);if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)found.Add(after);}return found.ToArray();
 }
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
 [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,IntPtr id);
 [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a,uint b,bool attach);
 [DllImport("user32.dll")] public static extern IntPtr SetFocus(IntPtr h);
 public static void Focus(IntPtr h) {
  uint current=GetCurrentThreadId(), target=GetWindowThreadProcessId(h,IntPtr.Zero), fg=GetWindowThreadProcessId(GetForegroundWindow(),IntPtr.Zero);
  bool a=fg!=0 && fg!=current && AttachThreadInput(current,fg,true);
  bool b=target!=current && target!=fg && AttachThreadInput(current,target,true);
  SetForegroundWindow(h);
  if(b) AttachThreadInput(current,target,false);if(a) AttachThreadInput(current,fg,false);
 }
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int z,uint f);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string t);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h,StringBuilder text,int count);
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left,top,right,bottom; }
 [StructLayout(LayoutKind.Sequential)] public struct Point { public int x,y; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,ref Rect r);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h,ref Point p);
 [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
}
'@
Add-Type -ReferencedAssemblies System.Drawing @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Threading;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public class Burst {
 [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
 [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h,IntPtr dc);
 [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr d,int x,int y,int w,int h,IntPtr s,int sx,int sy,uint rop);
 static List<Bitmap> frames; static List<long> times; static List<int> counts;
 static volatile bool stop; static Thread worker; static int X,Y,W,H;
 static byte[] Bytes(Bitmap b){BitmapData d=b.LockBits(new Rectangle(0,0,b.Width,b.Height),ImageLockMode.ReadOnly,PixelFormat.Format32bppRgb);byte[] o=new byte[d.Stride*d.Height];Marshal.Copy(d.Scan0,o,0,o.Length);b.UnlockBits(d);return o;}
 static bool Same(byte[] a,byte[] b){if(a.Length!=b.Length)return false;for(int i=0;i<a.Length;i++){if(a[i]!=b[i])return false;}return true;}
 static void Run(){
  System.Diagnostics.Stopwatch clock=System.Diagnostics.Stopwatch.StartNew();
  IntPtr screen=GetDC(IntPtr.Zero);byte[] last=null;
  while(!stop && frames.Count<200){
   Bitmap b=new Bitmap(W,H,PixelFormat.Format32bppRgb);
   using(Graphics g=Graphics.FromImage(b)){IntPtr dc=g.GetHdc();BitBlt(dc,0,0,W,H,screen,X,Y,0x40CC0020);g.ReleaseHdc(dc);}
   byte[] now=Bytes(b);
   if(last!=null && Same(last,now)){counts[counts.Count-1]++;b.Dispose();}
   else{frames.Add(b);times.Add(clock.ElapsedTicks*1000000/System.Diagnostics.Stopwatch.Frequency);counts.Add(1);last=now;}
  }
  ReleaseDC(IntPtr.Zero,screen);
 }
 public static void Start(int x,int y,int w,int h){X=x;Y=y;W=w;H=h;frames=new List<Bitmap>();times=new List<long>();counts=new List<int>();stop=false;worker=new Thread(Run);worker.Start();}
 public static string Stop(string path){
  stop=true;worker.Join();
  Bitmap sheet=new Bitmap(W,H*frames.Count,PixelFormat.Format32bppRgb);
  using(Graphics g=Graphics.FromImage(sheet)){for(int i=0;i<frames.Count;i++){g.DrawImageUnscaled(frames[i],0,i*H);frames[i].Dispose();}}
  sheet.Save(path,ImageFormat.Png);sheet.Dispose();
  string s="";int total=0;for(int i=0;i<times.Count;i++){s+=times[i]+"us x"+counts[i]+" ";total+=counts[i];}
  return frames.Count+" distinct of "+total+" captures: "+s;
 }
}
'@
$null=[Native]::ShowWindow([Native]::GetConsoleWindow(),0)
Add-Type @'
using System;using System.Runtime.InteropServices;
public class Diag {
 [StructLayout(LayoutKind.Sequential)] public struct R { public int l,t,r,b; }
 [DllImport("gdi32.dll")] static extern IntPtr CreateRectRgn(int a,int b,int c,int d);
 [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
 [DllImport("user32.dll")] static extern int GetWindowRgn(IntPtr h,IntPtr r);
 [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h,int i);
 [DllImport("user32.dll")] static extern bool RedrawWindow(IntPtr h,ref R r,IntPtr g,uint f);
 public static int Region(IntPtr h){IntPtr r=CreateRectRgn(0,0,0,0);int t=GetWindowRgn(h,r);DeleteObject(r);return t;}
 public static int Style(IntPtr h){return GetWindowLong(h,-16);}
 public static bool Redraw(IntPtr h,int a,int b,int c,int d){R r;r.l=a;r.t=b;r.r=c;r.b=d;if(c==0)return RedrawWindow(h,IntPtr.Zero,IntPtr.Zero,0x1|0x400|0x100);return RedrawWindow(h,ref r,IntPtr.Zero,0x1|0x4|0x100);}
 [DllImport("user32.dll")] static extern bool RedrawWindow(IntPtr h,IntPtr r,IntPtr g,uint f);
}
'@
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$null=[Native]::ShowWindow([Native]::GetConsoleWindow(),0)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public class Pix {
 public static Bitmap Grab(int x,int y,int w,int h){Bitmap b=new Bitmap(w,h,PixelFormat.Format32bppRgb);using(Graphics g=Graphics.FromImage(b)){g.CopyFromScreen(x,y,0,0,new Size(w,h));}return b;}
 public static void Save(string path,int x,int y,int w,int h){Bitmap b=Grab(x,y,w,h);b.Save(path,ImageFormat.Png);b.Dispose();}
 public static int[] Row(int x,int y,int w){Bitmap b=Grab(x,y,w,1);int[] o=new int[w];for(int i=0;i<w;i++)o[i]=b.GetPixel(i,0).ToArgb()&0xffffff;b.Dispose();return o;}
 // Changed pixels between two rows: count, first, last, and how many are near white.
 public static string Diff(int[] a,int[] b){int n=0,f=-1,l=-1,white=0;for(int i=0;i<a.Length;i++){if(a[i]!=b[i]){n++;if(f<0)f=i;l=i;int c=b[i];if(((c>>16)&255)>200&&((c>>8)&255)>200&&(c&255)>200)white++;}}return n+" changed x="+f+".."+l+" white="+white;}
}
'@
function Fore { [Native]::Focus($h);for($i=0;$i -lt 50;$i++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20};Start-Sleep -Milliseconds 150 }
function Away { $tray=[Native]::FindWindow('Shell_TrayWnd',$null);[Native]::Focus($tray);Start-Sleep -Milliseconds 500 }
function Key($vk,$mods) {
 Fore
 foreach($m in $mods) {[Native]::InjectKey($m,$false)}
 Start-Sleep -Milliseconds 50
 [Native]::InjectKey($vk,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey($vk,$true)
 [array]::Reverse($mods);foreach($m in $mods) {[Native]::InjectKey($m,$true)}
 Start-Sleep -Milliseconds 400
}
function RawKey($key) {[Native]::InjectKey($key,$false);Start-Sleep -Milliseconds 60;[Native]::InjectKey($key,$true);Start-Sleep -Milliseconds 400}
function Prop($name) { [Native]::GetProp($h,$name).ToInt64() }
function Focused { ([Native]::Gui($h)).focus }
function MenuOpen { ((([Native]::Gui($h)).flags -band 4) -ne 0) }
function MenuButton { [Native]::GetDlgItem($h,0x4080) }
function Click($x,$y) { $null=[Native]::SetCursorPos($x,$y);Start-Sleep -Milliseconds 150;[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500 }
function Park { $null=[Native]::SetCursorPos(700,850);Start-Sleep -Milliseconds 300 }
function Crop($name,$x,$y,$w,$hh) { Start-Sleep -Milliseconds 300;[Pix]::Save("$base\$name.png",$x,$y,$w,$hh);Report "SHOT $name $x $y $w $hh" }
function Whole($name) {
 Start-Sleep -Milliseconds 500
 $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr)
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o)
 [Pix]::Save("$base\$name.png",$wr.left-12,$wr.top-12,[Math]::Min($wr.right-$wr.left+24,1000),140)
 Report "SHOT $name $($wr.left-12) $($wr.top-12) $($wr.left) $($wr.top) $($wr.right) $($wr.bottom) client $($o.x) $($o.y)"
}

function TitleMenu {
 $l=(Prop 'V7TitleMenuLeft')-32768;$t=(Prop 'V7TitleMenuTop')-32768;$r=(Prop 'V7TitleMenuRight')-32768;$b=(Prop 'V7TitleMenuBottom')-32768
 return @($l,$t,$r,$b)
}
function Flash($name) {
 # Rapid frame capture of the caption and the top of the client around a press on
 # the title-bar ☰, the open menu, and its dismissal with Esc.
 $m=TitleMenu;$wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr)
 $null=[Native]::SetCursorPos([int](($m[0]+$m[2])/2),[int](($m[1]+$m[3])/2));Start-Sleep -Milliseconds 400
 [Burst]::Start($wr.left,$wr.top,420,96);Start-Sleep -Milliseconds 120
 [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Milliseconds 700;$open=MenuOpen
 [Native]::InjectKey(27,$false);Start-Sleep -Milliseconds 40;[Native]::InjectKey(27,$true);Start-Sleep -Milliseconds 600
 $info=[Burst]::Stop("$base\$name.png")
 Report "SHOT $name $($wr.left) $($wr.top) 420 96"
 Report "BURST $name $info"
 Check $open "$name menu opened from the caption"
 Park
}
function Caption7($tag) {
 # The title-bar ☰ states, then maximized, then Notepad at the same rectangle
 # for the native caption reference.
 Check ((Prop 'V7TabHeight') -eq 0) "$tag one tab hides the strip"
 Check ((Prop 'V7TitleMenu') -eq 1) "$tag title-bar menu button shown"
 $m=TitleMenu;Report "TITLEMENU $tag $($m -join ' ') text=$((Prop 'V7TitleTextLeft')-32768)"
 Fore;Park;Whole "$tag-rest"
 $null=[Native]::SetCursorPos([int](($m[0]+$m[2])/2),[int](($m[1]+$m[3])/2));Start-Sleep -Milliseconds 400;Whole "$tag-hover"
 Click ([int](($m[0]+$m[2])/2)) ([int](($m[1]+$m[3])/2));Check (MenuOpen) "$tag click opens the menu";Park;Whole "$tag-pressed";RawKey 27;Start-Sleep -Milliseconds 300
 Fore;Park;Whole "$tag-after-menu"
 Fore;RawKey 18;Check ((Focused) -eq (MenuButton)) "$tag Alt focuses the menu button";Whole "$tag-focus";RawKey 27
 Away;Whole "$tag-inactive"
 $null=[Native]::SetCursorPos([int](($m[0]+$m[2])/2),[int](($m[1]+$m[3])/2));Start-Sleep -Milliseconds 400;Whole "$tag-inactive-hover";Park
 # Rapid frames of the caption through a deactivation and reactivation.
 Fore;Park;Start-Sleep -Milliseconds 400;$wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr)
 [Burst]::Start($wr.left,$wr.top,420,40);Start-Sleep -Milliseconds 120
 for($i=0;$i -lt 3;$i++){Away;Fore;Start-Sleep -Milliseconds 200}
 $info=[Burst]::Stop("$base\$tag-activation-frames.png");Report "SHOT $tag-activation-frames";Report "BURST $tag-activation $info"
 Fore;Flash "$tag-flash-fresh"
 Key 84 @(17,16);for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -lt 2;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 600
 Key 87 @(17,16);for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -gt 1;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 800
 Check ((Prop 'V7TabHeight') -eq 0) "$tag back to one tab hides the strip"
 Fore;Flash "$tag-flash-after-tabs"
 Fore;$null=[Native]::ShowWindow($h,3);Start-Sleep -Milliseconds 900;Park;Max "$tag-max"
 $m=TitleMenu;$null=[Native]::SetCursorPos([int](($m[0]+$m[2])/2),[int](($m[1]+$m[3])/2));Start-Sleep -Milliseconds 400;Max "$tag-max-hover";Park
 Away;Max "$tag-max-inactive"
 Fore;$null=[Native]::ShowWindow($h,9);Start-Sleep -Milliseconds 900;Park;Whole "$tag-restored"
 Away;Whole "$tag-restored-inactive";Fore
 # Notepad at the same rectangle: the native caption to compare against.
 $n=Start-Process notepad -PassThru;$null=$n.WaitForInputIdle(5000);Start-Sleep -Milliseconds 800
 $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr)
 $nh=$n.MainWindowHandle;$null=[Native]::SetWindowPos($nh,[IntPtr]::Zero,$wr.left,$wr.top,$wr.right-$wr.left,$wr.bottom-$wr.top,0)
 $save=$h;$h=$nh;Fore;Park;Whole "$tag-notepad";Away;Whole "$tag-notepad-inactive"
 Fore;$null=[Native]::ShowWindow($h,3);Start-Sleep -Milliseconds 900;Park;Max "$tag-notepad-max";Away;Max "$tag-notepad-max-inactive"
 $h=$save;$n.Kill();Start-Sleep -Milliseconds 500
}
function Max($name) { Start-Sleep -Milliseconds 500;[Pix]::Save("$base\$name.png",0,0,1000,60);Report "SHOT $name 0 0 1000 60" }
# W68: elevated, the ☰ cell starts after the administrator shield's 28 px cell.
$menuShift=0
if(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){$menuShift=28}
function Plus10($tag) {
 # The tab strip "+" (V7CaptionRegions interval 1 with one tab, client x).
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o)
 $l=[Native]::GetProp($h,'V7CABL').ToInt64()-1;$r=[Native]::GetProp($h,'V7CABR').ToInt64()-1
 Report "PLUS $tag $l $r"
 $px=$o.x+[int](($l+$r)/2);$py=$o.y+18
 Fore;$null=[Native]::SetCursorPos($px,$py);Start-Sleep -Milliseconds 500;Whole "$tag-plus-hover"
 [Burst]::Start($o.x,$o.y,420,40);Start-Sleep -Milliseconds 100
 [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 250;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 300
 $info=[Burst]::Stop("$base\$tag-plus-press-frames.png");Report "SHOT $tag-plus-press-frames";Report "BURST $tag-plus-press $info"
 for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -lt 2;$i++){Start-Sleep -Milliseconds 100}
 Park;Whole "$tag-plus-2tabs"
 Key 87 @(17,16);for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -gt 1;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 500
 Fore;Park;Whole "$tag-plus-rest"
 # The ☰ states for the record.
 $mx=$o.x+20+$menuShift;$my=$o.y+17
 $null=[Native]::SetCursorPos($mx,$my);Start-Sleep -Milliseconds 500;Whole "$tag-menu-hover"
 Click $mx $my;Park;Whole "$tag-menu-pressed";RawKey 27;Start-Sleep -Milliseconds 300
 if((Focused) -eq (MenuButton)){RawKey 27};Fore;RawKey 18;Park;Whole "$tag-menu-focus";RawKey 27;Park
}
# Windows 10: the top edge (client row 0, the exposed DWM frame line) must not
# change on the Alt / menu routes.
function TopRow { $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr);Start-Sleep -Milliseconds 350;return ,([Pix]::Row($wr.left+8,$wr.top,$wr.right-$wr.left-16)) }
function Edge($tag,$what,$ref) { $now=TopRow;$d=[Pix]::Diff($ref,$now);Report "EDGE $tag $what $d";Check ($d -like '0 changed*') "$tag top edge unchanged: $what" }
function Top10($tag) {
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o)
 $mx=$o.x+20+$menuShift;$my=$o.y+17
 Fore;Park;Start-Sleep -Milliseconds 400;$ref=TopRow;Whole "$tag-top-rest"
 Fore;RawKey 18;Edge $tag 'Alt (☰ focused)' $ref;Whole "$tag-top-alt"
 $b=MenuButton;$br=New-Object Native+Rect;$null=[Native]::GetWindowRect($b,[ref]$br);Report "BUTTON rect $($br.left) $($br.top) $($br.right) $($br.bottom) region=$([Diag]::Region($b)) style=$('{0:x}' -f [Diag]::Style($b)) parentstyle=$('{0:x}' -f [Diag]::Style($h))"
 if($what -eq 'diag'){
  $null=[Diag]::Redraw($h,0,0,4000,1);Start-Sleep -Milliseconds 300;Edge $tag 'diag: after the parent repaints row 0' $ref
 }
 RawKey 13;Start-Sleep -Milliseconds 300;Report "MENU open after Enter: $(MenuOpen)";Edge $tag 'Alt then Enter (menu open)' $ref;Whole "$tag-top-alt-menu"
 RawKey 27;Start-Sleep -Milliseconds 300;Edge $tag 'menu closed by Esc' $ref;Whole "$tag-top-alt-menu-esc"
 if((Focused) -eq (MenuButton)){RawKey 27};Start-Sleep -Milliseconds 300;Edge $tag 'back to the terminal' $ref;Whole "$tag-top-after"
 Fore;RawKey 18;RawKey 18;Edge $tag 'Alt, Alt' $ref
 Fore;RawKey 18;RawKey 40;Start-Sleep -Milliseconds 300;Edge $tag 'Alt then Down (menu open)' $ref;RawKey 27;RawKey 27;Start-Sleep -Milliseconds 300
 Fore;Click $mx $my;Park;Edge $tag 'mouse click (menu open)' $ref;Whole "$tag-top-click-menu";RawKey 27;Start-Sleep -Milliseconds 300;Edge $tag 'mouse menu closed' $ref
 Fore;Key 121 @(16);Start-Sleep -Milliseconds 300;Report "MENU open after Shift+F10: $(MenuOpen)";Edge $tag 'Shift+F10 (menu open)' $ref;Whole "$tag-top-shiftf10";RawKey 27;Start-Sleep -Milliseconds 300;Edge $tag 'Shift+F10 menu closed' $ref
 Away;Start-Sleep -Milliseconds 300;$iref=TopRow;Fore;Start-Sleep -Milliseconds 300;Edge $tag 'deactivate and back' $ref
 Park
}
$p=$null
$script:started=Get-Date
$X=780;$Y=40
try {
 [IO.File]::WriteAllText("$base\config", "")
 $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --class=W66 --config $base\config --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
 $h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
 if($what -eq 'startup'){Whole 'st-launched';Report "ST fg=$([Native]::GetForegroundWindow() -eq $h) titleactive=$(Prop 'V7TitleActive') menu=$(Prop 'V7TitleMenu')"}
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0)
 if($what -eq 'startup'){Whole 'st-moved';Report "ST fg=$([Native]::GetForegroundWindow() -eq $h) titleactive=$(Prop 'V7TitleActive')"}
 Fore;Start-Sleep -Seconds 1
 if($what -eq 'startup'){Whole 'st-fore';Report "ST fg=$([Native]::GetForegroundWindow() -eq $h) titleactive=$(Prop 'V7TitleActive')";$null=[Diag]::Redraw($h,0,0,0,0);Whole 'st-redraw';throw 'diag-done'}
 if($what -eq 'inactive'){
  Fore;Park;Whole 'diag-active';Report "DIAG active"
  Away;Whole 'diag-inactive';Report "DIAG titleactive=$(Prop 'V7TitleActive')"
  Start-Sleep -Seconds 1;Whole 'diag-inactive-later'
  $null=[Diag]::Redraw($h,0,0,0,0);Start-Sleep -Milliseconds 300;Whole 'diag-inactive-redraw'
  throw 'diag-done'
 }
 if([Environment]::OSVersion.Version.Build -ge 7602) {
  Top10 'dark';Plus10 'dark'
  [IO.File]::WriteAllText("$base\config", "background = #fafafa`nforeground = #383a42`n");$null=[Native]::PostMessage($h,0x111,[IntPtr](0x4000+17),[IntPtr]::Zero);Start-Sleep -Seconds 1
  Top10 'light';Plus10 'light'
 } else {
  Caption7 'basic'
  Start-Process "C:\Windows\Resources\Ease of Access Themes\classic.theme";Start-Sleep -Seconds 8
  $panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)};Start-Sleep -Seconds 1
  $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0);Start-Sleep -Milliseconds 500
  Fore;Caption7 'classic'
 }
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch { if("$_" -eq 'diag-done'){Report 'RESULT PASS'}else{Report "RESULT FAIL $_"} }
finally {
 if($p -and !$p.HasExited){$p.Kill()}
 Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -gt $script:started } | Stop-Process -Force
 if([Environment]::OSVersion.Version.Build -lt 7602) {
  Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8
  $panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
 }
}
