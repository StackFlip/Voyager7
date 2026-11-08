$ErrorActionPreference='Stop'
$base='C:\v7\tabs-w49'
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
 [DllImport("user32.dll")] public static extern bool GetCursorPos(ref Point p);
 public static IntPtr Root(int process) {
  IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++){after=FindWindowEx(IntPtr.Zero,after,"Voyager7Window",null);if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)return after;}
  return IntPtr.Zero;
 }

 [DllImport("user32.dll",EntryPoint="MapVirtualKeyW")] public static extern uint MapVirtualKey(uint key,uint kind);
 public static void InjectKey(byte key,bool release) {
  uint scan=MapVirtualKey(key,4);
  bool extended=scan>255 || (key>=33 && key<=40) || key==45 || key==46 || key==91 || key==92 || key==163 || key==165;
  keybd_event(key,(byte)scan,(extended?1u:0u)|(release?2u:0u),UIntPtr.Zero);
 }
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
function CaptionOffset {
 if([Native]::GetProp($h,'V7Caption').ToInt64() -eq 0 -and [Native]::GetProp($h,'V7GlassMode').ToInt64() -eq 0){return 0}
 $count=[Native]::GetProp($h,'V7TabCount').ToInt32()
 if([Native]::GetProp($h,'V7CaptionRegions').ToInt32() -eq ($count+2)) {
  $index=$count+1;$suffix=[string][char](65+[int][Math]::Floor($index/26))+[string][char](65+($index%26))
  return ([Native]::GetProp($h,('V7C'+$suffix+'R')).ToInt32()-1)
 }
 if([Native]::GetProp($h,'V7GlassMode').ToInt64() -ne 0){return 54}
 return 41
}
function Prop($name) { [Native]::GetProp($h,"V7Tab$name").ToInt64() }
function Active($id) { for($wait=0;$wait -lt 50;$wait++){if((Prop 'Active') -eq (($id-0x2000)/2+1) -and ($id -ne 0x2000 -or ([Math]::Abs((Prop 'ActiveLeft')-32768-(CaptionOffset)) -lt 2 -and (Prop 'Moving') -eq 0))){return $true};Start-Sleep -Milliseconds 100};return $false }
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
 if((CaptionOffset) -gt 0) {
  $index=0;if($id -eq 0x3000){$index=Prop 'Count'}else{$index=[int][Math]::Floor(($id-0x2000)/2)}
  $suffix=[string][char](65+[int][Math]::Floor($index/26))+[string][char](65+($index%26))
  $left=[Native]::GetProp($h,('V7C'+$suffix+'L')).ToInt32()-1
  $right=[Native]::GetProp($h,('V7C'+$suffix+'R')).ToInt32()-1
  if($id -ne 0x3000 -and ($id%2) -eq 1){$point.X=$right-14}else{$point.X=$left+10}
 }else{$point.X += CaptionOffset};$null=[Native]::ClientToScreen($h,[ref]$point);$null=[Native]::SetCursorPos($point.X,$point.Y)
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
 $point.X += CaptionOffset;$null=[Native]::ClientToScreen($h,[ref]$point);$null=[Native]::SetCursorPos($point.X,$point.Y)
}
function DragTarget { if((CaptionOffset) -gt 0){return 400};return 500 }
function BeginDrag {
 Point 20 16;Mouse 2 0
 for($wait=0;$wait -lt 100;$wait++){if(([Native]::Gui($h)).capture -eq $h){break};Start-Sleep -Milliseconds 50}
 Check (([Native]::Gui($h)).capture -eq $h) 'tab press captures before pointer movement'
}
function Mouse($flags,$data) { [Native]::mouse_event($flags,0,0,$data,[UIntPtr]::Zero) }
function RawKey($key) { [Native]::keybd_event($key,0,0,[UIntPtr]::Zero);[Native]::keybd_event($key,0,2,[UIntPtr]::Zero) }
function Builds {
 $previous=$script:diagnosticSerial
 $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero)
 for($wait=0;$wait -lt 100;$wait++) {
  Start-Sleep -Milliseconds 50
  try {
   $bytes=[IO.File]::ReadAllBytes("$base\diag")
   if($bytes.Length -ge 56){$serial=[BitConverter]::ToUInt64($bytes,0)
    if($null -eq $previous -or $serial -ne $previous){
     $script:diagnosticSerial=$serial;$script:terminalFrames=[BitConverter]::ToUInt64($bytes,8)
     return [BitConverter]::ToUInt64($bytes,48)
    }
   }
  } catch {}
 }
 throw 'fresh terminal diagnostic snapshot timed out'
}

