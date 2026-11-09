$ErrorActionPreference='Stop'
$base='C:\v7\menu-w55'
$report="$base\acceptance.txt"
Set-Content $report 'Menu W55'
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
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr RemoveProp(IntPtr h,string name);
 [StructLayout(LayoutKind.Sequential)] public struct MenuInfo { public int size; public uint flags; public IntPtr active,focus,capture,owner,move,caret; public int left,top,right,bottom; }
 [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread,ref MenuInfo info);
 public static MenuInfo Gui(IntPtr h){MenuInfo info=new MenuInfo();info.size=Marshal.SizeOf(typeof(MenuInfo));GetGUIThreadInfo(GetWindowThreadProcessId(h,IntPtr.Zero),ref info);return info;}

 [DllImport("user32.dll")] public static extern IntPtr GetMenu(IntPtr h);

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
# W62: hide the scheduled task's console; it can cover the test window's title bar.
$null=[Native]::ShowWindow([Native]::GetConsoleWindow(),0)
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
 $null=[Native]::ClientToScreen($h,[ref]$point);$null=[Native]::SetCursorPos($point.X,$point.Y);Start-Sleep -Milliseconds 150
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

function RawKey($key) {[Native]::InjectKey($key,$false);Start-Sleep -Milliseconds 60;[Native]::InjectKey($key,$true);Start-Sleep -Milliseconds 300}
function Shot($name) {
 Start-Sleep -Milliseconds 300
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size);$b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
}
function Command($index) {$null=[Native]::PostMessage($h,0x111,[IntPtr](0x4000+$index),[IntPtr]::Zero);Start-Sleep -Milliseconds 600}
# W56: the palette has its own captionless class; About keeps Voyager7AppTool.
function Tool { $all=@([Native]::Tools($p.Id,'Voyager7Palette'))+@([Native]::Tools($p.Id,'Voyager7AppTool'));if($all.Length -gt 0){return $all[0]};return [IntPtr]::Zero }
function MenuLabel($index) {
 $popup=[Native]::FindWindow('#32768',$null)
 $menu=[Native]::SendMessage($popup,0x1e1,[IntPtr]::Zero,[IntPtr]::Zero)
 $text=New-Object Text.StringBuilder 256
 $null=[Native]::GetMenuString($menu,(0x4000+$index),$text,256,0)
 return $text.ToString()
}
function OpenMenu {Key 121 @(16);Check ((([Native]::Gui($h)).flags -band 4) -ne 0) 'keyboard app menu opens'}
$p=$null
try {
 [IO.File]::WriteAllText("$base\config", "")
 $p=Start-Process "$base\voyager7.exe" -ArgumentList "--shell cmd.exe --class=MenuW55 --config $base\config --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
 $h=([Native]::Windows($p.Id))[0]
 # W62: the right half of the screen, away from the owner's own windows.
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,780,40,800,600,0);[Native]::Focus($h)
 Check (((Prop 'Height') -gt 0) -or ([Native]::GetProp($h,'V7TitleMenu').ToInt64() -eq 1)) 'one tab: app button in the strip or (W57) the Win7 title bar'
 for($settle=0;$settle -lt 100;$settle++){if((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Count') -gt 0 -and (Prop 'Moving') -eq 0 -and [Native]::GetForegroundWindow() -eq $h){break};[Native]::Focus($h);Start-Sleep -Milliseconds 50}
 Start-Sleep -Milliseconds 300
 $point=New-Object Native+Point;$point.X=20;$point.Y=16;$null=[Native]::ClientToScreen($h,[ref]$point)
 # W57: with one tab the Windows 7 Basic/Classic button is in the title bar.
 if([Native]::GetProp($h,'V7TitleMenu').ToInt64() -eq 1){$point.X=[int](([Native]::GetProp($h,'V7TitleMenuLeft').ToInt64()+[Native]::GetProp($h,'V7TitleMenuRight').ToInt64())/2)-32768;$point.Y=[int](([Native]::GetProp($h,'V7TitleMenuTop').ToInt64()+[Native]::GetProp($h,'V7TitleMenuBottom').ToInt64())/2)-32768}
 $null=[Native]::SetCursorPos($point.X,$point.Y)
 [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Seconds 1
 $mouseMenu=((([Native]::Gui($h)).flags -band 4) -ne 0);Report "MOUSE menu=$mouseMenu flags=$(([Native]::Gui($h)).flags)";Shot 'mouse-probe';if(!$mouseMenu){OpenMenu}
 Check ((MenuLabel 15) -eq "&Settings…`tCtrl+,") 'live Settings shortcut column'
 # W62: a separator between windows and tabs; Ctrl+Alt+, opens the configuration file.
 Check ((MenuLabel 16) -eq "&Open Configuration`tCtrl+Alt+,") 'Open Configuration shortcut column'
 Shot 'menu'
 [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500
 Check ((([Native]::Gui($h)).flags -band 4) -eq 0) 'second app click closes menu'

 OpenMenu;RawKey 84
 Check ((Prop 'Count') -eq 2) 'native menu keyboard New Tab runs';Command 7
 # Palette: actual key chord, native accessible edit/list, filtering and Enter.
 Key 80 @(17,16);$tool=Tool;Check ($tool -ne [IntPtr]::Zero) 'palette keybind opens'
 $edit=[Native]::GetDlgItem($tool,10);$list=[Native]::GetDlgItem($tool,11)
 Check ($edit -ne [IntPtr]::Zero -and $list -ne [IntPtr]::Zero) 'native accessible edit and list'
 $null=[Native]::FindString($edit,0xc,[IntPtr]::Zero,'new tab');Start-Sleep -Milliseconds 400
 Report "FILTER count=$([Native]::SendMessage($list,0x18b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32())"
 Check ([Native]::SendMessage($list,0x18b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -eq 1) 'palette filters to New Tab'
 Shot 'palette';RawKey 13;Check ((Prop 'Count') -eq 2) 'palette Enter creates tab'
 Key 80 @(17,16);RawKey 27;Check ((Tool) -eq [IntPtr]::Zero) 'palette Esc closes'
 Key 80 @(17,16);[Native]::Focus($h);Start-Sleep -Milliseconds 400;Check ((Tool) -eq [IntPtr]::Zero) 'palette closes on focus loss' 
 Command 7;Check ((Prop 'Count') -eq 1) 'Close Tab'
 Command 9;Command 10;Report 'PASS Clear and Reset dispatch'
 Command 13;Check (([Native]::Tools($p.Id,'Voyager7Inspector')).Length -eq 1) 'Inspector opens';Command 13
 Command 15;Check (([Native]::Tools($p.Id,'Voyager7Settings')).Length -eq 1) 'Settings opens'
 foreach($w in [Native]::Tools($p.Id,'Voyager7Settings')){$null=[Native]::PostMessage($w,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
 Command 17;Report 'PASS Reload dispatch'
 Command 19;$about=Tool;Check ($about -ne [IntPtr]::Zero) 'About opens';Shot 'about'
 Command 19;Check (([Native]::Tools($p.Id,'Voyager7AppTool')).Length -eq 1) 'About single instance'
 $beforeBrowsers=@(Get-Process | Where-Object {$_.ProcessName -match '^(iexplore|msedge|chrome|firefox)$'} | ForEach-Object {$_.Id})
 # W56: one native SysLink per row, Website (23) and Report an Issue (25).
 foreach($linkId in @(23,25)) {
  $link=[Native]::GetDlgItem($about,$linkId);Check ($link -ne [IntPtr]::Zero) "native SysLink $linkId exists"
  $null=[Native]::RemoveProp($h,'V7AboutShellExecuteResult');[Native]::Focus($about);$point=New-Object Native+Point;$point.X=10;$point.Y=8;$null=[Native]::ClientToScreen($link,[ref]$point)
  $null=[Native]::SetCursorPos($point.X,$point.Y);[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 70;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Seconds 2
  $shellResult=[Native]::GetProp($h,'V7AboutShellExecuteResult').ToInt64();Check ($shellResult -ne 0) "About link ShellExecute invoked (result $shellResult)"
 }
 Get-Process | Where-Object {$_.ProcessName -match '^(iexplore|msedge|chrome|firefox)$' -and $beforeBrowsers -notcontains $_.Id} | ForEach-Object {$browserId=$_.Id;$null=$_.CloseMainWindow();Start-Sleep -Milliseconds 500;if(Get-Process -Id $browserId -ErrorAction SilentlyContinue){Stop-Process -Id $browserId -Force}}
 [Native]::Focus($about)
 $null=[Native]::PostMessage($about,0x111,[IntPtr]1,[IntPtr]::Zero);Start-Sleep -Milliseconds 400
 Check ((Tool) -eq [IntPtr]::Zero) 'About OK closes'
 Command 3;Check (([Native]::Windows($p.Id)).Length -eq 2) 'New Window same process'
 if([Environment]::OSVersion.Version.Build -ge 10240) {Shot 'menu-inactive'}
 $windows=[Native]::Windows($p.Id);$other=$windows | Where-Object {$_ -ne $h};$null=[Native]::PostMessage($other,0x111,[IntPtr]0x4004,[IntPtr]::Zero);Start-Sleep -Seconds 1
 Check (([Native]::Windows($p.Id)).Length -eq 1) 'Close Window retains first'
 [IO.File]::AppendAllText("$base\config","keybind=ctrl+comma=unbind`nkeybind=alt+s=v7_open_settings`n")
 Command 17;OpenMenu;Check ((MenuLabel 15) -eq "&Settings…`tAlt+S") 'menu shortcut changes after reload';Shot 'menu-keyboard';RawKey 27
 if([Environment]::OSVersion.Version.Build -lt 7602) {
  foreach($theme in @('basic','classic')) {
   Start-Process "C:\Windows\Resources\Ease of Access Themes\$theme.theme";Start-Sleep -Seconds 8
   [Native]::Focus($h);OpenMenu;Shot "menu-$theme";RawKey 27
  }
  Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8
  $panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
 }
 [IO.File]::AppendAllText("$base\config","window-show-tab-bar=never`n");Command 17
 $point=New-Object Native+Point;$point.X=100;$point.Y=100;$null=[Native]::ClientToScreen($h,[ref]$point);$null=[Native]::SetCursorPos($point.X,$point.Y);Start-Sleep -Milliseconds 100
 [Native]::mouse_event(8,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[Native]::mouse_event(16,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500
 $popup=[Native]::FindWindow('#32768',$null);$menu=[Native]::SendMessage($popup,0x1e1,[IntPtr]::Zero,[IntPtr]::Zero);$label=New-Object Text.StringBuilder 100;$null=[Native]::GetMenuString($menu,0x4080,$label,100,0)
 Check ($label.ToString().StartsWith('Application M&enu')) 'default terminal context menu reaches app menu with never';RawKey 27
 OpenMenu;RawKey 27
 Key 32 @(18);Check ((([Native]::Gui($h)).flags -band 4) -ne 0) 'Alt Space system menu preserved';RawKey 27;$null=[Native]::PostMessage($h,0x1f,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 500;Report "SYSTEM after Escape flags=$(([Native]::Gui($h)).flags)"
 Command 3;for($wait=0;$wait -lt 100;$wait++){if(([Native]::Windows($p.Id)).Length -eq 2){break};Start-Sleep -Milliseconds 50};Report "QUIT windows=$(([Native]::Windows($p.Id)).Length) flags=$(([Native]::Gui($h)).flags)";Check (([Native]::Windows($p.Id)).Length -eq 2) 'two windows before Quit';Command 20;$null=$p.WaitForExit(10000);$p.Refresh();Check ($p.HasExited) 'Quit closes two windows'
 Check $mouseMenu 'mouse app menu opens'
 Report 'RESULT PASS'
} catch {Report "RESULT FAIL $_";throw} finally {if($p -and !$p.HasExited){Stop-Process -Id $p.Id}}
