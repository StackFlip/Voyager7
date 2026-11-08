$ErrorActionPreference='Stop'
$base='C:\v7\tabs-w51'
$report="$base\acceptance.txt"
Set-Content $report 'Tabs Part 1'
function Report($text) {
 for($retry=0;$retry -lt 50;$retry++){try{Add-Content $report $text;return}catch{Start-Sleep -Milliseconds 20}}
 throw 'report remains locked'
}
function WaitCount($count) {
 for($wait=0;$wait -lt 100;$wait++){if((Prop 'Count') -eq $count){return $true};Start-Sleep -Milliseconds 50};return $false
}
function Check($ok,$name) { if (!$ok) { throw "FAIL $name" }; Report "PASS $name" }
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Native {
 public static IntPtr Root(int process) {
  IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++){after=FindWindowEx(IntPtr.Zero,after,"Voyager7Window",null);if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)return after;}
  return IntPtr.Zero;
 }

 public static IntPtr Notice(int process) {
  IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++){after=FindWindowEx(IntPtr.Zero,after,"Voyager7ConfigNotice",null);if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)return after;}
  return IntPtr.Zero;
 }

 [DllImport("user32.dll",EntryPoint="MapVirtualKeyW")] public static extern uint MapVirtualKey(uint key,uint kind);
 public static void InjectKey(byte key,bool release) {
  uint scan=MapVirtualKey(key,4);
  bool extended=scan>255 || (key>=33 && key<=40) || key==45 || key==46 || key==91 || key==92 || key==163 || key==165;
  keybd_event(key,(byte)scan,(extended?1u:0u)|(release?2u:0u),UIntPtr.Zero);
 }
 [DllImport("dwmapi.dll")] public static extern int DwmEnableComposition(uint action);
 [DllImport("dwmapi.dll")] public static extern int DwmIsCompositionEnabled(out int value);
 public struct Rect {public int left,top,right,bottom;}
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,out Rect r);
 [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);

 public static IntPtr Tooltip(int process) {
  IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++){after=FindWindowEx(IntPtr.Zero,after,"tooltips_class32",null);if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)return after;}
  return IntPtr.Zero;
 }

 [StructLayout(LayoutKind.Sequential)] public struct MenuInfo { public int size; public uint flags; public IntPtr active,focus,capture,owner,move,caret; public int left,top,right,bottom; }
 [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread,ref MenuInfo info);
 public static MenuInfo Gui(IntPtr h){MenuInfo info=new MenuInfo();info.size=Marshal.SizeOf(typeof(MenuInfo));GetGUIThreadInfo(GetWindowThreadProcessId(h,IntPtr.Zero),ref info);return info;}

 [DllImport("user32.dll",EntryPoint="SystemParametersInfoW")] public static extern bool SetParameters(uint action,uint arg,IntPtr value,uint flags);
 [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint action,uint arg,ref int value,uint flags);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h,string name);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);

 [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint access,bool inherit,int id);
 [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr handle);
 [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr handle,out uint code);
 public static uint ExitCode(IntPtr handle) {uint code;return GetExitCodeProcess(handle,out code)?code:uint.MaxValue;}

 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string c,string t);
 [DllImport("user32.dll",EntryPoint="GetWindowThreadProcessId")] static extern uint WindowProcess(IntPtr window,out uint id);
 public static IntPtr Settings(int process) {
  IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++) { after=FindWindowEx(IntPtr.Zero,after,"Voyager7Inspector",null); if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)return after; }
  return IntPtr.Zero;
 }

 [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,IntPtr id);
 [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a,uint b,bool attach);
 [DllImport("user32.dll")] public static extern IntPtr SetFocus(IntPtr h);
 public static void Focus(IntPtr h) {
  uint current=GetCurrentThreadId(), target=GetWindowThreadProcessId(h,IntPtr.Zero), fg=GetWindowThreadProcessId(GetForegroundWindow(),IntPtr.Zero);
  bool a=fg!=0 && fg!=current && AttachThreadInput(current,fg,true);
  bool b=target!=current && target!=fg && AttachThreadInput(current,target,true);
  SetForegroundWindow(h);SetFocus(h);
  if(b) AttachThreadInput(current,target,false);if(a) AttachThreadInput(current,fg,false);
 }

 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref Point p);
 public struct Point { public int X,Y; }
 [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int z,uint f);
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk,byte scan,uint flags,UIntPtr extra);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string t);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr h,uint id,uint flags);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetSystemMenu(IntPtr h,bool reset);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetMenuString(IntPtr h,uint id,StringBuilder s,int n,uint flags);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr FindString(IntPtr h,uint m,IntPtr w,string s);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern bool SetWindowText(IntPtr h,string s);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr ReadText(IntPtr h,uint m,IntPtr n,StringBuilder text);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder text,int count);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
# Hide only the console hosting this scheduled probe.
$probeConsole=[Native]::GetConsoleWindow();if($probeConsole -ne [IntPtr]::Zero){$null=[Native]::ShowWindow($probeConsole,0)}

