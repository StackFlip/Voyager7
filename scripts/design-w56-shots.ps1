param([string]$exe='voyager7.exe',[string]$mode='all')
$ErrorActionPreference='Stop'
$base='C:\v7\design-w56'
$report="$base\acceptance.txt"
Set-Content $report 'Design W56'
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
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
function Shot($name) {
 Start-Sleep -Milliseconds 500
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size);$b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
 Report "SHOT $name"
}
function Prop($name) { [Native]::GetProp($h,"V7Tab$name").ToInt64() }
function Key($vk,$mods) {
 [Native]::Focus($h)
 for($focusWait=0;$focusWait -lt 50;$focusWait++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20}
 Start-Sleep -Milliseconds 50
 foreach($m in $mods) {[Native]::InjectKey($m,$false)}
 Start-Sleep -Milliseconds 50
 [Native]::InjectKey($vk,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey($vk,$true)
 [array]::Reverse($mods);foreach($m in $mods) {[Native]::InjectKey($m,$true)}
 Start-Sleep -Milliseconds 400
}
function RawKey($key) {[Native]::InjectKey($key,$false);Start-Sleep -Milliseconds 60;[Native]::InjectKey($key,$true);Start-Sleep -Milliseconds 300}
function Command($index) {$null=[Native]::PostMessage($h,0x111,[IntPtr](0x4000+$index),[IntPtr]::Zero);Start-Sleep -Milliseconds 800}
function Palette { $all=@([Native]::Tools($p.Id,'Voyager7Palette'));if($all.Length -gt 0){return $all[0]};return [IntPtr]::Zero }
function About { $all=@([Native]::Tools($p.Id,'Voyager7AppTool'));if($all.Length -gt 0){return $all[0]};return [IntPtr]::Zero }
function Search($text) {
 $tool=Palette;$edit=[Native]::GetDlgItem($tool,10)
 $null=[Native]::FindString($edit,0xc,[IntPtr]::Zero,$text);Start-Sleep -Milliseconds 500
 $list=[Native]::GetDlgItem($tool,11);Report "FILTER '$text' count=$([Native]::SendMessage($list,0x18b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32())"
}
function Round($tag) {
 Key 80 @(17,16);if((Palette) -eq [IntPtr]::Zero){Shot "$tag-debug";Report ("APPTOOL "+@([Native]::Tools($p.Id,'Voyager7AppTool')).Length+" FG "+[Native]::GetForegroundWindow()+" H "+$h)}
 Check ((Palette) -ne [IntPtr]::Zero) "$tag palette opens"
 Shot "$tag-palette-all"
 RawKey 40;RawKey 40;Shot "$tag-palette-moved"
 Search 'tab';Shot "$tag-palette-filter"
 Search 'zzz';Shot "$tag-palette-none"
 RawKey 27;Check ((Palette) -eq [IntPtr]::Zero) "$tag palette closes"
 Key 121 @(16);Start-Sleep -Milliseconds 300;Shot "$tag-menu"
 RawKey 40;RawKey 40;RawKey 40;Shot "$tag-menu-hover";RawKey 27;Start-Sleep -Milliseconds 300
 Command 18;Check ((About) -ne [IntPtr]::Zero) "$tag About opens";Shot "$tag-about"
 $null=[Native]::PostMessage((About),0x111,[IntPtr]1,[IntPtr]::Zero);Start-Sleep -Milliseconds 400
}
$p=$null
try {
 [IO.File]::WriteAllText("$base\config", "")
 $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --class=DesignW56 --config $base\config --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
 $h=([Native]::Windows($p.Id))[0]
 RawKey 27;Start-Sleep -Milliseconds 500
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,60,60,800,600,0)
 for($i=0;$i -lt 50 -and [Native]::GetForegroundWindow() -ne $h;$i++){[Native]::Focus($h);Start-Sleep -Milliseconds 100}
 Check ([Native]::GetForegroundWindow() -eq $h) 'terminal is foreground';Start-Sleep -Seconds 1
 if($mode -eq 'all'){Round 'default'}
 # Inspector Screen panel, scrolled to the Active Page section.
 Command 12;$inspector=@([Native]::Tools($p.Id,'Voyager7Inspector'))[0];Check ($inspector -ne $null) 'Inspector opens'
 $null=[Native]::SetWindowPos($inspector,[IntPtr]::Zero,120,80,900,640,0);Start-Sleep -Seconds 1
 $content=[Native]::GetDlgItem($inspector,101);$count=[Native]::SendMessage($content,0x018b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32()
 $index=-1;for($i=0;$i -lt $count;$i++){$t=New-Object Text.StringBuilder 4096;$null=[Native]::ReadText($content,0x0189,[IntPtr]$i,$t);if($t.ToString() -eq 'Active Page'){$index=$i};if($t.ToString().StartsWith("Memory size")){Report ("ROW "+$t.ToString())}}
 $null=[Native]::SendMessage($content,0x0197,[IntPtr]$index,[IntPtr]::Zero);Start-Sleep -Milliseconds 800
 [Native]::Focus($inspector);Shot "$mode-inspector";Command 12
 if($mode -ne 'all'){Report 'RESULT PASS';return}
 if([Environment]::OSVersion.Version.Build -lt 7602) {
  Start-Process "C:\Windows\Resources\Ease of Access Themes\classic.theme";Start-Sleep -Seconds 8
  [Native]::Focus($h);Round 'classic'
  Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8
  $panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
 } else {
  # A light terminal theme: the palette and menu follow the terminal colors.
  [IO.File]::WriteAllText("$base\config", "background = #fafafa`nforeground = #383a42`n");Command 16;Start-Sleep -Seconds 1
  [Native]::Focus($h);Key 80 @(17,16);Search 'tab';Shot 'light-palette-filter';RawKey 27
  Key 121 @(16);RawKey 40;RawKey 40;Shot 'light-menu';RawKey 27
 }
 Report 'RESULT PASS'
} catch { Report "RESULT FAIL $_" }
finally {
 if($p -and !$p.HasExited){$p.Kill()}
}
