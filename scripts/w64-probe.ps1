param([string]$exe='voyager7.exe',[string]$tag='after')
# W64: title-bar ☰ states (Win7 Basic/Classic, Win10 dark/light), the hidden-strip
# flash on a caption ☰ click (rapid frame capture), and when the Win10 focus ring
# shows. Runs as an interactive scheduled task; closes what it opens.
$ErrorActionPreference='Stop'
$base='C:\v7\w64'
$report="$base\acceptance.txt"
Set-Content $report "W64 $tag"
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
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
function Shot($name) {
 Start-Sleep -Milliseconds 600
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size);$b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
 $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr)
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o)
 Report "SHOT $name $($wr.left) $($wr.top) $($wr.right) $($wr.bottom) client $($o.x) $($o.y)"
}
function Prop($name) { [Native]::GetProp($h,$name).ToInt64() }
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
function Focused { ([Native]::Gui($h)).focus }
function MenuOpen { ((([Native]::Gui($h)).flags -band 4) -ne 0) }
function MenuButton { [Native]::GetDlgItem($h,0x4080) }
function Ring($what) {
 $f=Focused;$b=MenuButton
 $state="focus=" + $(if($f -eq [IntPtr]::Zero){'none'}elseif($f -eq $h){'terminal'}elseif($f -eq $b){'menu-button'}else{'other'}) + " V7AppFocus=$(Prop 'V7AppFocus')"
 Report "RING $what $state"
 return ((Prop 'V7AppFocus') -eq 0 -and $f -ne $b)
}
function Click($x,$y) { $null=[Native]::SetCursorPos($x,$y);Start-Sleep -Milliseconds 150;[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500 }
function Park { $null=[Native]::SetCursorPos(700,850);Start-Sleep -Milliseconds 300 }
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
 Check ((Prop 'V7TabHeight') -eq 0) "$tag one tab hides the strip"
 Check ((Prop 'V7TitleMenu') -eq 1) "$tag title-bar menu button shown"
 $m=TitleMenu;Report "TITLEMENU $tag $($m -join ' ') text=$((Prop 'V7TitleTextLeft')-32768)"
 Fore;Park;Shot "$tag-rest"
 $null=[Native]::SetCursorPos([int](($m[0]+$m[2])/2),[int](($m[1]+$m[3])/2));Start-Sleep -Milliseconds 400;Shot "$tag-hover"
 Click ([int](($m[0]+$m[2])/2)) ([int](($m[1]+$m[3])/2));Check (MenuOpen) "$tag click opens the menu";Park;Shot "$tag-pressed";RawKey 27;Start-Sleep -Milliseconds 300
 Fore;RawKey 18;Check ((Focused) -eq (MenuButton)) "$tag Alt focuses the menu button";Shot "$tag-focus";RawKey 27
 Check (Ring "$tag-after-alt-esc") "$tag Esc clears the focus state"
 Away;Shot "$tag-inactive"
 $null=[Native]::SetCursorPos([int](($m[0]+$m[2])/2),[int](($m[1]+$m[3])/2));Start-Sleep -Milliseconds 400;Shot "$tag-inactive-hover";Park
 Fore
 Flash "$tag-flash-fresh"
 # A second tab shows the strip; closing it hides the strip again, with the
 # strip's widget and surfaces still alive.
 Key 84 @(17,16);for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -lt 2;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 600
 Check ((Prop 'V7TabHeight') -gt 0) "$tag two tabs show the strip"
 Key 87 @(17,16);for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -gt 1;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 800
 Check ((Prop 'V7TabHeight') -eq 0) "$tag back to one tab hides the strip"
 Fore;Flash "$tag-flash-after-tabs"
 Fore;RawKey 18;Shot "$tag-focus-after-tabs";RawKey 27
}
function Caption10($tag) {
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o)
 $mx=$o.x+20;$my=$o.y+17
 Check (Ring "$tag-startup") "$tag no focus ring at startup"
 Fore;Park;Shot "$tag-rest"
 Fore;$null=[Native]::SetCursorPos($mx,$my);Start-Sleep -Milliseconds 500;Shot "$tag-hover"
 Click $mx $my;Check (MenuOpen) "$tag click opens the menu";Park;Shot "$tag-pressed";RawKey 27;Start-Sleep -Milliseconds 400
 Check (Ring "$tag-after-click-esc") "$tag no focus ring after a click and Esc";Shot "$tag-after-click-esc"
 Click $mx $my;Click ($o.x+300) ($o.y+300);Start-Sleep -Milliseconds 300
 Check (Ring "$tag-after-click-dismiss") "$tag no focus ring after a click and an outside click"
 Away;Click ($o.x+500) ($o.y+12);Start-Sleep -Milliseconds 300
 Check (Ring "$tag-after-reactivate") "$tag no focus ring after deactivate and reactivate"
 Fore;RawKey 18;Check ((Focused) -eq (MenuButton)) "$tag Alt focuses the menu button";Park;Shot "$tag-focus"
 # A click on the tab (the strip child) while the ☰ has keyboard focus.
 Click ($o.x+120) ($o.y+18);Start-Sleep -Milliseconds 300
 Check (Ring "$tag-alt-then-tab-click") "$tag a click on the tab clears the focus ring";Park;Shot "$tag-alt-then-tab-click"
 Fore;RawKey 18;RawKey 27;Check (Ring "$tag-alt-esc") "$tag Alt then Esc clears the focus ring"
 Fore;RawKey 18;Away;Fore;Start-Sleep -Milliseconds 300;Check (Ring "$tag-alt-away-back") "$tag Alt, switch away and back clears the focus ring";Park;Shot "$tag-alt-away-back"
 Fore;RawKey 18;Click $mx $my;Start-Sleep -Milliseconds 300;$open=MenuOpen;RawKey 27;Start-Sleep -Milliseconds 300
 Check (Ring "$tag-alt-then-menu-click") "$tag Alt then a click on the ☰ and Esc clears the focus ring"
 Fore;RawKey 18;Click ($o.x+300) ($o.y+300);Check (Ring "$tag-alt-then-terminal-click") "$tag Alt then a terminal click clears the focus ring"
 # Two tabs: hover on the inactive tab next to the ☰ hover.
 Key 84 @(17,16);for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -lt 2;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 700
 Key 49 @(18);Start-Sleep -Milliseconds 400
 $null=[Native]::SetCursorPos($mx,$my);Start-Sleep -Milliseconds 500;Shot "$tag-2tabs-hover"
 $null=[Native]::SetCursorPos($o.x+330,$o.y+18);Start-Sleep -Milliseconds 500;Shot "$tag-2tabs-tab-hover"
 Key 87 @(17,16);for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -gt 1;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 500
 Park
}
function Ring10($tag) {
 # More routes to the focused state on Win10 (each one checked from a clean state).
 $o=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$o)
 $mx=$o.x+20;$my=$o.y+17
 function Clean { Fore;Click ($o.x+300) ($o.y+300);Park }
 Clean;Away;Click $mx $my;Start-Sleep -Milliseconds 300;$open=MenuOpen;RawKey 27;Start-Sleep -Milliseconds 300
 Check (Ring "$tag-click-while-inactive") "$tag a click on the ☰ while inactive leaves no ring (menu opened: $open)"
 Clean;Click $mx $my;RawKey 18;Start-Sleep -Milliseconds 300;Report "MENU after Alt: $(MenuOpen)"
 Check (Ring "$tag-menu-closed-by-alt") "$tag Alt closing the menu leaves no ring";Park;Shot "$tag-menu-closed-by-alt";RawKey 27
 Clean;[Native]::InjectKey(16,$false);Start-Sleep -Milliseconds 50;RawKey 18;[Native]::InjectKey(16,$true);Start-Sleep -Milliseconds 300
 Check (Ring "$tag-shift-held-alt") "$tag Alt tapped while Shift is held leaves no ring";RawKey 27
 Clean;[Native]::InjectKey(17,$false);Start-Sleep -Milliseconds 50;RawKey 18;[Native]::InjectKey(17,$true);Start-Sleep -Milliseconds 300
 Check (Ring "$tag-ctrl-held-alt") "$tag Alt tapped while Ctrl is held leaves no ring";RawKey 27
 Clean;[Native]::InjectKey(16,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey(18,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey(16,$true);Start-Sleep -Milliseconds 50;[Native]::InjectKey(18,$true);Start-Sleep -Milliseconds 300
 Check (Ring "$tag-shift-alt-shift-up-first") "$tag Shift, Alt, Shift up, Alt up leaves no ring";RawKey 27
 Clean;Key 65 @();Check ((Focused) -eq $h -and !(MenuOpen)) "$tag typing after the chords reaches the terminal (no menu mode)"
 Clean;[Native]::InjectKey(18,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey(16,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey(16,$true);[Native]::InjectKey(18,$true);Start-Sleep -Milliseconds 300
 Check (Ring "$tag-alt-shift") "$tag Alt+Shift leaves no ring";RawKey 27
 Clean;[Native]::InjectKey(18,$false);Start-Sleep -Milliseconds 50;RawKey 9;Start-Sleep -Milliseconds 200;[Native]::InjectKey(18,$true);Start-Sleep -Milliseconds 600
 [Native]::InjectKey(18,$false);Start-Sleep -Milliseconds 50;RawKey 9;Start-Sleep -Milliseconds 200;[Native]::InjectKey(18,$true);Start-Sleep -Milliseconds 800
 Report "ALTTAB foreground back: $([Native]::GetForegroundWindow() -eq $h)"
 Check (Ring "$tag-alt-tab-round-trip") "$tag Alt+Tab away and back leaves no ring";Shot "$tag-alt-tab-round-trip"
 Clean;Key 80 @(17,16);Start-Sleep -Milliseconds 500;RawKey 27;Start-Sleep -Milliseconds 400
 Check (Ring "$tag-palette-esc") "$tag palette and Esc leave no ring"
 Clean;Click $mx $my;[Native]::InjectKey(18,$false);Start-Sleep -Milliseconds 40;[Native]::InjectKey(18,$true);Start-Sleep -Milliseconds 300;$m2=MenuOpen;Start-Sleep -Milliseconds 300
 Check (Ring "$tag-menu-alt-tap") "$tag Alt tap with the menu open leaves no ring (menu still open: $m2)";Park;Shot "$tag-menu-alt-tap";RawKey 27;RawKey 27
 Clean;Click $mx $my;RawKey 27;RawKey 18;Start-Sleep -Milliseconds 300
 Check ((Focused) -eq (MenuButton)) "$tag a deliberate Alt tap still focuses the ☰";RawKey 27
}
$p=$null
$X=780;$Y=40
try {
 [IO.File]::WriteAllText("$base\config", "")
 $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --class=W64 --config $base\config --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
 $h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0)
 Fore;Start-Sleep -Seconds 1
 if([Environment]::OSVersion.Version.Build -lt 7602) {
  Caption7 'basic'
  Start-Process "C:\Windows\Resources\Ease of Access Themes\classic.theme";Start-Sleep -Seconds 8
  $panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)};Start-Sleep -Seconds 1
  $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0);Start-Sleep -Milliseconds 500
  Fore;Caption7 'classic'
 } else {
  if($tag -like 'ring*'){Ring10 'dark';throw 'ring-only'}
  Caption10 'dark';Ring10 'dark'
  [IO.File]::WriteAllText("$base\config", "background = #fafafa`nforeground = #383a42`n");$null=[Native]::PostMessage($h,0x111,[IntPtr](0x4000+17),[IntPtr]::Zero);Start-Sleep -Seconds 1
  Fore;Caption10 'light'
 }
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch { if("$_" -eq 'ring-only'){ if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"} } else { Report "RESULT FAIL $_" } }
finally {
 if($p -and !$p.HasExited){$p.Kill()}
 if([Environment]::OSVersion.Version.Build -lt 7602) {
  Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8
  $panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
 }
}