function Shot($name) {
 if($name -ne 'drag' -and $name -ne 'menu' -and $name -ne 'tooltip'){for($settle=0;$settle -lt 100;$settle++){if((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Moving') -eq 0){break};Start-Sleep -Milliseconds 50}}
 Start-Sleep -Milliseconds 300
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size);$b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
}
function Key($vk,$mods) {
 $newTab=($vk -eq 84 -and $mods -contains 17 -and $mods -contains 16);$before=Prop 'Count'
 if((Prop 'Height') -gt 0){for($settle=0;$settle -lt 100;$settle++){if((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Moving') -eq 0){break};Start-Sleep -Milliseconds 50}}
 [Native]::Focus($h)
 for($focusWait=0;$focusWait -lt 50;$focusWait++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20}
 if([Native]::GetForegroundWindow() -ne $h){throw 'keyboard target is not foreground'}
 Start-Sleep -Milliseconds 50
 foreach($m in $mods) {[Native]::InjectKey($m,$false)}
 Start-Sleep -Milliseconds 50
 [Native]::InjectKey($vk,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey($vk,$true)
 [array]::Reverse($mods);foreach($m in $mods) {[Native]::InjectKey($m,$true)}
 Start-Sleep -Milliseconds 400
 if($newTab){$null=WaitCount ([Math]::Min(64,$before+1))}
}
function Prop($name) { [Native]::GetProp($h,"V7Tab$name").ToInt64() }
function Active($id) { for($wait=0;$wait -lt 50;$wait++){if((Prop 'Active') -eq (($id-0x2000)/2+1) -and ($id -ne 0x2000 -or ([Math]::Abs((Prop 'ActiveLeft')-32768) -lt 2 -and (Prop 'Moving') -eq 0))){return $true};Start-Sleep -Milliseconds 100};return $false }
function Button($id) {
 if((Prop 'Height') -eq 0) { return [IntPtr]::Zero }
 if($id -eq 0x3000 -or (($id-0x2000)/2) -lt (Prop 'Count')) {return $h};return [IntPtr]::Zero
}
function Click($id) {
 [Native]::Focus($h)
 $expected=Prop 'Count';if($id -eq 0x3000){$expected++}elseif(($id%2) -eq 1){$expected--}
 for($settle=0;$settle -lt 100;$settle++){if((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Moving') -eq 0){break};Start-Sleep -Milliseconds 50}
 $point=New-Object Native+Point;$point.Y=16;$pitch=Prop 'Pitch'
 if($id -eq 0x3000){$point.X=(Prop 'Count')*$pitch+14}
 elseif(($id%2) -eq 1){$point.X=([int](($id-0x2001)/2)+1)*$pitch-19}
 else{$point.X=[int](($id-0x2000)/2)*$pitch+10}
 $null=[Native]::ClientToScreen($h,[ref]$point);$null=[Native]::SetCursorPos($point.X,$point.Y)
 [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500
 $null=WaitCount $expected
}
function Text($w) { $b=New-Object Text.StringBuilder 1024;$null=[Native]::GetWindowText($w,$b,1024);$b.ToString() }
function Content {
 $list=[Native]::GetDlgItem($inspector,101);$count=[Native]::SendMessage($list,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32();$rows=@()
 for ($i=0;$i -lt $count;$i++) { $n=[Native]::SendMessage($list,0x018a,[IntPtr]$i,[IntPtr]::Zero).ToInt32();$s=New-Object Text.StringBuilder ($n+1);$null=[Native]::ReadText($list,0x0189,[IntPtr]$i,$s);$rows+=$s.ToString() }
 return ($rows -join "`n")
}
function Capture { $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2;[IO.File]::ReadAllText("$base\diag.screen.txt") }
function Point($x,$y) {
 $point=New-Object Native+Point;$point.X=$x;$point.Y=$y
 $null=[Native]::ClientToScreen($h,[ref]$point);$null=[Native]::SetCursorPos($point.X,$point.Y)
}
function BeginDrag {
 Point 20 16;Mouse 2 0
 for($wait=0;$wait -lt 100;$wait++){if(([Native]::Gui($h)).capture -eq $h){break};Start-Sleep -Milliseconds 50}
 Check (([Native]::Gui($h)).capture -eq $h) 'tab press captures before pointer movement'
}
function Mouse($flags,$data) { [Native]::mouse_event($flags,0,0,$data,[UIntPtr]::Zero) }
function RawKey($key) { [Native]::keybd_event($key,0,0,[UIntPtr]::Zero);[Native]::keybd_event($key,0,2,[UIntPtr]::Zero) }

function Launch($exe) {
 Set-Content "$base\config" $(if($exe -eq 'baseline.exe'){'window-show-tab-bar=never'}else{'window-show-tab-bar=always'})
 $script:p=Start-Process "$base\$exe" -ArgumentList '--shell cmd.exe --title CAPTION_TEST --warp --config C:\v7\tabs-w51\config' -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3;$p.Refresh();$script:h=[Native]::Root($p.Id)
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,80,80,800,600,0);[Native]::Focus($h);Point 300 200;Start-Sleep -Seconds 1
}
function TitleShot($name) {
 $r=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$r)
 $origin=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$origin);$nativeHeight=$origin.Y-$r.top;if($nativeHeight -lt 1){$nativeHeight=32}
 $b=New-Object Drawing.Bitmap 800,$nativeHeight;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen((New-Object Drawing.Point $r.left,$r.top),[Drawing.Point]::Empty,(New-Object Drawing.Size 800,$nativeHeight));$b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
}
function Hit($x,$y) {
 $pt=New-Object Native+Point;$pt.X=$x;$pt.Y=$y;$null=[Native]::ClientToScreen($h,[ref]$pt)
 [Native]::SendMessage($h,0x84,[IntPtr]::Zero,[IntPtr](($pt.X -band 65535) -bor (($pt.Y -band 65535) * 65536))).ToInt32()
}
function Tap($x,$y) { Point $x $y;Mouse 2 0;Start-Sleep -Milliseconds 100;Mouse 4 0;Start-Sleep -Milliseconds 600 }
try {
 $hadPersonalization=[Native]::FindWindow('CabinetWClass','Personalization') -ne [IntPtr]::Zero
 Launch 'baseline.exe';$custom=[Native]::GetProp($h,'V7Caption').ToInt64()
 TitleShot 'before';Stop-Process -Id $p.Id;Start-Sleep -Seconds 1
 Launch 'voyager7.exe';TitleShot 'after';Shot '1-tab'
 $custom=[Native]::GetProp($h,'V7Caption').ToInt64()
 if($custom -eq 0) {
  Check ([Environment]::OSVersion.Version.Build -lt 10240) 'native caption on legacy OS'
  $a=[Drawing.Bitmap]::FromFile("$base\before.png");$b=[Drawing.Bitmap]::FromFile("$base\after.png");$diff=0
  for($y=0;$y -lt $a.Height;$y++){for($x=0;$x -lt 800;$x++){if($a.GetPixel($x,$y) -ne $b.GetPixel($x,$y)){$diff++}}}
  $a.Dispose();$b.Dispose();Check ($diff -eq 0) "native title region pixel identical ($diff differences)"
  Report "GLASS mode=$([Native]::GetProp($h,'V7GlassMode')) margin=$([Native]::GetProp($h,'V7GlassMargin'))"
  Check ((Prop 'Height') -gt 0) 'strip visible below native caption'
  Check ([Native]::SendMessage($h,0x14,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -eq 1) 'client erase suppressed for complete strip copies'
  Check ((Hit 500 16) -eq 2) 'empty strip is caption'
  Check ((Hit 80 16) -eq 1) 'tab remains client'
  [Native]::Focus($h)
  for($focusWait=0;$focusWait -lt 100 -and [Native]::GetForegroundWindow() -ne $h;$focusWait++){[Native]::Focus($h);Start-Sleep -Milliseconds 50}
  Check ([Native]::GetForegroundWindow() -eq $h) 'caption double click target foreground'
  $null=[Native]::SetWindowPos($h,[IntPtr](-1),0,0,0,0,0x13)
  Point 500 16;Start-Sleep -Milliseconds 200;Mouse 2 0;Start-Sleep -Milliseconds 50;Mouse 4 0;Start-Sleep -Milliseconds 80;Mouse 2 0;Start-Sleep -Milliseconds 50;Mouse 4 0;Start-Sleep -Seconds 1
  Check ([Native]::IsZoomed($h)) 'strip double click maximizes';Shot 'maximized'
  $null=[Native]::ShowWindow($h,9);Start-Sleep -Seconds 1
  $r=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$r);$left=$r.left
  Point 500 16;Mouse 2 0;Start-Sleep -Milliseconds 100;Point 550 70;Start-Sleep -Milliseconds 200;Mouse 4 0;Start-Sleep -Seconds 1
  $null=[Native]::GetWindowRect($h,[ref]$r);Check ($r.left -ne $left) 'strip drag moves window'
  Point 500 16;Mouse 8 0;Mouse 16 0;Start-Sleep -Seconds 1;Check (([Native]::Gui($h)).flags -band 4) 'strip right click system menu';RawKey 27
  for($i=0;$i -lt 4;$i++){Key 84 @(17,16)};Check ((Prop 'Count') -eq 5) 'five tabs created before screenshot';Shot '5-tabs';Point 100 16;Shot 'hover-close';Shot 'hover-max'
  $other=Start-Process "$base\voyager7.exe" -ArgumentList '--class=W51Inactive --shell cmd.exe --warp' -PassThru
  $null=$other.WaitForInputIdle(30000);Start-Sleep -Seconds 2;$other.Refresh();$null=[Native]::SetWindowPos([Native]::Root($other.Id),[IntPtr]::Zero,700,400,400,300,0);[Native]::Focus([Native]::Root($other.Id));Shot 'inactive';Stop-Process -Id $other.Id

  [Native]::Focus($h)
  $composition=0;$null=[Native]::DwmIsCompositionEnabled([ref]$composition)
  if($composition -ne 0){
   Check ([Native]::GetProp($h,'V7GlassMode').ToInt32() -eq 1 -and [Native]::GetProp($h,'V7GlassMargin').ToInt32() -eq (Prop 'Height')) 'composition and successful full-height frame extension'
   $null=[Native]::DwmEnableComposition(0);Start-Sleep -Seconds 3
   Check ([Native]::GetProp($h,'V7GlassMode').ToInt32() -ne 1) 'live composition off fallback'
   $null=[Native]::DwmEnableComposition(1);Start-Sleep -Seconds 3
   Check ([Native]::GetProp($h,'V7GlassMode').ToInt32() -eq 1) 'live composition restored'
  }else{Report 'ENVIRONMENT composition unavailable; glass requires owner test on Aero hardware'}
  foreach($name in @('basic','classic')) {
   Start-Process "C:\Windows\Resources\Ease of Access Themes\$name.theme"
   Start-Sleep -Seconds 8;[Native]::Focus($h)
   $mode=[Native]::GetProp($h,'V7GlassMode').ToInt32()
   Report "THEME $name mode=$mode"
   Check ($mode -eq $(if($name -eq 'basic'){2}else{3})) "$name live fallback"
   $null=[Native]::SetWindowPos($h,[IntPtr](-1),0,0,0,0,0x13);Start-Sleep -Milliseconds 500
   Shot "$name-fallback"
   $null=[Native]::SetWindowPos($h,[IntPtr](-2),0,0,0,0,0x13)
  }
  Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8;[Native]::Focus($h)
  $restored=0;$null=[Native]::DwmIsCompositionEnabled([ref]$restored)
  Check ($restored -eq $composition) 'original composition state restored after Aero selection'
  $savedH=$h;$savedP=$p;$np=$null
  try {
   Set-Content "$base\notice-config" 'window-show-tab-bar=never'
   $np=Start-Process "$base\voyager7.exe" -ArgumentList '--class=W51Notice --shell cmd.exe --config C:\v7\tabs-w51\notice-config --warp' -PassThru
   $null=$np.WaitForInputIdle(30000);Start-Sleep -Seconds 3;$np.Refresh();$h=[Native]::Root($np.Id)
   [IO.File]::AppendAllText("$base\notice-config","unknown-notice-test=bad`r`n")
   Key 188 @(17,16)
   $notice=[IntPtr]::Zero
   for($wait=0;$wait -lt 50;$wait++){$notice=[Native]::Notice($np.Id);if($notice -ne [IntPtr]::Zero){break};Start-Sleep -Milliseconds 50}
   Check ($notice -ne [IntPtr]::Zero) 'notice opens for its own window'
   $beforeNotice=New-Object Native+Rect;$null=[Native]::GetWindowRect($notice,[ref]$beforeNotice)
   Check ((Prop 'Height') -eq 0) 'notice starts with never strip hidden'
   [IO.File]::AppendAllText("$base\notice-config","window-show-tab-bar=always`r`n")
   Key 188 @(17,16)
   $afterNotice=New-Object Native+Rect
   for($wait=0;$wait -lt 50;$wait++){$notice=[Native]::Notice($np.Id);$null=[Native]::GetWindowRect($notice,[ref]$afterNotice);if((Prop 'Height') -gt 0 -and ($afterNotice.top-$beforeNotice.top) -eq (Prop 'Height')){break};Start-Sleep -Milliseconds 50}
   Check ((Prop 'Count') -eq 1 -and (Prop 'Height') -gt 0 -and ($afterNotice.top-$beforeNotice.top) -eq (Prop 'Height')) 'reloaded notice follows newly visible strip'
   [IO.File]::AppendAllText("$base\notice-config","window-show-tab-bar=never`r`n")
   Key 188 @(17,16)
   $afterNotice=New-Object Native+Rect
   for($wait=0;$wait -lt 50;$wait++){$notice=[Native]::Notice($np.Id);$null=[Native]::GetWindowRect($notice,[ref]$afterNotice);if((Prop 'Height') -eq 0 -and $afterNotice.top -eq $beforeNotice.top){break};Start-Sleep -Milliseconds 50}
   Check ((Prop 'Height') -eq 0 -and $afterNotice.top -eq $beforeNotice.top) 'reloaded notice follows hidden strip'
  } finally {
   if($np -and !$np.HasExited){Stop-Process -Id $np.Id}
   $h=$savedH;$p=$savedP
  }


 } else {
  $a=[Drawing.Bitmap]::FromFile("$base\before.png");$b=[Drawing.Bitmap]::FromFile("$base\after.png");$diff=0
  for($y=0;$y -lt $a.Height;$y++){for($x=0;$x -lt 800;$x++){if($a.GetPixel($x,$y) -ne $b.GetPixel($x,$y)){$diff++}}}
  $a.Dispose();$b.Dispose();Check ($diff -eq 0) "Win10 caption pixel identical ($diff differences)"
  $r=New-Object Native+Rect;$null=[Native]::GetClientRect($h,[ref]$r);$w=$r.right;$bw=41
  foreach($entry in @(@(1,0,13),@(400,0,12),@(($w-1),0,14),@(80,16,1),@(500,16,2),@(($w-100),16,8),@(($w-60),16,9),@(($w-20),16,20),@(200,100,1))) {
   Check ((Hit $entry[0] $entry[1]) -eq $entry[2]) "hit $($entry[0]),$($entry[1]) = $($entry[2])"
  }
  Point ($w-20) 16;Shot 'hover-close';Point ($w-60) 16;Shot 'hover-max'
  Tap ($w-60) 16;Check ([Native]::IsZoomed($h)) 'maximize click'
  Shot 'maximized';$outer=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$outer);Check (($outer.bottom-8) -le [Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Bottom) 'maximized content respects taskbar';Check ((Hit 80 0) -eq 1) 'maximized tab top edge client'
  $maxClient=New-Object Native+Rect;$null=[Native]::GetClientRect($h,[ref]$maxClient);Tap ($maxClient.right-60) 16;Check (![Native]::IsZoomed($h)) 'restore caption button click'
  Tap 500 16;Tap 500 16
  # Native double-click through an actual pair within the system interval.
  [Native]::Focus($h)
  for($focusWait=0;$focusWait -lt 100 -and [Native]::GetForegroundWindow() -ne $h;$focusWait++){[Native]::Focus($h);Start-Sleep -Milliseconds 50}
  Check ([Native]::GetForegroundWindow() -eq $h) 'caption double click target foreground'
  $null=[Native]::SetWindowPos($h,[IntPtr](-1),0,0,0,0,0x13)
  Point 500 16;Start-Sleep -Milliseconds 200;Mouse 2 0;Start-Sleep -Milliseconds 50;Mouse 4 0;Start-Sleep -Milliseconds 80;Mouse 2 0;Start-Sleep -Milliseconds 50;Mouse 4 0;Start-Sleep -Seconds 1
  Check ([Native]::IsZoomed($h)) 'empty caption double click maximizes'
  $null=[Native]::ShowWindow($h,9);Start-Sleep -Seconds 1
  $r=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$r);$left=$r.left
  Point 500 16;Mouse 2 0;Start-Sleep -Milliseconds 100;Point 550 70;Start-Sleep -Milliseconds 200;Mouse 4 0;Start-Sleep -Seconds 1
  $null=[Native]::GetWindowRect($h,[ref]$r);Check ($r.left -ne $left) 'drag empty caption moves window'
  foreach($x in @(400,1)) {
   $old=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$old)
   Point $x 1;Mouse 2 0;Start-Sleep -Milliseconds 100;Point ($x+20) 25;Start-Sleep -Milliseconds 200;Mouse 4 0;Start-Sleep -Milliseconds 500
   $now=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$now);Check ($now.top -ne $old.top) "top/corner resize x=$x"
  }
  Key 32 @(18);Check (([Native]::Gui($h)).flags -band 4) 'Alt Space system menu';RawKey 27;Start-Sleep -Milliseconds 500
  Report "before right menu flags=$(([Native]::Gui($h)).flags) hit=$(Hit 500 16)"
  Point 500 16;Mouse 8 0;Start-Sleep -Milliseconds 100;Mouse 16 0;Start-Sleep -Seconds 1;Check (([Native]::Gui($h)).flags -band 4) 'caption right-click system menu';RawKey 27
  foreach($key in @(38,40,37,39)){
   Key $key @(91);$snap=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$snap);$work=[Windows.Forms.Screen]::PrimaryScreen.WorkingArea
   if($key -eq 38){Check ([Native]::IsZoomed($h)) 'Win Up maximizes'}
   if($key -eq 40){Check (![Native]::IsZoomed($h)) 'Win Down restores'}
   if($key -eq 37){Check ([Math]::Abs($snap.left-$work.Left) -le 16 -and ($snap.right-$snap.left) -lt $work.Width*0.75) 'Win Left snaps left'}
   if($key -eq 39 -and [Math]::Abs($snap.right-$work.Right) -gt 16){Key $key @(91);$null=[Native]::GetWindowRect($h,[ref]$snap)}
   if($key -eq 39){Check ([Math]::Abs($snap.right-$work.Right) -le 16 -and ($snap.right-$snap.left) -lt $work.Width*0.75) 'Win Right snaps right'}
   Report "SNAP key=$key rect=$($snap.left),$($snap.top),$($snap.right),$($snap.bottom)"
  }
  $null=[Native]::ShowWindow($h,9);$null=[Native]::SetWindowPos($h,[IntPtr]::Zero,80,80,800,600,0)
  for($i=0;$i -lt 4;$i++){Key 84 @(17,16)};Check ((Prop 'Count') -eq 5) 'five tabs created before screenshot';Shot '5-tabs'
  $other=Start-Process "$base\voyager7.exe" -ArgumentList '--class=CaptionW50Inactive --shell cmd.exe --warp' -PassThru
  $null=$other.WaitForInputIdle(30000);Start-Sleep -Seconds 2;$other.Refresh();$null=[Native]::SetWindowPos([Native]::Root($other.Id),[IntPtr]::Zero,700,400,400,300,0);[Native]::Focus([Native]::Root($other.Id));Shot 'inactive';Stop-Process -Id $other.Id
  [Native]::Focus($h);$null=[Native]::GetClientRect($h,[ref]$r);Tap ($r.right-100) 16;Check ([Native]::IsIconic($h)) 'minimize click';$null=[Native]::ShowWindow($h,9);Start-Sleep -Seconds 1
  $null=[Native]::GetClientRect($h,[ref]$r);Tap ($r.right-20) 16;Start-Sleep -Seconds 1;$p.Refresh();Check ($p.HasExited) 'close click'
 }
 Report 'RESULT PASS'
} catch {Report "RESULT FAIL $_";throw} finally {
 if([Environment]::OSVersion.Version.Build -lt 7602){$null=[Native]::DwmEnableComposition(1);Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 5;$themePanel=[Native]::FindWindow('CabinetWClass','Personalization');if(!$hadPersonalization -and $themePanel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($themePanel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}}if($p -and !$p.HasExited){Stop-Process -Id $p.Id}}
