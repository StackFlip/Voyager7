param([string]$exe='voyager7.exe',[string]$mode='all')
# W57: the Windows 7 title-bar menu button, Alt focus and terminal F10, access keys and
# shortcut labels. Runs as an interactive scheduled task; closes what it opens.
$ErrorActionPreference='Stop'
$base='C:\v7\w57'
$report="$base\acceptance.txt"
Set-Content $report 'W57'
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
  SetForegroundWindow(h);SetFocus(h);
  if(b) AttachThreadInput(current,target,false);if(a) AttachThreadInput(current,fg,false);
 }
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int z,uint f);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string t);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetMenuString(IntPtr h,uint id,StringBuilder s,int n,uint flags);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr SetText(IntPtr h,uint m,IntPtr w,string s);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder text,int count);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h,StringBuilder text,int count);
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left,top,right,bottom; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,ref Rect r);
 [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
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
 Report "SHOT $name $($wr.left) $($wr.top) $($wr.right) $($wr.bottom)"
}
function Prop($name) { [Native]::GetProp($h,$name).ToInt64() }
function Fore { [Native]::Focus($h);for($i=0;$i -lt 50;$i++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20};if([Native]::GetForegroundWindow() -ne $h){throw 'test terminal did not become foreground; refusing to send keys'};Start-Sleep -Milliseconds 100 }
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
function FocusName { $f=Focused;if($f -eq [IntPtr]::Zero){return 'none'};$c=New-Object Text.StringBuilder 64;$null=[Native]::GetClassName($f,$c,64);$t=New-Object Text.StringBuilder 64;$null=[Native]::GetWindowText($f,$t,64);return "$c '$t'" }
function TitleMenu {
 $l=(Prop 'V7TitleMenuLeft')-32768;$t=(Prop 'V7TitleMenuTop')-32768;$r=(Prop 'V7TitleMenuRight')-32768;$b=(Prop 'V7TitleMenuBottom')-32768
 return @($l,$t,$r,$b)
}
function Click($x,$y) { $null=[Native]::SetCursorPos($x,$y);Start-Sleep -Milliseconds 150;[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500 }
function MenuLabels {
 $popup=[Native]::FindWindow('#32768',$null);$menu=[Native]::SendMessage($popup,0x1e1,[IntPtr]::Zero,[IntPtr]::Zero)
 $all=@();foreach($i in 0,1,4,6,16,20){$t=New-Object Text.StringBuilder 256;$null=[Native]::GetMenuString($menu,(0x4000+$i),$t,256,0);$all+=$t.ToString().Replace("`t",' | ')}
 Report ("LABELS "+($all -join ' ; '))
 return $all
}
function Single($tag) {
 # One tab: the strip hides and the menu button moves into the title bar.
 Check ((Prop 'V7TabHeight') -eq 0) "$tag one tab hides the strip"
 Check ((Prop 'V7TitleMenu') -eq 1) "$tag title-bar menu button shown"
 $m=TitleMenu;Report "TITLEMENU $tag $($m -join ' ') text=$((Prop 'V7TitleTextLeft')-32768)"
 $null=[Native]::SetCursorPos(700,850);Shot "$tag-1tab"
 $null=[Native]::SetCursorPos([int](($m[0]+$m[2])/2),[int](($m[1]+$m[3])/2));Start-Sleep -Milliseconds 400;Shot "$tag-hover"
 $null=[Native]::SetCursorPos(700,850);Start-Sleep -Milliseconds 300
 # Alt alone focuses the menu button.
 Fore;RawKey 18
 Check ((Focused) -eq (MenuButton)) "$tag Alt focuses the menu button ($(FocusName))"
 Check ((Prop 'V7AppFocus') -eq 1) "$tag focus state published"
 Shot "$tag-alt-focus"
 RawKey 18;Check ((Focused) -eq $h) "$tag Alt again returns to the terminal"
 Fore;RawKey 121;Check ((Focused) -eq $h -and !(MenuOpen)) "$tag F10 stays in terminal"
 RawKey 27;Check ((Focused) -eq $h) "$tag Esc returns to the terminal"
 Fore;RawKey 18;RawKey 13;Check (MenuOpen) "$tag Enter opens the menu from focus";Shot "$tag-alt-menu";$null=MenuLabels;RawKey 27;Start-Sleep -Milliseconds 300
 Check ((Focused) -eq $h) "$tag menu close returns focus"
 Fore;RawKey 18;RawKey 40;Check (MenuOpen) "$tag Down opens the menu";RawKey 27;Start-Sleep -Milliseconds 300
 Fore;RawKey 18;Click ($X+300) ($Y+400);Check ((Focused) -eq $h) "$tag click returns focus"
 Click ([int](($m[0]+$m[2])/2)) ([int](($m[1]+$m[3])/2));Check (MenuOpen) "$tag click on title menu opens the menu";Shot "$tag-click-menu";RawKey 27;Start-Sleep -Milliseconds 300
 Key 32 @(18);Check (MenuOpen) "$tag Alt+Space system menu";Shot "$tag-system-menu";RawKey 27;Start-Sleep -Milliseconds 300
 Fore;RawKey 18;[Native]::InjectKey(18,$false);Start-Sleep -Milliseconds 50;RawKey 32;[Native]::InjectKey(18,$true);Start-Sleep -Milliseconds 300;Check (MenuOpen) "$tag Alt+Space from the focused button opens the system menu";RawKey 27;Start-Sleep -Milliseconds 300
 Key 66 @(18);Check ((Focused) -eq $h) "$tag Alt+B chord stays with the terminal"
 # The native caption still drags, maximizes and restores.
 $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr);$tx=(Prop 'V7TitleTextLeft')-32768+120;$ty=[int](($m[1]+$m[3])/2)
 $null=[Native]::SetCursorPos($tx,$ty);Start-Sleep -Milliseconds 200
 [Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 900
 Check ([Native]::IsZoomed($h)) "$tag caption double-click maximizes"
 $null=[Native]::SetCursorPos(700,850);Shot "$tag-maximized"
 $null=[Native]::ShowWindow($h,9);Start-Sleep -Milliseconds 800
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0);Start-Sleep -Milliseconds 500
 # Inactive caption.
 Click 300 760;Start-Sleep -Milliseconds 400;Shot "$tag-inactive";Fore
}
function Double($tag) {
 Key 84 @(17,16);for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -lt 2;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 600
 Check ((Prop 'V7TabHeight') -gt 0) "$tag two tabs show the strip"
 Check ((Prop 'V7TitleMenu') -eq 0) "$tag title-bar menu button removed"
 $null=[Native]::SetCursorPos(700,850);Shot "$tag-2tabs"
 Fore;RawKey 18;Check ((Focused) -eq (MenuButton)) "$tag Alt focuses the strip menu button";Shot "$tag-2tabs-alt-focus";RawKey 27
 Key 49 @(18);Start-Sleep -Milliseconds 300;Check ((Prop 'V7TabActive') -eq 1 -and (Focused) -eq $h) "$tag Alt+1 binding still switches tabs"
 Key 121 @(16);Check (MenuOpen) "$tag Shift+F10 opens the menu";Shot "$tag-labels-menu";$labels=MenuLabels;RawKey 27;Start-Sleep -Milliseconds 300
 Check ($labels[0] -eq '&Copy | Ctrl+Shift+C') "$tag Copy label"
 Check ($labels[1] -eq '&Paste | Ctrl+Shift+V') "$tag Paste label"
 Check ($labels[2] -eq 'Close &Window | Alt+F4') "$tag Close Window label"
 Check ($labels[4] -eq '&Open Configuration | Ctrl+Alt+,') "$tag Open Configuration label (W62)"
 Key 87 @(17,16);for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -gt 1;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 600
 Check ((Prop 'V7TabHeight') -eq 0) "$tag closing to one tab hides the strip again"
}
function Palette($tag) {
 Key 80 @(17,16);Start-Sleep -Milliseconds 500;$tool=@([Native]::Tools($p.Id,'Voyager7Palette'))
 if($tool.Length -gt 0){$edit=[Native]::GetDlgItem($tool[0],10);$null=[Native]::SetText($edit,0xc,[IntPtr]::Zero,'c');Start-Sleep -Milliseconds 600;Shot "$tag-palette-labels";RawKey 27}
 Check ($tool.Length -gt 0) "$tag palette opens"
}
$p=$null
# Right half of the screen: the owner's own windows stay where they are.
$X=780;$Y=40
try {
 [IO.File]::WriteAllText("$base\config", "")
 $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --class=W57 --config $base\config --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
 $h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
 # Keep our test surface above any existing topmost owner window for mouse probes.
 $null=[Native]::SetWindowPos($h,[IntPtr](-1),$X,$Y,800,600,0)
 Fore;Start-Sleep -Seconds 1
 if([Environment]::OSVersion.Version.Build -lt 7602) {
  Single 'basic';Double 'basic';Palette 'basic'
  Start-Process "C:\Windows\Resources\Ease of Access Themes\classic.theme";Start-Sleep -Seconds 8
  $panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)};Start-Sleep -Seconds 1
  Fore;Single 'classic';Double 'classic'
 } else {
  Check ((Prop 'V7TabHeight') -gt 0) 'win10 caption row'
  Fore;RawKey 18;Check ((Focused) -eq (MenuButton)) "win10 Alt focuses the menu button ($(FocusName))";$null=[Native]::SetCursorPos(700,850);Shot 'win10-alt-focus'
  RawKey 13;Check (MenuOpen) 'win10 Enter opens the menu';Shot 'win10-alt-menu';$labels=MenuLabels;RawKey 27;Start-Sleep -Milliseconds 300
  Check ($labels[0] -eq '&Copy | Ctrl+Shift+C') 'win10 Copy label'
  Check ($labels[2] -eq 'Close &Window | Alt+F4') 'win10 Close Window label'
  Check ($labels[4] -eq '&Open Configuration | Ctrl+Alt+,') 'win10 Open Configuration label (W62)'
  Check ((Focused) -eq $h) 'win10 focus returns after the menu'
  Fore;RawKey 121;Check ((Focused) -eq $h -and !(MenuOpen)) 'win10 F10 stays in terminal';RawKey 27;Check ((Focused) -eq $h) 'win10 Esc returns'
  Palette 'win10'
  Key 66 @(18);Check ((Focused) -eq $h) 'win10 Alt+B chord stays with the terminal'
  [IO.File]::WriteAllText("$base\config", "background = #fafafa`nforeground = #383a42`n");$null=[Native]::PostMessage($h,0x111,[IntPtr](0x4000+17),[IntPtr]::Zero);Start-Sleep -Seconds 1
  Fore;RawKey 18;RawKey 13;Shot 'win10-light-alt-menu';RawKey 27
  # Alt+Space with the menu button focused still opens the system menu.
  Fore;RawKey 18;[Native]::InjectKey(18,$false);Start-Sleep -Milliseconds 50;RawKey 32;[Native]::InjectKey(18,$true);Start-Sleep -Milliseconds 300;Check (MenuOpen) 'win10 Alt+Space from focus opens the system menu';Shot 'win10-system-menu';RawKey 27;Start-Sleep -Milliseconds 300
 }
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch { Report "RESULT FAIL $_" }
finally {
 if($p -and !$p.HasExited){$p.Kill()}
 if([Environment]::OSVersion.Version.Build -lt 7602) {
  Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8
  $panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
 }
}
