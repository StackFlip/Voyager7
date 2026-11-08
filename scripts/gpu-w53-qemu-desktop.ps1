$ErrorActionPreference='Stop'
$base='C:\v7\w53-qemu'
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
function ReadShared($path) {
 $stream=New-Object IO.FileStream($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::ReadWrite)
 $reader=New-Object IO.StreamReader($stream)
 try{$reader.ReadToEnd()}finally{$reader.Dispose();$stream.Dispose()}
}
function TypeCommand($text) {
 [Native]::Focus($h);Start-Sleep -Milliseconds 150
 [Windows.Forms.SendKeys]::SendWait(($text.Replace('%','{%}')+'{ENTER}'))
 Start-Sleep -Seconds 1
}
function Snapshot($path,$name,$marker) {
 $previous=[DateTime]::MinValue;if(Test-Path "$path.bmp"){$previous=(Get-Item "$path.bmp").LastWriteTimeUtc}
 $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero)
 $ready=$false
 for($wait=0;$wait -lt 100;$wait++) {
  if((Test-Path "$path.bmp") -and (Get-Item "$path.bmp").LastWriteTimeUtc -gt $previous) {
   $text=[IO.File]::ReadAllText("$path.screen.txt")
   if(!$marker -or $text.Contains($marker)){$ready=$true;break}
  }
  Start-Sleep -Milliseconds 100
 }
 Check $ready "snapshot $name contains expected live output"
 foreach($ext in @('bmp','screen.txt','vt.txt','gpu.txt')){Copy-Item "$path.$ext" "$base\$name.$ext" -Force}
 Shot $name
}
function Hash($name) {
 $sha=[Security.Cryptography.SHA256]::Create();try{[BitConverter]::ToString($sha.ComputeHash([IO.File]::ReadAllBytes("$base\$name.bmp")))}finally{$sha.Dispose()}
}
$original=[Native]::GetForegroundWindow();$p=$null
try {
 Set-Content "$base\config" 'window-show-tab-bar=always'
 $p=Start-Process "$base\voyager7.exe" -ArgumentList "--class=W53QemuRecovery --shell cmd.exe --config $base\config --gpu-loss-on-diagnostic --diag-capture --diag-file $base\recovery" -RedirectStandardError "$base\hardware-stderr.txt" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 4;$p.Refresh();$h=[Native]::Root($p.Id)
 Check (!$p.HasExited -and $h -ne [IntPtr]::Zero) 'hardware launch alive'
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,80,80,900,540,0);[Native]::Focus($h)
 $startup=(ReadShared "$base\hardware-stderr.txt")
 Report $startup
 Check ($startup.Contains('path=hardware')) 'terminal starts on hardware'
 $children=@(Get-WmiObject Win32_Process -Filter "ParentProcessId=$($p.Id)" | Where-Object {$_.Name -eq 'cmd.exe'})
 Check ($children.Count -eq 1) 'real ConPTY cmd child exists'
 $sessionProcessId=$children[0].ProcessId;Report "ConPTY shell pid=$sessionProcessId"
 TypeCommand 'set V7_W53_TOKEN=W53_QEMU_TOKEN'
 TypeCommand 'echo BEFORE_%V7_W53_TOKEN%'
 Shot 'win10-before-loss'
 Snapshot "$base\recovery" 'win10-recovered' 'BEFORE_W53_QEMU_TOKEN'
 $p.Refresh();Check (!$p.HasExited) 'window survives injected device loss'
 $gpu=[IO.File]::ReadAllText("$base\recovery.gpu.txt");Report $gpu
 Check ($gpu.Contains('GetDeviceRemovedReason=00000000') -and $gpu.Contains('warp=false') -and !$gpu.Contains('warp=true')) 'injected loss recreates hardware without software fallback'
 TypeCommand 'echo AFTER_%V7_W53_TOKEN%'
 Snapshot "$base\recovery" 'win10-live-shell-after-recovery' 'AFTER_W53_QEMU_TOKEN'
 $same=@(Get-WmiObject Win32_Process -Filter "ProcessId=$sessionProcessId")
 Check ($same.Count -eq 1 -and $same[0].ParentProcessId -eq $p.Id) 'same ConPTY shell process survives recovery'
 $gpu=[IO.File]::ReadAllText("$base\recovery.gpu.txt");Report $gpu
 Check (!$gpu.Contains('warp=true') -and $gpu.Contains('attempt=2 warp=false')) 'second command and capture remain on hardware'
 $null=[Native]::PostMessage($h,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Check ($p.WaitForExit(10000)) 'recovery test window closes'
 $esc=[char]27;[IO.File]::WriteAllText("$base\selection.vt","$esc[?25l$esc[HSELECTION_DRAG_AND_DOUBLE_CLICK_W53`r`nSTATIC_SELECTION_SECOND_ROW")
 $p=Start-Process "$base\voyager7.exe" -ArgumentList "--class=W53QemuSelection --replay $base\selection.vt --config $base\config --diag-capture --diag-file $base\selection --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3;$p.Refresh();$h=[Native]::Root($p.Id)
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,80,80,900,540,0);[Native]::Focus($h)
 Check ([Native]::Notice($p.Id) -eq [IntPtr]::Zero) 'explicit WARP has no fallback notice'
 Snapshot "$base\selection" 'win10-selection-baseline' 'SELECTION_DRAG_AND_DOUBLE_CLICK_W53'
 $top=Prop 'Height';Point 70 ($top+14);Mouse 2 0;Mouse 4 0;Point 500 ($top+100);Start-Sleep -Milliseconds 700
 Snapshot "$base\selection" 'win10-plain-click' 'SELECTION_DRAG_AND_DOUBLE_CLICK_W53'
 Check ((Hash 'win10-plain-click') -eq (Hash 'win10-selection-baseline')) 'plain click leaves no selected cell'
 Point 40 ($top+14);Mouse 2 0;Start-Sleep -Milliseconds 100;Point 205 ($top+14);Start-Sleep -Milliseconds 100;Mouse 4 0;Point 500 ($top+100);Start-Sleep -Milliseconds 700
 Snapshot "$base\selection" 'win10-drag-selection' 'SELECTION_DRAG_AND_DOUBLE_CLICK_W53'
 Check ((Hash 'win10-drag-selection') -ne (Hash 'win10-selection-baseline')) 'drag still selects'
 Key 27 @();Start-Sleep -Milliseconds 700
 Point 70 ($top+14);Mouse 2 0;Mouse 4 0;Mouse 2 0;Mouse 4 0;Point 500 ($top+100);Start-Sleep -Milliseconds 700
 Snapshot "$base\selection" 'win10-double-click-selection' 'SELECTION_DRAG_AND_DOUBLE_CLICK_W53'
 Check ((Hash 'win10-double-click-selection') -ne (Hash 'win10-selection-baseline')) 'double click still selects'
 Check ((Hash 'win10-double-click-selection') -ne (Hash 'win10-drag-selection')) 'double click selects a word rather than the prior drag range'
 Key 27 @()
 Snapshot "$base\selection" 'win10-selection-cleared' 'SELECTION_DRAG_AND_DOUBLE_CLICK_W53'
 Check ((Hash 'win10-selection-cleared') -eq (Hash 'win10-selection-baseline')) 'Escape clears selection back to original frame'
 Report 'RESULT PASS'
} catch { Report "RESULT FAIL $_";throw } finally {
 if($p -and !$p.HasExited){$null=[Native]::PostMessage($h,0x10,[IntPtr]::Zero,[IntPtr]::Zero);if(!$p.WaitForExit(5000)){Stop-Process -Id $p.Id}}
 if($original -ne [IntPtr]::Zero){[Native]::Focus($original)}
}
