param([string]$exe='voyager7.exe',[string]$tag='after',[string]$what='all')
# W70 (from the W68 probe): the administrator shield revised, elevated and normal.
# Runs as an interactive scheduled task (RunLevel HighestAvailable = elevated,
# LeastPrivilege = normal); closes what it opens. what = all | ipc-start | ipc-check.
$ErrorActionPreference='Stop'
$base='C:\v7\w70'
$report="$base\acceptance.txt"
Set-Content $report "W70 $tag"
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
function Win10($tag) {
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o)
 $cw=[W70]::Width($h)
 # The shield slot: the tab row's 36 px end margin before the 3 caption buttons (96 DPI).
 # W71: with one tab the shield and its "Administrator" label end there; the
 # status region is the 129 px before the caption buttons (the "+" ends at 267).
 $sl=$o.x+$cw-123-36;$sx=$sl+18;$mx=$o.x+20;$my=$o.y+17
 Fore;Park;Whole "$tag-rest"
 TitleChecks $tag
 $lit=Lit ($o.x+$cw-123-129) ($o.y+8) 128 20;Report "SLOT $tag client=$($cw-123-36)..$($cw-123) lit=$lit shield=$((Prop 'V7AdminShield')-1) label=$((Prop 'V7AdminLabel')-1)"
 Check (($lit -gt 0) -eq $admin) "$tag status drawn at the right end only when elevated"
 Check ((Lit ($o.x+1) ($o.y+10) 6 18) -eq 0) "$tag nothing left of the ☰"
 $hs=[W70]::Hit($h,$sx,$my);$hm=[W70]::Hit($h,$mx,$my);$h0=[W70]::Hit($h,$o.x+2,$my);$ht=[W70]::Hit($h,$o.x+41+60,$my);$hn=[W70]::Hit($h,$o.x+$cw-123+20,$my)
 Report "HIT $tag slot=$hs menu-left=$h0 menu=$hm tab=$ht minimize=$hn"
 Check ($hs -eq 2) "$tag shield slot drags (HTCAPTION)"
 Check ($hm -eq 1 -and $h0 -eq 1) "$tag ☰ is client from x=0"
 Check ($ht -eq 1) "$tag first tab at x=41"
 Check ($hn -eq 8) "$tag minimize unchanged"
 $null=[Native]::SetCursorPos($sx,$my);Start-Sleep -Milliseconds 500;Whole "$tag-shield-hover"
 Click $mx $my;$open=MenuOpen;$pop=[W70]::Popup();Report "POPUP $tag $($pop -join ' ') client $($o.x) $($o.y)";Park;Whole "$tag-menu-pressed"
 Check $open "$tag click on the ☰ opens the menu"
 Check ([Math]::Abs($pop[0]-$o.x) -le 2) "$tag menu opens under the ☰ at the left edge"
 RawKey 27;Start-Sleep -Milliseconds 300;if((Focused) -eq (MenuButton)){RawKey 27}
 Click $sx $my;Check (-not (MenuOpen)) "$tag click on the shield slot opens nothing";if(MenuOpen){RawKey 27}
 Fore;Park;Away;Whole "$tag-inactive";Fore
 Fore;$null=[Native]::ShowWindow($h,3);Start-Sleep -Milliseconds 900;Park;MaxWide "$tag-max"
 $mw=[W70]::Width($h);$ms=$o.x;$o2=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o2)
 $hs=[W70]::Hit($h,$o2.x+$mw-123-18,$o2.y+17);Report "HIT $tag max slot=$hs";Check ($hs -eq 2) "$tag maximized shield slot drags"
 $null=[Native]::ShowWindow($h,9);Start-Sleep -Milliseconds 700
 Fore;Key 84 @(17,16);Tabs 2;Key 84 @(17,16);Tabs 3;Park;Whole "$tag-3tabs"
 $hs=[W70]::Hit($h,$sx,$my);Report "HIT $tag 3tabs slot=$hs";Check ($hs -eq 2) "$tag 3 tabs: shield slot still drags"
 Away;Whole "$tag-3tabs-inactive";Fore
 Fore;$null=[Native]::ShowWindow($h,3);Start-Sleep -Milliseconds 900;Park;MaxWide "$tag-3tabs-max";Away;MaxWide "$tag-3tabs-max-inactive";Fore
 $null=[Native]::ShowWindow($h,9);Start-Sleep -Milliseconds 700
 Fore;Key 87 @(17,16);Tabs 2;Key 87 @(17,16);Tabs 1;Park
}
function Shield7 {
 if((Prop 'V7TitleShieldLeft') -eq 0){return @()}
 return @(((Prop 'V7TitleShieldLeft')-32768),((Prop 'V7TitleShieldTop')-32768),((Prop 'V7TitleShieldRight')-32768),((Prop 'V7TitleShieldBottom')-32768))
}
function Notepads($tag,$text) {
 # Notepad at the same rectangle, its title blank and then V7's own: the native
 # caption to compare the strip-visible title span against (w70-analyse.py).
 $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr)
 $n=Start-Process notepad -PassThru;$null=$n.WaitForInputIdle(5000);Start-Sleep -Milliseconds 800
 $nh=$n.MainWindowHandle;$null=[Native]::SetWindowPos($nh,[IntPtr]::Zero,$wr.left,$wr.top,$wr.right-$wr.left,$wr.bottom-$wr.top,0)
 $save=$h;$h=$nh
 foreach($pair in @(@('blank',''),@('title',$text))){
  [W70]::SetText($h,$pair[1]);Start-Sleep -Milliseconds 300
  Fore;Park;Whole "$tag-notepad-$($pair[0])";Away;Whole "$tag-notepad-$($pair[0])-inactive"
  Fore;$null=[Native]::ShowWindow($h,3);Start-Sleep -Milliseconds 900;Park;Max "$tag-notepad-$($pair[0])-max";Away;Max "$tag-notepad-$($pair[0])-max-inactive"
  Fore;$null=[Native]::ShowWindow($h,9);Start-Sleep -Milliseconds 700
 }
 $h=$save;$n.Kill();Start-Sleep -Milliseconds 500
}
function Win7($tag) {
 # Strip hidden (W71): icon, 6 px, ☰ plate, 6 px, shield, 5 px, title.
 Check ((Prop 'V7TabHeight') -eq 0) "$tag one tab hides the strip"
 $m=@(((Prop 'V7TitleMenuLeft')-32768),((Prop 'V7TitleMenuTop')-32768),((Prop 'V7TitleMenuRight')-32768),((Prop 'V7TitleMenuBottom')-32768))
 $s=Shield7;$tl=(Prop 'V7TitleTextLeft')-32768;Report "TITLEMENU $tag $($m -join ' ') text=$tl shield=$($s -join ' ')"
 Check (($s.Count -eq 4) -eq $admin) "$tag caption shield only when elevated"
 if($admin){Check ($s[0] -eq $m[2]+6 -and $tl -eq $s[2]+5) "$tag shield 6 px after the ☰, title 5 px after the shield"}
 else{Check ($tl -eq $m[2]+7) "$tag title 7 px after the ☰ (unchanged)"}
 Fore;Park;Whole "$tag-rest"
 TitleChecks $tag
 $cx=[int](($m[0]+$m[2])/2);$cy=[int](($m[1]+$m[3])/2)
 # W71: the icon, then 6 px of caption, then the plate.
 $hi=[W70]::Hit($h,$m[0]-10,$cy);$hg=[W70]::Hit($h,$m[0]-3,$cy);Report "HIT $tag icon=$hi icon-gap=$hg"
 Check ($hi -eq 3 -and $hg -eq 2) "$tag the icon is HTSYSMENU and the gap before the ☰ drags"
 $null=[Native]::SetCursorPos($cx,$cy);Start-Sleep -Milliseconds 400;Whole "$tag-hover"
 Click $cx $cy;Check (MenuOpen) "$tag click opens the menu";Park;Whole "$tag-pressed";RawKey 27;Start-Sleep -Milliseconds 300
 if($admin){$hs=[W70]::Hit($h,[int](($s[0]+$s[2])/2),[int](($s[1]+$s[3])/2));$hg=[W70]::Hit($h,$m[2]+5,$cy);Report "HIT $tag caption-shield=$hs gap=$hg";Check ($hs -eq 2 -and $hg -eq 2) "$tag caption shield and gap drag (HTCAPTION)"}
 Fore;RawKey 18;Whole "$tag-focus";RawKey 27
 Away;Whole "$tag-inactive";Fore
 Fore;$null=[Native]::ShowWindow($h,3);Start-Sleep -Milliseconds 900;Park;Max "$tag-max";Away;Max "$tag-max-inactive";Fore
 $null=[Native]::ShowWindow($h,9);Start-Sleep -Milliseconds 900
 # Strip visible: two tabs. The caption keeps the shield (icon, 6 px, shield,
 # 5 px, title: where the plate began); the strip has none: the tabs start
 # right after the ☰ slot.
 Fore;Key 84 @(17,16);Tabs 2;Park
 Check ((Prop 'V7TabHeight') -gt 0) "$tag two tabs show the strip"
 $s=Shield7;$tl=(Prop 'V7TitleTextLeft')-32768;$ml=Prop 'V7TitleMenu'
 $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr)
 Report "STRIPCAPTION $tag menu=$ml text=$tl shield=$($s -join ' ') window=$($wr.left) $($wr.top)"
 Check ($ml -eq 0) "$tag no ☰ in the caption with the strip shown"
 Check (($s.Count -eq 4) -eq $admin) "$tag caption shield with the strip shown only when elevated"
 if($admin){
  Check ($tl -eq $s[2]+5) "$tag strip shown: title 5 px after the shield"
  Check ($s[0] -eq $m[0]) "$tag strip shown: the shield takes the plate's place (6 px after the icon)"
  $hs=[W70]::Hit($h,[int](($s[0]+$s[2])/2),[int](($s[1]+$s[3])/2));$hi=[W70]::Hit($h,$s[0]-10,[int](($s[1]+$s[3])/2));Report "HIT $tag strip-caption-shield=$hs icon=$hi"
  Check ($hs -eq 2) "$tag strip shown: caption shield drags (HTCAPTION)"
  Check ($hi -eq 3) "$tag strip shown: the icon is still the system menu (HTSYSMENU)"
 }
 Whole "$tag-strip"
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o)
 $ht=[W70]::Hit($h,$o.x+62,$o.y+17);Report "HIT $tag strip-x62=$ht";Check ($ht -eq 1) "$tag strip: x=62 is the first tab (no strip shield cell)"
 $null=[Native]::SetCursorPos($o.x+25,$o.y+17);Start-Sleep -Milliseconds 400;Whole "$tag-strip-app-hover"
 Click ($o.x+25) ($o.y+17);Check (MenuOpen) "$tag strip ☰ opens the menu";Park;Whole "$tag-strip-pressed";RawKey 27;Start-Sleep -Milliseconds 300
 if((Focused) -eq (MenuButton)){RawKey 27}
 Fore;Park;Whole "$tag-strip-active"
 Away;Whole "$tag-strip-inactive";Fore
 Fore;$null=[Native]::ShowWindow($h,3);Start-Sleep -Milliseconds 900;Park;Max "$tag-strip-max";Away;Max "$tag-strip-max-inactive";Fore
 $null=[Native]::ShowWindow($h,9);Start-Sleep -Milliseconds 900;Fore;Park
 # A title change with the strip shown goes through the owned span too.
 $text=[W70]::Text($h)
 Notepads $tag $text
 Fore;Key 87 @(17,16);Tabs 1;Park
 Check ((Prop 'V7TabHeight') -eq 0) "$tag back to one tab hides the strip"
 $m2=(Prop 'V7TitleMenuLeft')-32768;Check ($m2 -eq $m[0]) "$tag ☰ back in the caption at the same place"
 Fore;Park;Whole "$tag-rest-again"
}
function Theme($file) {
 Start-Process $file;Start-Sleep -Seconds 8
 $panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)};Start-Sleep -Seconds 1
}
$p=$null
$script:started=Get-Date
$X=780;$Y=40
try {
 [IO.File]::WriteAllText("$base\config", "")
 $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --class=W70 --config $base\config --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
 $h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0)
 Fore;Start-Sleep -Seconds 1
 if($what -eq 'diag'){
  # Where the UI thread waits, and whether input reaches it.
  $g=[Native]::Gui($h);$fg=[Native]::GetForegroundWindow()
  Report "DIAG fg=$fg h=$h active=$($g.active) focus=$($g.focus) flags=$($g.flags) span=$(Prop 'V7TitleSpan') menu=$(Prop 'V7TitleMenu') mode=$(Prop 'V7GlassMode') tabs=$(Prop 'V7TabCount')"
  $p.Refresh();foreach($t in $p.Threads){$r='';try{$r=$t.WaitReason}catch{};Report "THREAD $($t.Id) $($t.ThreadState) $r"}
  foreach($w in [Native]::Tools($p.Id,$null)){$sb=New-Object System.Text.StringBuilder 64;$null=[Native]::GetClassName($w,$sb,64);Report "WINDOW $w $sb '$([W70]::Text($w))'"}
  Fore;Key 84 @(17,16);Start-Sleep -Seconds 1;Report "DIAG after ctrl+shift+t tabs=$(Prop 'V7TabCount')"
  $g=[Native]::Gui($h);Report "DIAG focus=$($g.focus) active=$($g.active)"
  Whole 'diag'
  [Pix]::Save("$base\diag-screen.png",0,0,1024,768);Report "SHOT diag-screen"
  Report 'RESULT PASS';return
 }
 if([Environment]::OSVersion.Version.Build -ge 7602) {
  Win10 "dark-$tag"
  [IO.File]::WriteAllText("$base\config", "background = #fafafa`nforeground = #383a42`n");$null=[Native]::PostMessage($h,0x111,[IntPtr](0x4000+17),[IntPtr]::Zero);Start-Sleep -Seconds 1
  Win10 "light-$tag"
 } else {
  Win7 "basic-$tag"
  Theme "C:\Windows\Resources\Ease of Access Themes\classic.theme"
  $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0);Start-Sleep -Milliseconds 500
  Fore;Win7 "classic-$tag"
  if($what -eq 'hc'){
   Theme "C:\Windows\Resources\Ease of Access Themes\hcblack.theme"
   $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0);Start-Sleep -Milliseconds 500
   Fore;Win7 "hc-$tag"
  }
 }
 Report "FORE click fallbacks=$($script:foreClicks)"
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch { Report "RESULT FAIL $_ at $($_.InvocationInfo.ScriptLineNumber)" }
finally {
 if($p -and !$p.HasExited){$p.Kill()}
 Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -gt $script:started } | Stop-Process -Force
 if([Environment]::OSVersion.Version.Build -lt 7602) {
  Theme 'C:\Windows\Resources\Themes\aero.theme'
 }
}
