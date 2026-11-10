param([string]$exe='voyager7.exe',[string]$tag='after',[string]$what='all',[string]$variants='',[switch]$elevate,[switch]$child)
# W72: Windows 7 Aero custom frame (VirtualBox win7, composition on). Voyager7
# against Notepad at the same rectangle over the same wallpaper: active,
# inactive, maximized, 1 tab (☰ in the glass caption) and 2 tabs, ☰ hover,
# pressed and focus, hit tests, and a live Aero <-> Basic switch.
# Runs as an interactive scheduled task (scripts/w72-run.py); closes what it opens.
$ErrorActionPreference='Stop'
$base='C:\v7\w72'
$report="$base\acceptance.txt"
if($elevate -and -not $child){
 # The guest-control token cannot create an elevated task: run this probe
 # again through UAC; scripts/w72-run.py answers the consent prompt (Alt+Y)
 # when consent.txt appears.
 Add-Type -Name Console -Namespace W72 -MemberDefinition '[DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow(); [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);'
 $null=[W72.Console]::ShowWindow([W72.Console]::GetConsoleWindow(),0)
 Set-Content $report "W72 $tag $what (elevating)"
 Set-Content "$base\consent.txt" 'yes'
 $q=Start-Process powershell.exe -Verb RunAs -PassThru -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $base\probe.ps1 -exe $exe -tag $tag -what $what$(if($variants){" -variants $variants"}) -child"
 $q.WaitForExit();exit
}
Set-Content $report "W72 $tag $what"
function Report($text) {
 for($retry=0;$retry -lt 50;$retry++){try{Add-Content $report $text;return}catch{Start-Sleep -Milliseconds 20}}
 throw 'report remains locked'
}
$failures=0
function Check($ok,$name) { if (!$ok) { $script:failures++; Report "FAIL $name" } else { Report "PASS $name" } }
Add-Type -ReferencedAssemblies System.Drawing @'
using System;
using System.Text;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public class N {
 [StructLayout(LayoutKind.Sequential)] public struct GuiInfo { public int size; public uint flags; public IntPtr active,focus,capture,owner,move,caret; public int left,top,right,bottom; }
 [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread,ref GuiInfo info);
 public static GuiInfo Gui(IntPtr h){GuiInfo info=new GuiInfo();info.size=Marshal.SizeOf(typeof(GuiInfo));GetGUIThreadInfo(GetWindowThreadProcessId(h,IntPtr.Zero),ref info);return info;}
 [DllImport("user32.dll",EntryPoint="MapVirtualKeyW")] public static extern uint MapVirtualKey(uint key,uint kind);
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk,byte scan,uint flags,UIntPtr extra);
 public static void InjectKey(byte key,bool release) {
  uint scan=MapVirtualKey(key,4);
  bool extended=scan>255 || (key>=33 && key<=40) || key==45 || key==46 || key==91 || key==92 || key==163 || key==165;
  keybd_event(key,(byte)scan,(extended?1u:0u)|(release?2u:0u),UIntPtr.Zero);
 }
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
 [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] static extern IntPtr SendText(IntPtr h,uint m,IntPtr w,string l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder s,int n);
 public static string Text(IntPtr h){StringBuilder s=new StringBuilder(512);GetWindowText(h,s,512);return s.ToString();}
 public static void SetText(IntPtr h,string t){SendText(h,0x000c,IntPtr.Zero,t);}
 public static int Hit(IntPtr h,int x,int y){return (int)SendMessage(h,0x84,IntPtr.Zero,(IntPtr)(((y&0xffff)<<16)|(x&0xffff)));}
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left,top,right,bottom; }
 [StructLayout(LayoutKind.Sequential)] public struct Point { public int x,y; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,ref Rect r);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,ref Rect r);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h,ref Point p);
 [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
 [StructLayout(LayoutKind.Sequential)] public struct TitleBar { public int size; public Rect bar; [MarshalAs(UnmanagedType.ByValArray,SizeConst=6)] public int[] state; }
 [DllImport("user32.dll")] static extern bool GetTitleBarInfo(IntPtr h,ref TitleBar info);
 public static string Bar(IntPtr h){TitleBar t=new TitleBar();t.state=new int[6];t.size=Marshal.SizeOf(typeof(TitleBar));GetTitleBarInfo(h,ref t);return t.bar.left+" "+t.bar.top+" "+t.bar.right+" "+t.bar.bottom;}
 [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h,int a,out Rect r,int n);
 public static string Buttons(IntPtr h){Rect r;int hr=DwmGetWindowAttribute(h,5,out r,16);return hr+" "+r.left+" "+r.top+" "+r.right+" "+r.bottom;}
 [DllImport("dwmapi.dll")] public static extern int DwmEnableComposition(uint on);
 [DllImport("dwmapi.dll")] static extern int DwmIsCompositionEnabled(out bool on);
 public static bool Composited(){bool on;DwmIsCompositionEnabled(out on);return on;}
 [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
 public static int[] Popup(){IntPtr m=FindWindow("#32768",null);Rect r=new Rect();if(m==IntPtr.Zero||!GetWindowRect(m,ref r))return new int[]{-1,-1,-1,-1};return new int[]{r.left,r.top,r.right,r.bottom};}
 [DllImport("shell32.dll",CharSet=CharSet.Unicode)] static extern uint ExtractIconEx(string file,int index,IntPtr[] large,IntPtr[] small,uint n);
 public static void Icon(IntPtr h,string exe){IntPtr[] l=new IntPtr[1],s=new IntPtr[1];ExtractIconEx(exe,0,l,s,1);SendMessage(h,0x80,(IntPtr)0,s[0]);SendMessage(h,0x80,(IntPtr)1,l[0]);}
 [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h,int a,out int v,int n);
 public static int DwmInt(IntPtr h,int a){int v=0;int hr=DwmGetWindowAttribute(h,a,out v,4);return hr<0?hr:v;}
 [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h,int i);
 [DllImport("user32.dll")] public static extern int SetWindowLong(IntPtr h,int i,int v);
 [DllImport("gdi32.dll")] static extern IntPtr CreateRectRgn(int a,int b,int c,int d);
 [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
 [DllImport("user32.dll")] static extern int GetWindowRgn(IntPtr h,IntPtr r);
 public static int Region(IntPtr h){IntPtr r=CreateRectRgn(0,0,0,0);int t=GetWindowRgn(h,r);DeleteObject(r);return t;}
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 public delegate bool EnumProc(IntPtr h,IntPtr l);
 [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h,EnumProc p,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,StringBuilder s,int n);
 public static string Children(IntPtr h){StringBuilder o=new StringBuilder();EnumChildWindows(h,delegate(IntPtr c,IntPtr l){StringBuilder n=new StringBuilder(64);GetClassName(c,n,64);Rect r=new Rect();GetWindowRect(c,ref r);o.Append(n+"@"+r.left+","+r.top+","+r.right+","+r.bottom+(IsWindowVisible(c)?"":"(hidden)")+" ");return true;},IntPtr.Zero);return o.ToString();}
 static byte[] Bytes(Bitmap b){BitmapData d=b.LockBits(new Rectangle(0,0,b.Width,b.Height),ImageLockMode.ReadOnly,PixelFormat.Format32bppRgb);byte[] o=new byte[d.Stride*d.Height];Marshal.Copy(d.Scan0,o,0,o.Length);b.UnlockBits(d);return o;}
 // Capture until two consecutive frames 400 ms apart are identical (the
 // compositor animates the glass colour after an activation change).
 public static int Stable(string path,int x,int y,int w,int h){
  Bitmap last=null;byte[] prev=null;int i;
  for(i=1;i<=12;i++){
   Bitmap b=new Bitmap(w,h,PixelFormat.Format32bppRgb);using(Graphics g=Graphics.FromImage(b)){g.CopyFromScreen(x,y,0,0,new Size(w,h));}
   byte[] now=Bytes(b);bool same=prev!=null&&now.Length==prev.Length;
   if(same){for(int k=0;k<now.Length;k++){if(now[k]!=prev[k]){same=false;break;}}}
   if(last!=null)last.Dispose();last=b;prev=now;
   if(same)break;System.Threading.Thread.Sleep(400);
  }
  last.Save(path,ImageFormat.Png);last.Dispose();return i;
 }
 public static void Save(string path,int x,int y,int w,int h){Bitmap b=new Bitmap(w,h,PixelFormat.Format32bppRgb);using(Graphics g=Graphics.FromImage(b)){g.CopyFromScreen(x,y,0,0,new Size(w,h));}b.Save(path,ImageFormat.Png);b.Dispose();}
}
'@
$null=[N]::ShowWindow([N]::GetConsoleWindow(),0)
function Elevated { [bool](([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) }
$admin=Elevated
Report "TOKEN elevated=$admin composited=$([N]::Composited()) build=$([Environment]::OSVersion.Version.Build)"
$PX=300;$PY=150;$PW=640;$PH=420
function Fore { [N]::Focus($h);for($i=0;$i -lt 50;$i++){if([N]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20};Start-Sleep -Milliseconds 200 }
function Away { $tray=[N]::FindWindow('Shell_TrayWnd',$null);[N]::Focus($tray);Start-Sleep -Milliseconds 600 }
function Key($vk,$mods) {
 foreach($m in $mods){[N]::InjectKey($m,$false)};[N]::InjectKey($vk,$false);Start-Sleep -Milliseconds 40
 [N]::InjectKey($vk,$true);foreach($m in $mods){[N]::InjectKey($m,$true)};Start-Sleep -Milliseconds 400
}
function RawKey($key) {[N]::InjectKey($key,$false);Start-Sleep -Milliseconds 60;[N]::InjectKey($key,$true);Start-Sleep -Milliseconds 400}
function Prop($name) { [N]::GetProp($h,$name).ToInt64() }
function Focused { ([N]::Gui($h)).focus }
function MenuOpen { ((([N]::Gui($h)).flags -band 4) -ne 0) }
function MenuButton { [N]::GetDlgItem($h,0x4080) }
function Click($x,$y) { $null=[N]::SetCursorPos($x,$y);Start-Sleep -Milliseconds 150;[N]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[N]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500 }
function Park { $null=[N]::SetCursorPos(940,940);Start-Sleep -Milliseconds 300 }
function Tabs($n) { for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -ne $n;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 900 }
function Place { $null=[N]::ShowWindow($h,9);Start-Sleep -Milliseconds 300;$null=[N]::SetWindowPos($h,[IntPtr]::Zero,$PX,$PY,$PW,$PH,0x4);Start-Sleep -Milliseconds 500 }
function Hide { $null=[N]::SetWindowPos($h,[IntPtr]::Zero,-3000,$PY,$PW,$PH,0x14);Start-Sleep -Milliseconds 300 }
function Theme($file) {
 Start-Process $file;Start-Sleep -Seconds 10
 $panel=[N]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[N]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)};Start-Sleep -Seconds 2
}
function Metrics($tag) {
 $wr=New-Object N+Rect;$null=[N]::GetWindowRect($h,[ref]$wr)
 $cr=New-Object N+Rect;$null=[N]::GetClientRect($h,[ref]$cr)
 $o=New-Object N+Point;$null=[N]::ClientToScreen($h,[ref]$o)
 Report "METRICS $tag window=$($wr.left) $($wr.top) $($wr.right) $($wr.bottom) client=$($o.x) $($o.y) $($cr.right)x$($cr.bottom) bar=$([N]::Bar($h)) buttons=$([N]::Buttons($h)) zoomed=$([N]::IsZoomed($h))"
}
# The window with a 16 px margin (Aero's shadow), or the top of the screen when maximized.
function Shot($name) {
 Start-Sleep -Milliseconds 700
 if([N]::IsZoomed($h)){ $t=[N]::Stable("$base\$name.png",0,0,[N]::GetSystemMetrics(0),140);Report "SHOT $name 0 0 tries=$t fg=$([int]([N]::GetForegroundWindow() -eq $h))";return }
 $wr=New-Object N+Rect;$null=[N]::GetWindowRect($h,[ref]$wr)
 $t=[N]::Stable("$base\$name.png",$wr.left-16,$wr.top-16,$wr.right-$wr.left+32,$wr.bottom-$wr.top+32)
 Report "SHOT $name $($wr.left-16) $($wr.top-16) tries=$t fg=$([int]([N]::GetForegroundWindow() -eq $h))"
}
function States($tag) {
 if($script:statesQuick){Fore;Park;Shot "$tag";Metrics $tag;return}
 Fore;Park;Shot "$tag";Metrics $tag
 Away;Shot "$tag-inactive";Fore
 $null=[N]::ShowWindow($h,3);Start-Sleep -Milliseconds 900;Fore;Park;Shot "$tag-max";Metrics "$tag-max";Away;Shot "$tag-max-inactive"
 Place;Fore
}
function Notepad($tag,$texts) {
 $script:statesQuick=($what -eq 'quick')
 # Glass shows what is behind it: Voyager7 leaves the screen while Notepad is captured.
 $save=$h;if($h -ne [IntPtr]::Zero){Hide}
 $n=Start-Process C:\Windows\System32\notepad.exe -PassThru;$null=$n.WaitForInputIdle(5000);Start-Sleep -Milliseconds 800
 $script:h=$n.MainWindowHandle;Place
 # Voyager7's own icon, so the caption icons compare pixel for pixel.
 if($exe -and (Test-Path "$base\$exe")){[N]::Icon($h,"$base\$exe")}
 foreach($t in $texts){ [N]::SetText($h,$t[1]);Start-Sleep -Milliseconds 300;States "$tag-notepad-$($t[0])" }
 $script:h=$save;$n.Kill();Start-Sleep -Milliseconds 500
 if($h -ne [IntPtr]::Zero){Place;Fore}
}

function Menu7 { return @(((Prop 'V7TitleMenuLeft')-32768),((Prop 'V7TitleMenuTop')-32768),((Prop 'V7TitleMenuRight')-32768),((Prop 'V7TitleMenuBottom')-32768)) }
function Shield7 { if((Prop 'V7TitleShieldLeft') -eq 0){return @()};return @(((Prop 'V7TitleShieldLeft')-32768),((Prop 'V7TitleShieldTop')-32768),((Prop 'V7TitleShieldRight')-32768),((Prop 'V7TitleShieldBottom')-32768)) }
function Layout($tag) {
 $o=New-Object N+Point;$null=[N]::ClientToScreen($h,[ref]$o)
 $wr=New-Object N+Rect;$null=[N]::GetWindowRect($h,[ref]$wr)
 Report "LAYOUT $tag tabs=$(Prop 'V7TabCount') frame=$(Prop 'V7AeroFrame') band=$(Prop 'V7AeroBand') strip=$(Prop 'V7TabHeight') menu=$(Prop 'V7TitleMenu') mode=$(Prop 'V7GlassMode') plate=$((Menu7) -join ' ') shield=$((Shield7) -join ' ') text=$((Prop 'V7TitleTextLeft')-32768) icon=$((Prop 'V7AeroIconRight')-32768) glow=$(Prop 'V7AeroGlow') region=$([N]::Region($h)) ncrendering=$([N]::DwmInt($h,1)) client=$($o.x) $($o.y) window=$($wr.left) $($wr.top) $($wr.right) $($wr.bottom)"
}
function Hits($tag) {
 $o=New-Object N+Point;$null=[N]::ClientToScreen($h,[ref]$o)
 $wr=New-Object N+Rect;$null=[N]::GetWindowRect($h,[ref]$wr)
 $band=Prop 'V7AeroBand';$cy=$o.y+[int]($band/2)
 $m=Menu7;$s=Shield7
 $r=@{}
 $r['top']=[N]::Hit($h,$o.x+200,$wr.top+2)
 $r['topleft']=[N]::Hit($h,$wr.left+3,$wr.top+2)
 $r['topright']=[N]::Hit($h,$wr.right-3,$wr.top+2)
 $r['icon']=[N]::Hit($h,$o.x+8,$cy)
 if((Prop 'V7TitleMenu') -eq 1){$r['plate']=[N]::Hit($h,[int](($m[0]+$m[2])/2),$cy);$r['gap']=[N]::Hit($h,$m[0]-3,$cy)}
 if($s.Count -eq 4){$r['shield']=[N]::Hit($h,[int](($s[0]+$s[2])/2),$cy)}
 $r['title']=[N]::Hit($h,$o.x+250,$cy)
 $r['close']=[N]::Hit($h,$wr.right-30,$wr.top+10)
 $r['minimize']=[N]::Hit($h,$wr.right-90,$wr.top+10)
 $r['left']=[N]::Hit($h,$wr.left+2,$wr.top+200)
 $r['bottom']=[N]::Hit($h,$wr.left+200,$wr.bottom-2)
 $r['client']=[N]::Hit($h,$o.x+200,$o.y+$band+(Prop 'V7TabHeight')+60)
 if((Prop 'V7TabHeight') -gt 0){$r['strip-app']=[N]::Hit($h,$o.x+25,$o.y+$band+17);$cr=New-Object N+Rect;$null=[N]::GetClientRect($h,[ref]$cr);$r['strip-empty']=[N]::Hit($h,$o.x+$cr.right-40,$o.y+$band+12)}
 Report ("HIT $tag "+(($r.GetEnumerator()|Sort-Object Name|ForEach-Object{"$($_.Name)=$($_.Value)"}) -join ' '))
 return $r
}
function SysMenu($tag) {
 # The icon opens the system menu under it, Alt+Space too, a right click on
 # the caption at the pointer; a double click on the caption maximizes.
 $o=New-Object N+Point;$null=[N]::ClientToScreen($h,[ref]$o);$band=Prop 'V7AeroBand'
 Fore;Click ($o.x+8) ($o.y+[int]($band/2));$pop=[N]::Popup();Report "SYSMENU $tag icon-click $($pop -join ' ') client $($o.x) $($o.y)";Shot "$tag-sysmenu-icon"
 Check ($pop[0] -ge 0 -and [Math]::Abs($pop[0]-$o.x) -le 12 -and $pop[1] -ge $o.y+$band-8 -and $pop[1] -le $o.y+$band+8) "$tag icon click opens the system menu under the icon"
 RawKey 27;Start-Sleep -Milliseconds 300;Park
 Fore;Key 32 @(18);$pop=[N]::Popup();Report "SYSMENU $tag alt-space $($pop -join ' ')";Check ($pop[0] -ge 0) "$tag Alt+Space opens the system menu";RawKey 27;Start-Sleep -Milliseconds 300
 $x=$o.x+260;$y=$o.y+[int]($band/2);$null=[N]::SetCursorPos($x,$y);Start-Sleep -Milliseconds 200;[N]::mouse_event(8,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[N]::mouse_event(16,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500
 $pop=[N]::Popup();Report "SYSMENU $tag right-click $($pop -join ' ') at $x $y";Check ($pop[0] -ge 0 -and [Math]::Abs($pop[0]-$x) -le 4) "$tag right click on the caption opens the system menu at the pointer";RawKey 27;Start-Sleep -Milliseconds 300
 $null=[N]::SetCursorPos($x,$y);Start-Sleep -Milliseconds 200;[N]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[N]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[N]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[N]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 900
 Check ([N]::IsZoomed($h)) "$tag double click on the caption maximizes";Place;Fore;Park
}
function MenuStates($tag) {
 $m=Menu7;$cx=[int](($m[0]+$m[2])/2);$cy=[int](($m[1]+$m[3])/2)
 Fore;$null=[N]::SetCursorPos($cx,$cy);Start-Sleep -Milliseconds 500;Shot "$tag-hover"
 Click $cx $cy;$open=MenuOpen;$pop=[N]::Popup();Report "POPUP $tag $($pop -join ' ') plate $($m -join ' ')";Park;Shot "$tag-pressed"
 Check $open "$tag click on the caption ☰ opens the menu"
 Check ([Math]::Abs($pop[0]-$m[0]) -le 2 -and [Math]::Abs($pop[1]-$m[3]) -le 2) "$tag menu opens under the caption ☰"
 RawKey 27;Start-Sleep -Milliseconds 300;if((Focused) -eq (MenuButton)){RawKey 27}
 Fore;Park;RawKey 18;$f=((Focused) -eq (MenuButton));Check $f "$tag Alt focuses the ☰ button";Shot "$tag-focus"
 $b=MenuButton;Report "BUTTONNAME $tag '$([N]::Text($b))'";Check ([N]::Text($b)).StartsWith('Application menu') "$tag accessible name"
 RawKey 13;Start-Sleep -Milliseconds 300;Check (MenuOpen) "$tag Enter on the focused ☰ opens the menu";RawKey 27;Start-Sleep -Milliseconds 300;if((Focused) -eq (MenuButton)){RawKey 27}
 Away;$null=[N]::SetCursorPos($cx,$cy);Start-Sleep -Milliseconds 500;Shot "$tag-inactive-hover";Park;Fore
}
$p=$null
$script:started=Get-Date
try {
 if($what -eq 'native'){
  Report "SM caption=$([N]::GetSystemMetrics(4)) sizeframe=$([N]::GetSystemMetrics(33)) padded=$([N]::GetSystemMetrics(92)) smicon=$([N]::GetSystemMetrics(49)) cxsize=$([N]::GetSystemMetrics(30)) cysize=$([N]::GetSystemMetrics(31))"
  $h=[IntPtr]::Zero
  Notepad 'ref' @(@('blank',''),@('title','Voyager7'),@('admin','Administrator: Voyager7'))
  Report 'RESULT PASS';return
 }
 if($what -eq 'native-toggle'){
  $h=[IntPtr]::Zero;$n=Start-Process C:\Windows\System32\notepad.exe -PassThru;$null=$n.WaitForInputIdle(5000);Start-Sleep -Milliseconds 800;$h=$n.MainWindowHandle;Place
  Fore;Park;Shot "$tag-np-aero"
  $null=[N]::DwmEnableComposition(0);Start-Sleep -Seconds 4;Fore;Park;Shot "$tag-np-basic"
  $null=[N]::DwmEnableComposition(1);Start-Sleep -Seconds 4;Fore;Park;Shot "$tag-np-aero2"
  $n.Kill();Report 'RESULT PASS';return
 }
 if($what -eq 'variants'){
  # W72 experiments: one launch per knob set (V7_W72_*), the strip shown so the
  # title is at the native place; then Notepad with the same title.
  [IO.File]::WriteAllText("$base\config", "window-show-tab-bar = always`n")
  foreach($v in $variants.Split('/')){
   foreach($k in @('GLOW','PASS1','DX','DY','CT','Q','STRIKE')){Remove-Item "env:V7_W72_$k" -ErrorAction SilentlyContinue}
   foreach($kv in $v.Split('+')){if($kv -match '='){$kk,$vv=$kv.Split('=');Set-Item "env:V7_W72_$kk" $vv}}
   $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --class=W72 --config $base\config --warp" -PassThru
   $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
   $h=([N]::Tools($p.Id,'Voyager7Window'))[0];Place;Fore;Start-Sleep -Milliseconds 500
   $name="$tag-v-"+($v -replace '[=+]','')
   Fore;Park;Shot $name;Layout $name
   $p.Kill();Start-Sleep -Milliseconds 800
  }
  $h=[IntPtr]::Zero;$script:statesQuick=$true
  Notepad "$tag-v" (,@('title','Voyager7'))
  Report 'RESULT PASS';return
 }
 if($variants -match '^T7='){Set-Item env:V7_W72_T7 ($variants.Substring(3))}
 if($what -eq 'startup'){
  # Frames of a fresh launch, every 60 ms for 4 s, from the first window.
  [IO.File]::WriteAllText("$base\config", "window-show-tab-bar = auto`n")
  $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --class=W72 --config $base\config --warp" -PassThru
  $sw=[Diagnostics.Stopwatch]::StartNew();$h=[IntPtr]::Zero
  while($sw.ElapsedMilliseconds -lt 30000 -and $h -eq [IntPtr]::Zero){$t=[N]::Tools($p.Id,'Voyager7Window');if($t.Count -gt 0){$h=$t[0]};Start-Sleep -Milliseconds 10}
  Report "STARTUP window after $($sw.ElapsedMilliseconds) ms"
  $wr=New-Object N+Rect;$null=[N]::GetWindowRect($h,[ref]$wr)
  for($i=0;$i -lt 60;$i++){$f="$tag-start-{0:d2}" -f $i;[N]::Save("$base\$f.png",$wr.left-16,$wr.top-16,[Math]::Min($wr.right-$wr.left+32,860),90);Report "SHOT $f $($sw.ElapsedMilliseconds)";Start-Sleep -Milliseconds 60}
  $p.Kill();Report 'RESULT PASS';return
 }
 # -variants default: an empty configuration, the shipped default (`always` since 8ed9bc1).
 [IO.File]::WriteAllText("$base\config", $(if($variants -eq 'default'){""}elseif($what -eq 'text' -or $variants -eq 'always'){"window-show-tab-bar = always`n"}else{"window-show-tab-bar = auto`n"}))
 $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --class=W72 --config $base\config --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
 $h=([N]::Tools($p.Id,'Voyager7Window'))[0]
 Place;Fore;Start-Sleep -Seconds 1
 Report "PROPS menu=$(Prop 'V7TitleMenu') span=$(Prop 'V7TitleSpan') mode=$(Prop 'V7GlassMode') tabs=$(Prop 'V7TabHeight') aero=$(Prop 'V7AeroFrame') band=$(Prop 'V7AeroBand') text='$([N]::Text($h))'"
 if($what -eq 'before'){
  States "$tag-1tab"
  Fore;Key 84 @(17,16);Tabs 2;Park;States "$tag-2tabs"
  Report 'RESULT PASS';return
 }
 Layout 'start'
 Report "DIAG style=$('{0:x}' -f [N]::GetWindowLong($h,-16)) ex=$('{0:x}' -f [N]::GetWindowLong($h,-20)) ncrendering=$([N]::DwmInt($h,1)) children=$([N]::Children($h))"
 if($what -eq 'text'){Fore;Park;Shot "$tag-text";Away;Shot "$tag-text-inactive";$null=[N]::ShowWindow($h,3);Start-Sleep -Milliseconds 900;Fore;Park;Shot "$tag-text-max";Away;Shot "$tag-text-max-inactive";Place;Layout "$tag-text";$null=Hits "$tag-text";$s=Shield7;Check ((Prop 'V7TabHeight') -gt 0 -and (Prop 'V7TitleMenu') -eq 0) "$tag one tab, strip shown, no caption ☰";if($admin){Check ($s.Count -eq 4 -and $s[0] -eq (Prop 'V7AeroIconRight')-32768+6 -and (Prop 'V7TitleTextLeft')-32768 -eq $s[2]+5) "$tag elevated: shield 6 px after the icon, title 5 px after it"};Notepad "$tag-text" @(@('title',[N]::Text($h)),@('blank',''));$script:statesQuick=$false;if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"};return}
 if($what -eq 'themes'){
  # The user's switch: the Windows 7 Basic theme, then the Aero theme again.
  Fore;Park;Shot "$tag-theme-aero";Layout "$tag-theme-aero"
  Fore;Key 84 @(17,16);Tabs 2;Park;Shot "$tag-theme-aero-2tabs";Layout "$tag-theme-aero-2tabs"
  Theme "C:\Windows\Resources\Ease of Access Themes\basic.theme";Place;Fore;Park;Layout "$tag-theme-basic-2tabs";Shot "$tag-theme-basic-2tabs"
  Check ((Prop 'V7AeroFrame') -eq 0 -and (Prop 'V7GlassMode') -eq 2) "$tag Basic theme: native frame, Basic chrome"
  Fore;Key 87 @(17,16);Tabs 1;Park;Layout "$tag-theme-basic";Shot "$tag-theme-basic"
  Check ((Prop 'V7TitleMenu') -eq 1 -and (Prop 'V7TabHeight') -eq 0) "$tag Basic theme 1 tab: ☰ in the native caption"
  Theme "C:\Windows\Resources\Themes\aero.theme";Place;Fore;Park;Layout "$tag-theme-aero2";Shot "$tag-theme-aero2"
  Check ((Prop 'V7AeroFrame') -eq 1 -and (Prop 'V7TitleMenu') -eq 1 -and [N]::DwmInt($h,1) -eq 1) "$tag Aero again: custom frame, caption ☰, compositor frame drawn"
  Fore;Key 84 @(17,16);Tabs 2;Park;Shot "$tag-theme-aero2-2tabs";Layout "$tag-theme-aero2-2tabs"
  Fore;Key 87 @(17,16);Tabs 1;Park
  if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"};return
  Report 'RESULT PASS';return
 }
 if($what -eq 'toggle'){
  # Composition off and on with Voyager7 open, nothing else.
  Fore;Park;Shot "$tag-toggle-aero";Layout "$tag-toggle-aero"
  $null=[N]::DwmEnableComposition(0);Start-Sleep -Seconds 4;Fore;Park;Layout "$tag-toggle-basic";Shot "$tag-toggle-basic"
  if($variants -eq 'release'){Fore;Key 84 @(17,16);Tabs 2;Park;Layout "$tag-toggle-basic-2tabs";Shot "$tag-toggle-basic-2tabs"}
  $null=[N]::DwmEnableComposition(1);Start-Sleep -Seconds 4;Fore;Park;Layout "$tag-toggle-aero2";Shot "$tag-toggle-aero2"
  if($variants -eq 'remedies'){
   $null=[N]::SetWindowPos($h,[IntPtr]::Zero,0,0,0,0,0x37);Start-Sleep -Seconds 2;Fore;Park;Layout "$tag-toggle-framechanged";Shot "$tag-toggle-framechanged"
   $st=[N]::GetWindowLong($h,-16);$null=[N]::SetWindowLong($h,-16,$st -band (-bnot 0x00C00000));$null=[N]::SetWindowPos($h,[IntPtr]::Zero,0,0,0,0,0x37);Start-Sleep -Milliseconds 500
   $null=[N]::SetWindowLong($h,-16,$st);$null=[N]::SetWindowPos($h,[IntPtr]::Zero,0,0,0,0,0x37);Start-Sleep -Seconds 2;Fore;Park;Layout "$tag-toggle-style";Shot "$tag-toggle-style"
  }
  Report 'RESULT PASS';return
 }
 if($what -eq 'quick'){Fore;Park;Shot "$tag-quick";$null=Hits "$tag-quick";Away;Shot "$tag-quick-inactive";Notepad "$tag-quick" (,@('title','Voyager7'));Report 'RESULT PASS';return}
 $tag1="$tag-1tab";$hit=Hits $tag1
 Check ((Prop 'V7AeroFrame') -eq 1) "$tag1 custom frame on under Aero"
 Check ((Prop 'V7TabHeight') -eq 0) "$tag1 one tab hides the strip"
 Check ((Prop 'V7TitleMenu') -eq 1) "$tag1 ☰ in the caption"
 Check ($hit['icon'] -eq 3 -and $hit['plate'] -eq 19 -and $hit['title'] -eq 2 -and $hit['top'] -eq 12) "$tag1 hit codes: icon 3, ☰ 19, title 2, top 12"
 Check ($hit['close'] -eq 20 -and $hit['minimize'] -eq 8 -and $hit['left'] -eq 10 -and $hit['bottom'] -eq 15 -and $hit['client'] -eq 1) "$tag1 caption buttons, borders and client"
 States $tag1
 MenuStates $tag1
 SysMenu $tag1
 Fore;Key 84 @(17,16);Tabs 2;Park
 $tag2="$tag-2tabs";Layout $tag2;$hit=Hits $tag2
 Check ((Prop 'V7TabHeight') -gt 0 -and (Prop 'V7TitleMenu') -eq 0) "$tag2 strip shown, no caption ☰"
 Check ($hit['strip-app'] -eq 1 -and $hit['strip-empty'] -eq 2 -and $hit['icon'] -eq 3) "$tag2 strip ☰ client, strip empty drags, icon is the system menu"
 States $tag2
 if($what -eq 'all'){
  # Live switch: composition off (Basic) and on again, as the user switching themes.
  Fore;Park;Shot "$tag2-aero-before"
  $null=[N]::DwmEnableComposition(0);Start-Sleep -Seconds 3;Fore;Park;Layout "$tag2-basic";Shot "$tag2-basic"
  Check ((Prop 'V7AeroFrame') -eq 0) "$tag2 composition off: custom frame off"
  Fore;Key 87 @(17,16);Tabs 1;Park;Layout "$tag-basic-1tab";Shot "$tag-basic-1tab"
  Check ((Prop 'V7TitleMenu') -eq 1 -and (Prop 'V7TabHeight') -eq 0) "$tag Basic 1 tab: ☰ in the native caption"
  $null=[N]::DwmEnableComposition(1);Start-Sleep -Seconds 3;Fore;Park;Layout "$tag-aero-again-1tab";Shot "$tag-aero-again-1tab"
  Check ((Prop 'V7AeroFrame') -eq 1 -and (Prop 'V7TitleMenu') -eq 1) "$tag Aero again: custom frame and caption ☰"
  Fore;Key 84 @(17,16);Tabs 2;Park;Shot "$tag-aero-again-2tabs";Fore;Key 87 @(17,16);Tabs 1;Park
 }
 Notepad $tag (,@('title',[N]::Text($h)))
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch { Report "RESULT FAIL $_ at $($_.InvocationInfo.ScriptLineNumber)" }
finally {
 if(-not [N]::Composited()){$null=[N]::DwmEnableComposition(1)}
 if($what -eq 'themes'){Theme 'C:\Windows\Resources\Themes\aero.theme'}
 if($p -and !$p.HasExited){$p.Kill()}
 Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -gt $script:started } | Stop-Process -Force
}
