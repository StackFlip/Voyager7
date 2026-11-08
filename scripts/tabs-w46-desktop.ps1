$ErrorActionPreference='Stop'
$base='C:\v7\tabs-w46'
$report="$base\acceptance.txt"
Set-Content $report 'Tabs Part 1'
function Report($text) {
 for($retry=0;$retry -lt 50;$retry++){try{Add-Content $report $text;return}catch{Start-Sleep -Milliseconds 20}}
 throw 'report remains locked'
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

 [DllImport("user32.dll",EntryPoint="MapVirtualKeyW")] public static extern uint MapVirtualKey(uint key,uint kind);
 public static void InjectKey(byte key,bool release) {
  uint scan=MapVirtualKey(key,4);
  bool extended=scan>255 || (key>=33 && key<=40) || key==45 || key==46 || key==91 || key==92 || key==163 || key==165;
  keybd_event(key,(byte)scan,(extended?1u:0u)|(release?2u:0u),UIntPtr.Zero);
 }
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

function Shot($name) {
 $null=[Native]::SetWindowPos($h,[IntPtr](-1),60,60,0,0,65);[Native]::Focus($h);Start-Sleep -Milliseconds 300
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
 if($newTab){for($wait=0;$wait -lt 100;$wait++){if((Prop 'Count') -eq [Math]::Min(64,$before+1)){break};Start-Sleep -Milliseconds 50}}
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
function Active($id) { for($wait=0;$wait -lt 50;$wait++){if((Prop 'Active') -eq (($id-0x2000)/2+1)){return $true};Start-Sleep -Milliseconds 100};return $false }
function Button($id) {
 if((Prop 'Height') -eq 0) { return [IntPtr]::Zero }
 if($id -eq 0x3000 -or (($id-0x2000)/2) -lt (Prop 'Count')) {return $h};return [IntPtr]::Zero
}
function Click($id) {
 # A narrow caption host can scroll the trailing close target out of view.
 if((CaptionOffset) -gt 0 -and $id -ne 0x3000 -and ($id%2) -eq 1) {
  $index=[int][Math]::Floor(($id-0x2000)/2);Key (49+$index) @(18)
 }
 for($settle=0;$settle -lt 100;$settle++){if((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Moving') -eq 0){break};Start-Sleep -Milliseconds 50}
 $expected=Prop 'Count';if($id -eq 0x3000){$expected++}elseif(($id%2) -eq 1){$expected--}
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
 }else{$point.X += CaptionOffset};$null=[Native]::ClientToScreen($h,[ref]$point);$null=[Native]::SetCursorPos($point.X,$point.Y);Start-Sleep -Milliseconds 100
 [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 50;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500
 for($wait=0;$wait -lt 50;$wait++){if((Prop 'Count') -eq $expected){break};Start-Sleep -Milliseconds 100}
}
function Text($w) { $b=New-Object Text.StringBuilder 1024;$null=[Native]::GetWindowText($w,$b,1024);$b.ToString() }
function Content {
 $list=[Native]::GetDlgItem($inspector,101);$count=[Native]::SendMessage($list,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32();$rows=@()
 for ($i=0;$i -lt $count;$i++) { $n=[Native]::SendMessage($list,0x018a,[IntPtr]$i,[IntPtr]::Zero).ToInt32();$s=New-Object Text.StringBuilder ($n+1);$null=[Native]::ReadText($list,0x0189,[IntPtr]$i,$s);$rows+=$s.ToString() }
 return ($rows -join "`n")
}
function Capture { $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2;[IO.File]::ReadAllText("$base\diag.screen.txt") }
$p=$null
try {
 [IO.File]::WriteAllText("$base\config","keybind = ctrl+l=clear_screen`r`nkeybind = ctrl+r=reset`r`n")
 [IO.File]::WriteAllText("$base\idle-config", "")
 $esc=[char]27
 # Delayed output starts after switching away; title is an OSC 2 sequence.
 [IO.File]::WriteAllText("$base\loop.cmd", "@echo off`r`necho $esc]2;FIRST$([char]7)`r`nping -n 8 127.0.0.1 >nul`r`nfor /l %%i in (1,1,2000) do @echo TABSEQ%%i`r`necho COMPLETE`r`n")
 $p=Start-Process "$base\voyager7.exe" -ArgumentList '--shell "cmd.exe /k C:\v7\tabs-w46\loop.cmd" --config C:\v7\tabs-w46\config --diag-file C:\v7\tabs-w46\diag --diag-capture --diag-vt C:\v7\tabs-w46\osc.vt --warp' -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3;$p.Refresh();$h=[Native]::Root($p.Id);for($rootWait=0;$rootWait -lt 50 -and $h -eq [IntPtr]::Zero;$rootWait++){Start-Sleep -Milliseconds 100;$h=[Native]::Root($p.Id)}
 Check ($h -ne [IntPtr]::Zero) 'window opens';Check (((Button 0x3000) -eq [IntPtr]::Zero) -eq ([Native]::GetProp($h,'V7Caption').ToInt64() -eq 0 -and [Native]::GetProp($h,'V7GlassMode').ToInt64() -ne 1)) 'auto visibility matches frame host (W57: one tab hides the Win7 Basic/Classic strip)'
 $p.Refresh();Report "LOAD-MEMORY1 private=$($p.PrivateMemorySize64) working=$($p.WorkingSet64)"
 Shot '1-tab'
 Key 84 @(17,16);Check ((Button 0x3000) -ne [IntPtr]::Zero) 'ctrl shift t shows strip'
 Click 0x3000;Key 84 @(17,16);Click 0x3000
 Report "FIVE-TABS count=$(Prop 'Count') ready=$(Prop 'ReadyCount') moving=$(Prop 'Moving')"
 Check ((Button 0x2008) -ne [IntPtr]::Zero) 'five tabs via keys and plus'
 Start-Sleep -Seconds 10;$p.Refresh();Report "LOAD-MEMORY5 private=$($p.PrivateMemorySize64) working=$($p.WorkingSet64)"
 Shot '5-tabs'
 Key 49 @(18);Check (Active 0x2000) 'alt 1 selects first'
 $live=[int](Get-WmiObject Win32_OperatingSystem).BuildNumber -ge 17763
 if($live) {
  [IO.File]::WriteAllText("$base\osc.vt", "$esc]2;OSCTITLE$([char]7)")
  $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
  Check ((Text $h) -eq 'OSCTITLE') ("OSC 2 title follows active tab: " + (Text $h))
  for($wait=0;$wait -lt 30;$wait++){ $screen=Capture;if($screen.Contains('COMPLETE')){break} };Check ($screen.Contains('COMPLETE')) 'background output completes'
  $dump=[IO.File]::ReadAllText("$base\diag.vt.txt")
  # Decode each canonical row cell to recover history in its recorded order.
  $lines=@();foreach($line in ($dump -split "`n")) {if($line.StartsWith('row ')) {$parts=[regex]::Matches($line,'\[([^\]]*)\]:[0-9]+');$text='';foreach($part in $parts){$text+=$part.Groups[1].Value};$lines+=,$text.Trim()}}
  $numbers=@($lines | Where-Object {$_ -match '^TABSEQ[0-9]+$'} | ForEach-Object {[int]$_.Substring(6)})
  # Dump emits visible screen followed by scrollback; validate contiguous sequences in each region.
  Check ($numbers.Count -eq 2000) 'all 2000 background lines retained'
  $sorted=@($numbers | Sort-Object);$complete=$true;for($i=0;$i -lt 2000;$i++){if($sorted[$i] -ne $i+1){$complete=$false}}
  Check $complete 'background sequence has no missing or duplicate lines'
  $ordered=$true;for($i=1;$i -lt $numbers.Count;$i++){if($numbers[$i] -ne $numbers[$i-1]+1 -and !($numbers[$i-1] -eq 2000 -and $numbers[$i] -eq 1)){$ordered=$false}}
  Check $ordered 'background sequence remains ordered across viewport and scrollback'

 } else {Check ((Capture).Contains('ConPTY unavailable')) 'Win7 tabs retain unavailable backend surface'}
 Key 76 @(17);Check (!(Capture).Contains('COMPLETE')) 'clear_screen binding'
 Key 82 @(17);Check ((Capture).Trim().Length -eq 0) 'reset binding clears visible terminal'
 # Revisit an unchanged tab: its cached Inspector text must replace the other tab's view.
 [IO.File]::WriteAllText("$base\osc.vt", "$esc]2;TAB_A$([char]7)")
 $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero)
 Key 73 @(17,16);Start-Sleep -Seconds 1;$inspector=[Native]::Settings($p.Id)
 Check ((Content).Contains("Title`tTAB_A")) 'Inspector shows tab A'
 Key 50 @(18);Check (Active 0x2002) 'activate second for Inspector'
 [IO.File]::WriteAllText("$base\osc.vt", "$esc]2;TAB_B$([char]7)")
 $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1
 Check ((Content).Contains("Title`tTAB_B")) 'Inspector follows tab B'
 Key 49 @(18);Check (Active 0x2000) 'return to first for Inspector';Start-Sleep -Seconds 1
 Check ((Content).Contains("Title`tTAB_A")) 'Inspector restores unchanged tab A'
 Key 73 @(17,16)
 Key 9 @(17);Check (Active 0x2002) 'ctrl tab next'
 Key 9 @(17,16);Check (Active 0x2000) 'ctrl shift tab previous'
 Click 0x2006;Check (Active 0x2006) 'click activates fourth'
 Key 34 @(17,16);Check (Active 0x2008) 'move tab forward'
 Key 33 @(17,16);Check (Active 0x2006) 'move tab backward'
 Key 57 @(18);Check (Active 0x2008) 'alt 9 last tab'
 Key 34 @(17,16);Check (Active 0x2000) 'move wraps last to first'
 Key 33 @(17,16);Check (Active 0x2008) 'move wraps first to last'
 [IO.File]::AppendAllText("$base\config","font-size = 16`r`n")
 $before=(Capture);$gridBefore=([IO.File]::ReadAllText("$base\diag.vt.txt") -split "`n")[1]
 Key 188 @(17,16);$size1=(Capture);$grid1=([IO.File]::ReadAllText("$base\diag.vt.txt") -split "`n")[1]
 Key 49 @(18);$size2=(Capture);$grid2=([IO.File]::ReadAllText("$base\diag.vt.txt") -split "`n")[1]
 Check ($grid1 -eq $grid2 -and $grid1 -ne $gridBefore) 'font reload changes all tab grids equally'
 Click 0x2009;Check ((Button 0x2008) -eq [IntPtr]::Zero) 'close button'
 $point=New-Object Native+Point; $point.X=2*(Prop 'Pitch')+6;if((CaptionOffset) -gt 0){$point.X=[Native]::GetProp($h,"V7CACL").ToInt32()-1+6};$point.Y=16;$null=[Native]::ClientToScreen($h,[ref]$point)
 $null=[Native]::SetCursorPos($point.X,$point.Y);[Native]::mouse_event(32,0,0,0,[UIntPtr]::Zero);[Native]::mouse_event(64,0,0,0,[UIntPtr]::Zero);Start-Sleep -Seconds 1
 Check ((Button 0x2006) -eq [IntPtr]::Zero) 'middle close'
 Key 87 @(17,16);Key 87 @(17,16);Check (((Button 0x3000) -eq [IntPtr]::Zero) -eq ([Native]::GetProp($h,'V7Caption').ToInt64() -eq 0 -and [Native]::GetProp($h,'V7GlassMode').ToInt64() -ne 1)) 'auto visibility after close matches frame host'
 [IO.File]::AppendAllText("$base\config","window-show-tab-bar = always`r`n");Key 188 @(17,16)
 Check ((Button 0x3000) -ne [IntPtr]::Zero) 'always shows one tab'
 [IO.File]::AppendAllText("$base\config","window-show-tab-bar = never`r`n");Key 188 @(17,16)
 Check (((Button 0x3000) -eq [IntPtr]::Zero) -eq ([Native]::GetProp($h,'V7Caption').ToInt64() -eq 0)) 'never visibility matches frame host'
 Key 87 @(17,16);Check ($p.WaitForExit(10000)) 'last tab closes window'
 # Fresh idle shells separate base overhead from the output-loop scrollback load.
 $p=Start-Process "$base\voyager7.exe" -ArgumentList '--shell cmd.exe --config C:\v7\tabs-w46\idle-config --warp' -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 4;$p.Refresh();$h=[Native]::Root($p.Id);for($rootWait=0;$rootWait -lt 50 -and $h -eq [IntPtr]::Zero;$rootWait++){Start-Sleep -Milliseconds 100;$h=[Native]::Root($p.Id)}
 $p.Refresh();Report "IDLE1 private=$($p.PrivateMemorySize64) working=$($p.WorkingSet64)"
 for($i=0;$i -lt 4;$i++){Key 84 @(17,16)};Start-Sleep -Seconds 5
 $p.Refresh();Report "IDLE5 private=$($p.PrivateMemorySize64) working=$($p.WorkingSet64)"
 for($i=0;$i -lt 5;$i++){Key 87 @(17,16)};Check ($p.WaitForExit(10000)) 'idle memory session cleanup'
 Report 'RESULT PASS'
} catch {Report "RESULT FAIL $_"} finally {if($p -and !$p.HasExited){$null=[Native]::PostMessage($h,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}}
