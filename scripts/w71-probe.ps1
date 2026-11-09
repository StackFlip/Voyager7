param([string]$exe='voyager7.exe',[string]$tag='after',[string]$what='all')
# W71 (from the W70 probe): the Windows 10/11 elevated status, (c) shield and
# "Administrator" label collapsing to (a) the shield alone; elevated and normal.
# Runs as an interactive scheduled task (RunLevel HighestAvailable = elevated,
# LeastPrivilege = normal); closes what it opens. what = all.
$ErrorActionPreference='Stop'
$base='C:\v7\w71'
$report="$base\acceptance.txt"
Set-Content $report "W71 $tag"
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
Add-Type @'
using System;using System.Text;using System.Runtime.InteropServices;
public class W70 {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder s,int n);
 public static string Text(IntPtr h){StringBuilder s=new StringBuilder(512);GetWindowText(h,s,512);return s.ToString();}
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 public static int Hit(IntPtr h,int x,int y){return (int)SendMessage(h,0x84,IntPtr.Zero,(IntPtr)(((y&0xffff)<<16)|(x&0xffff)));}
 [StructLayout(LayoutKind.Sequential)] public struct R { public int left,top,right,bottom; }
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out R r);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindow(string c,string t);
 [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out R r);
 public static int Width(IntPtr h){R r;GetClientRect(h,out r);return r.right;}
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr h,uint m,IntPtr w,string l);
 public static void SetText(IntPtr h,string t){SendMessageW(h,0x000c,IntPtr.Zero,t);}
 public static int[] Popup(){IntPtr m=FindWindow("#32768",null);R r;if(m==IntPtr.Zero||!GetWindowRect(m,out r))return new int[]{-1,-1,-1,-1};return new int[]{r.left,r.top,r.right,r.bottom};}
}
'@
function Elevated { [bool](([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) }
$admin=Elevated
Report "TOKEN elevated=$admin"
function Whole($name) {
 Start-Sleep -Milliseconds 500
 $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr)
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o)
 [Pix]::Save("$base\$name.png",$wr.left-12,$wr.top-12,[Math]::Min($wr.right-$wr.left+24,1000),140)
 Report "SHOT $name $($wr.left-12) $($wr.top-12) $($wr.left) $($wr.top) $($wr.right) $($wr.bottom) client $($o.x) $($o.y)"
}
function Max($name) { Start-Sleep -Milliseconds 500;[Pix]::Save("$base\$name.png",0,0,1000,60);Report "SHOT $name 0 0 1000 60" }
function MaxWide($name) { Start-Sleep -Milliseconds 500;$w=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width;[Pix]::Save("$base\$name.png",0,0,$w,60);Report "SHOT $name 0 0 $w 60" }
# A non-elevated task is held by the foreground lock on Windows 7: when
# SetForegroundWindow does not take, a real click in the client's lower right
# corner activates the window (W70 runs: either binary could lose it).
function Fore {
 [Native]::Focus($h);for($i=0;$i -lt 50;$i++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20}
 if([Native]::GetForegroundWindow() -ne $h){
  $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr)
  $null=[Native]::SetCursorPos($wr.right-60,$wr.bottom-60);Start-Sleep -Milliseconds 100
  [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 40;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  for($i=0;$i -lt 50;$i++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20}
  $script:foreClicks++
 }
 Start-Sleep -Milliseconds 150
}
$script:foreClicks=0
function Away { $tray=[Native]::FindWindow('Shell_TrayWnd',$null);[Native]::Focus($tray);Start-Sleep -Milliseconds 500 }
function Key($vk,$mods) {
 foreach($m in $mods){[Native]::InjectKey($m,$false)};[Native]::InjectKey($vk,$false);Start-Sleep -Milliseconds 40
 [Native]::InjectKey($vk,$true);foreach($m in $mods){[Native]::InjectKey($m,$true)};Start-Sleep -Milliseconds 400
}
function RawKey($key) {[Native]::InjectKey($key,$false);Start-Sleep -Milliseconds 60;[Native]::InjectKey($key,$true);Start-Sleep -Milliseconds 400}
function Prop($name) { [Native]::GetProp($h,$name).ToInt64() }
function Focused { ([Native]::Gui($h)).focus }
function MenuOpen { ((([Native]::Gui($h)).flags -band 4) -ne 0) }
function MenuButton { [Native]::GetDlgItem($h,0x4080) }
function Click($x,$y) { $null=[Native]::SetCursorPos($x,$y);Start-Sleep -Milliseconds 150;[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500 }
function Park { $null=[Native]::SetCursorPos(700,850);Start-Sleep -Milliseconds 300 }
function Tabs($n) { for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -ne $n;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 700 }
function TitleChecks($tag) {
 $t=[W70]::Text($h);Report "TITLE $tag '$t'"
 Check ($t.StartsWith('Administrator: ') -eq $admin) "$tag window text says Administrator only when elevated"
 Fore;RawKey 18;$b=MenuButton;$name=[W70]::Text($b);Report "BUTTONNAME $tag '$name'"
 Check (($name -eq 'Application menu, running as administrator') -eq $admin -and $name.StartsWith('Application menu')) "$tag ☰ accessible name"
 if((Focused) -eq $b){RawKey 27}
}
# Lit pixels in a client rectangle: those differing from its top-left pixel.
function Lit($x,$y,$w,$hh) { $n=0;for($r=0;$r -lt $hh;$r++){$row=[Pix]::Row($x,$y+$r,$w);foreach($c in $row){if($c -ne $row[0]){$n++}}};return $n }
# W71 status properties (crate::caption::status): client x + 1, 0 when absent.
function Status { return @(((Prop 'V7AdminShield')-1),((Prop 'V7AdminLabel')-1)) }
# The label's state while a tab is added or closed: every distinct value of
# V7AdminLabel in 1.5 s after the chord, and a frame burst of the right end.
function Watch($tag,$vk,$name) {
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o);$cw=[W70]::Width($h)
 [Burst]::Start($o.x+$cw-123-260,$o.y,260,32)
 # The value before the chord, then every change (the first paint after the
 # chord can land before the first 10 ms poll).
 $last=(Prop 'V7AdminLabel')-1;$seen=@($last)
 foreach($m in @(17,16)){[Native]::InjectKey($m,$false)};[Native]::InjectKey($vk,$false);Start-Sleep -Milliseconds 40
 [Native]::InjectKey($vk,$true);foreach($m in @(17,16)){[Native]::InjectKey($m,$true)}
 for($i=0;$i -lt 150;$i++){$v=(Prop 'V7AdminLabel')-1;if($v -ne $last){$seen+=$v;$last=$v};Start-Sleep -Milliseconds 10}
 $burst=[Burst]::Stop("$base\$tag-$name-burst.png")
 Report "WATCH $tag $name label=$($seen -join ',') burst $burst";Report "SHOT $tag-$name-burst"
 return ,$seen
}
function Win10($tag) {
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o)
 $cw=[W70]::Width($h);$my=$o.y+17;$mx=$o.x+20
 # (a): the shield centred in the 36 px drag margin before the caption buttons.
 $alone=$cw-123-36+[int][Math]::Floor((36-11)/2)
 Fore;Park;Whole "$tag-1tab"
 TitleChecks $tag
 $st=Status;Report "STATUS $tag 1tab shield=$($st[0]) label=$($st[1]) width=$cw"
 if($admin){
  Check ($st[1] -ge 0) "$tag 1 tab: (c) shield and label"
  Check ($st[1] -eq $st[0]+11+6) "$tag label 6 px after the shield"
  $hl=[W70]::Hit($h,$o.x+$st[1]+30,$my);$hs=[W70]::Hit($h,$o.x+$st[0]+5,$my);$hm=[W70]::Hit($h,$mx,$my);$ht=[W70]::Hit($h,$o.x+101,$my)
  Report "HIT $tag label=$hl shield=$hs menu=$hm tab=$ht"
  Check ($hl -eq 2 -and $hs -eq 2) "$tag label and shield drag (HTCAPTION)"
  Check ($hm -eq 1 -and $ht -eq 1) "$tag ☰ at 0..41 and the first tab at 41 are unchanged"
  Click ($o.x+$st[1]+30) $my;Check (-not (MenuOpen)) "$tag click on the label opens nothing";if(MenuOpen){RawKey 27}
  Click ($o.x+$st[0]+5) $my;Check (-not (MenuOpen)) "$tag click on the shield opens nothing";if(MenuOpen){RawKey 27}
  Fore;Park
 } else {
  Check ($st[0] -lt 0 -and $st[1] -lt 0) "$tag normal window: no status"
 }
 Away;Whole "$tag-1tab-inactive";Fore
 Fore;$null=[Native]::ShowWindow($h,3);Start-Sleep -Milliseconds 900;Park;MaxWide "$tag-1tab-max"
 $st=Status;Report "STATUS $tag 1tab-max shield=$($st[0]) label=$($st[1])"
 if($admin){Check ($st[1] -ge 0) "$tag maximized: (c)"}
 $null=[Native]::ShowWindow($h,9);Start-Sleep -Milliseconds 700
 Fore;Key 84 @(17,16);Tabs 2;Park;Whole "$tag-2tabs"
 $st=Status;Report "STATUS $tag 2tabs shield=$($st[0]) label=$($st[1])"
 if($admin){Check ($st[1] -ge 0) "$tag 2 tabs (800 px): (c)"}
 Fore;Park
 $seen=Watch $tag 84 'add3';Tabs 3;Park;Whole "$tag-3tabs"
 $st=Status;Report "STATUS $tag 3tabs shield=$($st[0]) label=$($st[1])"
 if($admin){
  Check ($st[1] -lt 0 -and $st[0] -eq $alone) "$tag 3 tabs: (a) the shield alone in the drag margin"
  Check ($seen.Count -eq 2 -and $seen[0] -ge 0 -and $seen[1] -lt 0) "$tag adding the 3rd tab collapses the label once"
  $hs=[W70]::Hit($h,$o.x+$alone+5,$my);Check ($hs -eq 2) "$tag 3 tabs: shield drags"
 }
 Away;Whole "$tag-3tabs-inactive";Fore
 Fore;Key 84 @(17,16);Tabs 4;Key 84 @(17,16);Tabs 5;Key 84 @(17,16);Tabs 6;Key 84 @(17,16);Tabs 7;Key 84 @(17,16);Tabs 8;Park;Whole "$tag-8tabs"
 $st=Status;Report "STATUS $tag 8tabs shield=$($st[0]) label=$($st[1]) scroll=$(Prop 'V7TabCount')"
 if($admin){Check ($st[1] -lt 0 -and $st[0] -eq $alone) "$tag 8 tabs (scrolling): (a)"}
 Fore;Key 87 @(17,16);Tabs 7;Key 87 @(17,16);Tabs 6;Key 87 @(17,16);Tabs 5;Key 87 @(17,16);Tabs 4;Key 87 @(17,16);Tabs 3;Park
 $seen=Watch $tag 87 'close3';Tabs 2;Park
 $st=Status;Report "STATUS $tag back-2tabs shield=$($st[0]) label=$($st[1])"
 if($admin){
  Check ($st[1] -ge 0) "$tag back to 2 tabs: (c) again"
  Check ($seen.Count -eq 2 -and $seen[0] -lt 0 -and $seen[1] -ge 0) "$tag closing the 3rd tab shows the label once"
 }
 Fore;Key 87 @(17,16);Tabs 1;Park
 # Narrow windows, one tab: 560 px wide keeps (c), 500 px collapses to (a).
 foreach($w in @(560,500)){
  $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,$w,600,0);Start-Sleep -Milliseconds 900
  $cw2=[W70]::Width($h);Fore;Park;Whole "$tag-narrow$w"
  $st=Status;Report "STATUS $tag narrow$w shield=$($st[0]) label=$($st[1]) width=$cw2"
  if($admin){
   $a2=$cw2-123-36+12
   if($w -eq 560){Check ($st[1] -ge 0) "$tag 560 px, 1 tab: (c)"}else{Check ($st[1] -lt 0 -and $st[0] -eq $a2) "$tag 500 px, 1 tab: (a)"}
  }
 }
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0);Start-Sleep -Milliseconds 900;Fore;Park
}
$p=$null
$script:started=Get-Date
$X=780;$Y=40
try {
 [IO.File]::WriteAllText("$base\config", "")
 $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --class=W71 --config $base\config --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
 $h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0)
 Fore;Start-Sleep -Seconds 1
 if([Environment]::OSVersion.Version.Build -ge 7602) {
  Win10 "dark-$tag"
  [IO.File]::WriteAllText("$base\config", "background = #fafafa`nforeground = #383a42`n");$null=[Native]::PostMessage($h,0x111,[IntPtr](0x4000+17),[IntPtr]::Zero);Start-Sleep -Seconds 1
  Win10 "light-$tag"
 } else {
  Report 'SKIP Windows 7: the W70 probe covers the caption'
 }
 Report "FORE click fallbacks=$($script:foreClicks)"
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch { Report "RESULT FAIL $_ at $($_.InvocationInfo.ScriptLineNumber)" }
finally {
 if($p -and !$p.HasExited){$p.Kill()}
}
