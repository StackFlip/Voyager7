$ErrorActionPreference='Stop'
$base='C:\v7\tabs-w47'
$report="$base\acceptance.txt"
Set-Content $report 'Tabs Part 2'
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
 [DllImport("user32.dll",EntryPoint="MapVirtualKeyW")] public static extern uint MapVirtualKey(uint key,uint kind);
 public static void InjectKey(byte key,bool release) {
  uint scan=MapVirtualKey(key,4);
  bool extended=scan>255 || (key>=33 && key<=40) || key==45 || key==46 || key==91 || key==92 || key==163 || key==165;
  keybd_event(key,(byte)scan,(extended?1u:0u)|(release?2u:0u),UIntPtr.Zero);
 }

 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h,string name);
 public static IntPtr[] Windows(int process) { return Tools(process,"Voyager7Window"); }
 public static IntPtr[] Tools(int process,string kind) {
  System.Collections.Generic.List<IntPtr> found=new System.Collections.Generic.List<IntPtr>();IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++){after=FindWindowEx(IntPtr.Zero,after,kind,null);if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)found.Add(after);}return found.ToArray();
 }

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
 [Native]::Focus($h);Start-Sleep -Milliseconds 300
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size);$b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
}
function Key($vk,$mods) {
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
}
function Prop($name) { [Native]::GetProp($h,"V7Tab$name").ToInt64() }
function Active($id) { for($wait=0;$wait -lt 50;$wait++){if((Prop 'Active') -eq (($id-0x2000)/2+1)){return $true};Start-Sleep -Milliseconds 100};return $false }
function Button($id) {
 if((Prop 'Height') -eq 0) { return [IntPtr]::Zero }
 if($id -eq 0x3000 -or (($id-0x2000)/2) -lt (Prop 'Count')) {return $h};return [IntPtr]::Zero
}
function Click($id) {
 for($settle=0;$settle -lt 100;$settle++){if((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Moving') -eq 0){break};Start-Sleep -Milliseconds 50}
 $expected=Prop 'Count';if($id -eq 0x3000){$expected++}elseif(($id%2) -eq 1){$expected--}
 $point=New-Object Native+Point;$point.Y=16;$pitch=Prop 'Pitch'
 if($id -eq 0x3000){$point.X=(Prop 'Count')*$pitch+14}
 elseif(($id%2) -eq 1){$point.X=([int](($id-0x2001)/2)+1)*$pitch-19}
 else{$point.X=[int](($id-0x2000)/2)*$pitch+10}
 $null=[Native]::ClientToScreen($h,[ref]$point);$null=[Native]::SetCursorPos($point.X,$point.Y)
 [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500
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

$p=$null;$other=$null
try {
 [IO.File]::WriteAllText("$base\config", "")
 [IO.File]::Delete("$base\cwd.txt");[IO.File]::Delete("$base\exec.txt")
 $p=Start-Process "$base\voyager7.exe" -ArgumentList "--shell cmd.exe --class=W47A --config $base\config --diag-file $base\diag --warp" -PassThru
 Start-Sleep -Seconds 5
 $h=([Native]::Windows($p.Id))[0]
 Check (([Native]::Windows($p.Id)).Length -eq 1) 'initial window'
 $p.Refresh();Report "MEMORY 1 window private=$($p.PrivateMemorySize64) working=$($p.WorkingSet64)"
 Key 78 @(17,16);Start-Sleep -Seconds 2
 $wins=[Native]::Windows($p.Id);Check ($wins.Length -eq 2) 'Ctrl Shift N same PID'
 $p.Refresh();Report "MEMORY 2 windows private=$($p.PrivateMemorySize64) working=$($p.WorkingSet64)"
 $h=$wins[0];Key 84 @(17,16)
 Check ((Prop 'Count') -eq 2) 'new tab in second window'
 $h=$wins[1];Check ((Prop 'Count') -eq 1) 'first window tabs independent'
 $h=$wins[0];Key 73 @(17,16)
 for($wait=0;$wait -lt 100;$wait++){if(([Native]::Tools($p.Id,'Voyager7Inspector')).Length -eq 1){break};Start-Sleep -Milliseconds 50}
 Check (([Native]::Tools($p.Id,'Voyager7Inspector')).Length -eq 1) 'first Inspector appears before changing focus'
 $h=$wins[1];Key 73 @(17,16)
 for($wait=0;$wait -lt 100;$wait++){if(([Native]::Tools($p.Id,'Voyager7Inspector')).Length -eq 2){break};Start-Sleep -Milliseconds 50}
 Check (([Native]::Tools($p.Id,'Voyager7Inspector')).Length -eq 2) 'Inspector per window'
 $h=$wins[0];Key 188 @(17);$h=$wins[1];Key 188 @(17)
 Check (([Native]::Tools($p.Id,'Voyager7Settings')).Length -eq 1) 'Settings one per process'
 foreach($tool in [Native]::Tools($p.Id,'Voyager7Settings')){$null=[Native]::PostMessage($tool,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
 foreach($tool in [Native]::Tools($p.Id,'Voyager7Inspector')){$null=[Native]::PostMessage($tool,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
 $null=[Native]::SetWindowPos($wins[0],[IntPtr]::Zero,30,60,700,500,64)
 $null=[Native]::SetWindowPos($wins[1],[IntPtr]::Zero,760,60,700,500,64)
 Shot 'two-windows'
 $null=[Native]::PostMessage($wins[0],0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 Check (!$p.HasExited -and ([Native]::Windows($p.Id)).Length -eq 1) 'close one preserves process'
 $h=([Native]::Windows($p.Id))[0]
 & "$base\voyager7.com" +new-window --class=W47A --title=IPCWINDOW --working-directory=C:\v7 "--command=cmd.exe /k cd > C:\v7\tabs-w47\cwd.txt"
 Check ($LASTEXITCODE -eq 0) 'PowerShell COM new window exit'
 Start-Sleep -Seconds 2
 Check (([Native]::Windows($p.Id)).Length -eq 2) 'IPC window same PID'
 if([Environment]::OSVersion.Version -ge [Version]'10.0') { Check (([IO.File]::ReadAllText("$base\cwd.txt")).Trim() -eq 'C:\v7') 'working directory honored' }
 & cmd.exe /d /c "$base\voyager7.com +new-tab --class=W47A --title=IPCTAB --working-directory=C:\v7"
 Check ($LASTEXITCODE -eq 0) 'cmd COM new tab exit'
 Start-Sleep -Seconds 2
 $wins=[Native]::Windows($p.Id);Check ($wins.Length -eq 2) 'IPC tab keeps window count'
 & "$base\voyager7.com" +new-tab --class=W47A --title=PSTAB
 Check ($LASTEXITCODE -eq 0) 'PowerShell COM new tab'
 if([Environment]::OSVersion.Version -ge [Version]'10.0') {
  & "$base\voyager7.com" +new-tab --class=W47A -e cmd.exe /k "echo EXECUTED > C:\v7\tabs-w47\exec.txt"
  Check ($LASTEXITCODE -eq 0) '-e accepted'
  Start-Sleep -Seconds 2
  Check (([IO.File]::ReadAllText("$base\exec.txt")).Trim() -eq 'EXECUTED') '-e executed'
 }
 & cmd.exe /d /c "$base\voyager7.com +new-window --class=W47A --title=CMDWINDOW"
 Check ($LASTEXITCODE -eq 0) 'cmd COM new window'
 Start-Sleep -Seconds 2
 Check (([Native]::Windows($p.Id)).Length -eq 3) 'cmd new window same PID'
 $hex=([BitConverter]::ToString([Text.Encoding]::UTF8.GetBytes('W47A'))).Replace('-','').ToLower()
 $pipeFull=[IO.Directory]::GetFiles('\\.\pipe\') | Where-Object { $_.Contains('Voyager7-v1-') -and $_.EndsWith("-$hex") } | Select-Object -First 1
 Check ($null -ne $pipeFull) 'registered local pipe found'
 $pipeShort=$pipeFull.Substring(9)
 $badMessages=@();$badMessages+=('V7IPC9'+[char]0+'+new-tab'+[char]0);$badMessages+=('x'*16385)
 $pipe=New-Object IO.Pipes.NamedPipeClientStream '.',$pipeShort,([IO.Pipes.PipeDirection]::InOut)
 $pipe.Connect(3000);$bytes=[Text.Encoding]::UTF8.GetBytes('V7IPC1'+[char]0+'+new-tab'+[char]0+'--title=SLOW_ACK'+[char]0);$pipe.Write($bytes,0,$bytes.Length);$pipe.Flush()
 for($i=0;$i -lt 200;$i++){$null=[Native]::PostMessage($h,0x8005,[IntPtr]::Zero,[IntPtr]::Zero)}
 Start-Sleep -Milliseconds 500
 Check ($pipe.ReadByte() -eq 1) 'IPC acknowledgement survives a busy message queue';$pipe.Dispose();Start-Sleep -Milliseconds 200
 foreach($bad in $badMessages) {
  $pipe=New-Object IO.Pipes.NamedPipeClientStream '.',$pipeShort,([IO.Pipes.PipeDirection]::InOut)
  $pipe.Connect(3000);$bytes=[Text.Encoding]::UTF8.GetBytes($bad);$pipe.Write($bytes,0,$bytes.Length);$pipe.Flush()
  Check ($pipe.ReadByte() -eq 0) 'malformed or oversized IPC rejected';$pipe.Dispose();Start-Sleep -Milliseconds 200
 }
 $wins=[Native]::Windows($p.Id)
 $h=$wins[0];Key 81 @(17,16);Start-Sleep -Seconds 2
 Check $p.HasExited 'quit closes all windows'
 $p=Start-Process "$base\voyager7.exe" -ArgumentList "--shell cmd.exe --class=W47A --config $base\config --warp" -PassThru
 $other=Start-Process "$base\voyager7.exe" -ArgumentList "--shell cmd.exe --class=W47B --config $base\config --warp" -PassThru
 Start-Sleep -Seconds 5
 & "$base\voyager7.com" +new-window --class=W47B --title=CLASS_B
 Check ($LASTEXITCODE -eq 0) 'class B request'
 Start-Sleep -Seconds 2
 Check (([Native]::Windows($p.Id)).Length -eq 1 -and ([Native]::Windows($other.Id)).Length -eq 2) 'class routing'
 $h=([Native]::Windows($other.Id))[0];Key 81 @(17,16);Start-Sleep -Seconds 2
 Check $other.HasExited 'class B quit'
 $h=([Native]::Windows($p.Id))[0];$null=[Native]::PostMessage($h,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 Check $p.HasExited 'last close exits'
 & "$base\voyager7.com" +new-tab --class=W47C --title=ACTIVATED
 Check ($LASTEXITCODE -eq 0) 'new tab starts missing instance'
 Start-Sleep -Seconds 5
 $activated=Get-Process voyager7 | Where-Object {$_.Path -eq "$base\voyager7.exe"}
 Check ($null -ne $activated) 'activation process exists'
 foreach($a in $activated){$h=([Native]::Windows($a.Id))[0];Key 81 @(17,16)}
 & "$base\voyager7.com" +new-window --class=W47D --title=ACTIVATED_WINDOW
 Check ($LASTEXITCODE -eq 0) 'new window starts missing instance'
 Start-Sleep -Seconds 4
 $activated=Get-Process voyager7 | Where-Object {$_.Path -eq "$base\voyager7.exe"}
 Check ($null -ne $activated) 'new window activation process exists'
 foreach($a in $activated){$h=([Native]::Windows($a.Id))[0];Key 81 @(17,16)}
 $keep=Start-Process "$base\voyager7.exe" -ArgumentList "--class=W47KEEP --quit-after-last-window-closed=false --config $base\config --warp" -PassThru
 Start-Sleep -Seconds 4
 $h=([Native]::Windows($keep.Id))[0];$null=[Native]::PostMessage($h,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 Check (!$keep.HasExited -and ([Native]::Windows($keep.Id)).Length -eq 0) 'quit-after-last-window-closed=false'
 & "$base\voyager7.com" +new-window --class=W47KEEP
 Check ($LASTEXITCODE -eq 0) 'reopen zero-window instance'
 Start-Sleep -Seconds 3
 $h=([Native]::Windows($keep.Id))[0];Key 81 @(17,16);Start-Sleep -Seconds 2
 Check $keep.HasExited 'explicit quit overrides keep-alive'
 Report 'RESULT PASS'
} catch {Report "RESULT FAIL $_"} finally {
 foreach($proc in (@($p,$other,$keep)+@($activated))) {if($proc -and !$proc.HasExited){foreach($h in [Native]::Windows($proc.Id)){$null=[Native]::PostMessage($h,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}}}
}