$p=$null;$oldMotion=1
try {
 $null=[Native]::SystemParametersInfo(0x1042,0,[ref]$oldMotion,0)
 $motion=1;$null=[Native]::SetParameters(0x1043,0,[IntPtr]$motion,0)
 [IO.File]::WriteAllText("$base\config","window-show-tab-bar=always`r`n")
 [IO.File]::Delete("$base\diag")
 $p=Start-Process "$base\voyager7.exe" -ArgumentList '--shell cmd.exe --config C:\v7\tabs-w49\config --diag-file C:\v7\tabs-w49\diag --warp' -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3;$p.Refresh();$h=[Native]::Root($p.Id);for($rootWait=0;$rootWait -lt 50 -and $h -eq [IntPtr]::Zero;$rootWait++){Start-Sleep -Milliseconds 100;$h=[Native]::Root($p.Id)}
 Check ($h -ne [IntPtr]::Zero) 'window opens'
 $null=[Native]::SetWindowPos($h,[IntPtr](-1),60,60,0,0,65);[Native]::Focus($h)
 Check ((Prop 'Count') -eq 1) 'one tab';Shot '1-tab'
 Key 84 @(17,16)
 Report "BEFORE PLUS count=$(Prop 'Count') pitch=$(Prop 'Pitch') height=$(Prop 'Height')"
 Shot '2-tabs';Click 0x3000
 Report "AFTER PLUS count=$(Prop 'Count') pitch=$(Prop 'Pitch') x=$(Prop 'LastX') msg=$(Prop 'LastMessage')"
 Shot 'after-plus';Check ((Prop 'Count') -eq 3) 'plus creates tab'
 for($i=0;$i -lt 2;$i++){Key 84 @(17,16)}
 Check ((Prop 'Count') -eq 5) 'five tabs';Shot '5-tabs'
 Key 49 @(18);Check (Active 0x2000) 'first tab selected before drag';Point ((Prop 'Pitch')-20) 16;Shot 'close-hover';Point ((Prop 'Pitch')+30) 16;Shot 'hover'
 Start-Sleep -Milliseconds 900
 $tip=[Native]::Tooltip($p.Id)
 Check ($tip -ne [IntPtr]::Zero) 'native full-title tooltip host exists'
 for($wait=0;$wait -lt 40;$wait++){if([Native]::IsWindowVisible($tip)){break};Start-Sleep -Milliseconds 50}
 Report "TOOLTIP visible=$([Native]::IsWindowVisible($tip)) tools=$([Native]::SendMessage($tip,0x040d,[IntPtr]::Zero,[IntPtr]::Zero))"
 Check ([Native]::IsWindowVisible($tip)) 'title tooltip appears after initial delay'
 Shot 'tooltip'
 BeginDrag;Point (DragTarget) 16
 for($wait=0;$wait -lt 100;$wait++){if([Math]::Abs((Prop 'ActiveLeft')-32768-(DragTarget)+20-(CaptionOffset)) -lt 2){break};Start-Sleep -Milliseconds 50}
 Check ([Math]::Abs((Prop 'ActiveLeft')-32768-(DragTarget)+20-(CaptionOffset)) -lt 2) 'dragged tab follows captured pointer'
 Start-Sleep -Milliseconds 300;Shot 'drag'
 $cursor=New-Object Native+Point;$null=[Native]::GetCursorPos([ref]$cursor);$origin=New-Object Native+Point;$null=[Native]::ClientToScreen($h,[ref]$origin)
 Report "DRAG before-release capture=$(([Native]::Gui($h)).capture) owner=$h client=$($cursor.X-$origin.X),$($cursor.Y-$origin.Y) active=$(Prop 'Active') left=$(Prop 'ActiveLeft') offset=$(CaptionOffset)"
 Mouse 4 0;Start-Sleep -Seconds 1
 Report "DRAG after-release capture=$(([Native]::Gui($h)).capture) active=$(Prop 'Active') last-x=$(Prop 'LastX') message=$(Prop 'LastMessage') moving=$(Prop 'Moving')"
 Check ((Prop 'Active') -gt 1) 'drag changes active index'
 Key 49 @(18);Check (Active 0x2000) 'first tab selected before drag';BeginDrag;Point (DragTarget) 16;RawKey 27;Mouse 4 0;Start-Sleep -Seconds 1
 Check ((Prop 'Active') -eq 1) 'escape cancels drag'
 for($wait=0;$wait -lt 100;$wait++){if([Math]::Abs((Prop 'ActiveLeft')-32768-(CaptionOffset)) -lt 2 -and (Prop 'Moving') -eq 0){break};Start-Sleep -Milliseconds 50}
 Check ([Math]::Abs((Prop 'ActiveLeft')-32768-(CaptionOffset)) -lt 2 -and (Prop 'Moving') -eq 0) 'Escape restores original tab geometry'
 BeginDrag;Point (DragTarget) 16;Key 9 @(17)
 for($wait=0;$wait -lt 100;$wait++){if(([Native]::Gui($h)).capture -ne $h){break};Start-Sleep -Milliseconds 50}
 Check (([Native]::Gui($h)).capture -ne $h) 'keyboard selection cancels drag capture'
 Mouse 4 0;Start-Sleep -Milliseconds 500
 Check ((Prop 'Active') -eq 2) 'cancelled drag does not reorder another session'
 Key 49 @(18);Check (Active 0x2000) 'restore first tab before middle close'
 Point 20 16;Mouse 32 0;Mouse 64 0
 Check (WaitCount 4) 'middle closes'
 Report "BEFORE MENU count=$(Prop 'Count') ready=$(Prop 'ReadyCount') moving=$(Prop 'Moving')"
 for($settle=0;$settle -lt 200;$settle++){if((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Moving') -eq 0){break};Start-Sleep -Milliseconds 50}
 Check ((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Moving') -eq 0) 'close animation settles before context input'
 Point ((Prop 'Pitch')+20) 16;Mouse 8 0;Mouse 16 0;Start-Sleep -Milliseconds 400
 for($wait=0;$wait -lt 100;$wait++){if([Native]::FindWindow('#32768',$null) -ne [IntPtr]::Zero){break};Start-Sleep -Milliseconds 50}
 Shot 'menu'
 $gui=[Native]::Gui($h);Report "MENU flags=$($gui.flags) capture=$($gui.capture) owner=$($gui.owner) window=$h count=$(Prop 'Count') x=$(Prop 'LastX') msg=$(Prop 'LastMessage')"
 Check (($gui.flags -band 4) -ne 0 -or [Native]::FindWindow('#32768',$null) -ne [IntPtr]::Zero) 'native context menu appears'
 Check ((Prop 'Active') -eq 2) 'right click paints inactive tab selection before modal menu'
 for($i=0;$i -lt 4;$i++){RawKey 40;Start-Sleep -Milliseconds 50};RawKey 13
 for($wait=0;$wait -lt 50;$wait++){if((Prop 'Count') -eq 5){break};Start-Sleep -Milliseconds 100}
 Check ((Prop 'Count') -eq 5) 'native context menu New Tab dispatches'
 Key 87 @(17,16);Check (WaitCount 4) 'context menu test session closes'
 for($i=4;$i -lt 20;$i++){Key 84 @(17,16);Check (WaitCount ($i+1)) "new tab $($i+1)"}
 Check ((Prop 'Count') -eq 20) 'twenty tabs';Shot '20-tabs'
 # Wheel over the leading chevron, not a tab whose tooltip can expose the terminal.
 $leading=41;if([Native]::GetProp($h,'V7GlassMode').ToInt64() -ne 0){$leading=54}
 Point (11+$leading-(CaptionOffset)) 16;Start-Sleep -Seconds 2
 # Exclude popup exposure damage from the strip-only animation measurement.
 $null=[Native]::SendMessage([Native]::Tooltip($p.Id),0x041c,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 300
 $buildBefore=Builds;$terminalBefore=$script:terminalFrames;$framesBefore=Prop 'Frames';$p.Refresh();$animationCpu=$p.TotalProcessorTime.Ticks
 Mouse 0x800 120;Start-Sleep -Seconds 1
 $buildAfter=Builds;$terminalAfter=$script:terminalFrames;$framesAfter=Prop 'Frames';$p.Refresh();$animationCost=$p.TotalProcessorTime.Ticks-$animationCpu
 Check ($framesAfter -gt $framesBefore) 'wheel repaints strip'
 Check ($buildBefore -eq $buildAfter) 'strip animation does not rebuild terminal'
 Report "DAMAGE terminal-builds=$($buildAfter-$buildBefore) terminal-presents=$($terminalAfter-$terminalBefore)"
 Check ($terminalBefore -eq $terminalAfter) 'strip animation does not present terminal swap chain'
 Report "ANIMATION cpu-ms=$($animationCost/10000.0) strip-frames=$($framesAfter-$framesBefore) terminal-builds=$($buildAfter-$buildBefore) terminal-presents=$($terminalAfter-$terminalBefore)"
 Start-Sleep -Seconds 2;$p.Refresh();$cpu=$p.TotalProcessorTime.Ticks;$frames=Prop 'Frames'
 Start-Sleep -Seconds 5;$p.Refresh();$cost=$p.TotalProcessorTime.Ticks-$cpu
 Report "IDLE cpu-ms=$($cost/10000.0) strip-frames=$((Prop 'Frames')-$frames)"
 Check ((Prop 'Frames') -eq $frames) 'settled strip stops frames'
 $motion=0;$null=[Native]::SetParameters(0x1043,0,[IntPtr]$motion,0)
 $frames=Prop 'Frames';Mouse 0x800 120;Start-Sleep -Seconds 1
 Report "REDUCED-MOTION strip-frames=$((Prop 'Frames')-$frames)"
 Check (((Prop 'Frames')-$frames) -le 2) 'system reduced motion snaps'
 [IO.File]::AppendAllText("$base\config","v7-tab-animations=false`r`nbackground=#ffffff`r`nforeground=#111111`r`n")
 Key 188 @(17,16);Shot 'light'
 $motion=1;$null=[Native]::SetParameters(0x1043,0,[IntPtr]$motion,0)
 $frames=Prop 'Frames';Mouse 0x800 120;Start-Sleep -Seconds 1
 Check (((Prop 'Frames')-$frames) -le 2) 'configuration disables animation with system motion enabled'
 Report 'RESULT PASS'
} catch {Report "RESULT FAIL $_"} finally {
 $null=[Native]::SetParameters(0x1043,0,[IntPtr]$oldMotion,0)
 if($p -and !$p.HasExited){$null=[Native]::PostMessage($h,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
}
