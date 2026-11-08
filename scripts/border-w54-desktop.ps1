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
public class Border {
 [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h,int a,out Native.Rect r,int n);
 [DllImport("dwmapi.dll",EntryPoint="DwmGetWindowAttribute")] public static extern int Get(IntPtr h,int a,out int v,int n);
 [DllImport("dwmapi.dll")] public static extern int DwmSetWindowAttribute(IntPtr h,int a,ref int v,int n);
 [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h,int n);
}
'@

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$ErrorActionPreference='Stop'
$base='C:\v7\border-w54'
$null=[Native]::ShowWindow([Native]::GetConsoleWindow(),0)
$rows=@();$opened=@();$terminal=[IntPtr]::Zero
function Shot($name,$h) {
 Start-Sleep -Milliseconds 700
 $wr=New-Object Native+Rect;$cr=New-Object Native+Rect;$fr=New-Object Native+Rect;$o=New-Object Native+Point
 $null=[Native]::GetWindowRect($h,[ref]$wr);$null=[Native]::GetClientRect($h,[ref]$cr);$null=[Native]::ClientToScreen($h,[ref]$o);$null=[Border]::DwmGetWindowAttribute($h,9,[ref]$fr,16)
 $dark=0;$hr=[Border]::Get($h,20,[ref]$dark,4)
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;$g=[Drawing.Graphics]::FromImage($b);$g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size)
 $b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
 $script:rows+=@{name=$name;window=$wr;client=$cr;origin=$o;frame=$fr;dark=$dark;darkHR=$hr;style=[Border]::GetWindowLong($h,-16);exstyle=[Border]::GetWindowLong($h,-20);active=([Native]::GetForegroundWindow() -eq $h)}
 $script:rows|ConvertTo-Json -Depth 5|Set-Content "$base\metrics.json"
}
try {
 foreach($app in @('voyager','terminal')) {
  if($app -eq 'voyager'){$p=Start-Process "$base\voyager7.exe" -ArgumentList '--shell cmd.exe --warp --title BORDER_W54' -PassThru;$opened+=$p;Start-Sleep -Seconds 3;$h=[Native]::Root($p.Id)}
  else {Start-Process wt.exe -ArgumentList '-w new --title BORDER_W54 cmd.exe';Start-Sleep -Seconds 4;$h=[Native]::FindWindow('CASCADIA_HOSTING_WINDOW_CLASS','BORDER_W54')}
  if($app -eq 'terminal'){$terminal=$h}
  if($h -eq [IntPtr]::Zero){throw "No HWND $app"}
  $null=[Native]::ShowWindow($h,9);$null=[Native]::SetWindowPos($h,[IntPtr]::Zero,200,140,800,550,0);[Native]::Focus($h);$null=[Native]::SetCursorPos(40,40)
  Shot "$app-active" $h
  $null=[Native]::SetForegroundWindow([Native]::FindWindow('Shell_TrayWnd',$null));Shot "$app-inactive" $h
  [Native]::Focus($h)
  # real right-edge resize drag
  $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr);$null=[Native]::SetCursorPos(($wr.right-7),($wr.top+220));[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
  for($i=1;$i -le 30;$i++){$null=[Native]::SetCursorPos(($wr.right-7+$i),($wr.top+220));Start-Sleep -Milliseconds 15}
  [Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);$null=[Native]::SetCursorPos(40,40);Shot "$app-resize" $h
  $null=[Native]::ShowWindow($h,3);Shot "$app-maximized" $h;$null=[Native]::ShowWindow($h,9);Shot "$app-restored" $h
  [Native]::InjectKey(91,$false);[Native]::InjectKey(37,$false);[Native]::InjectKey(37,$true);[Native]::InjectKey(91,$true);Shot "$app-snap" $h
  $null=[Native]::ShowWindow($h,9);$null=[Native]::SetWindowPos($h,[IntPtr]::Zero,200,140,800,550,0)
  $null=[Native]::PostMessage($h,16,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1
 }
 'PASS'|Set-Content "$base\done.txt"
} catch {$_|Out-String|Set-Content "$base\error.txt"} finally {if($terminal -ne [IntPtr]::Zero){$null=[Native]::PostMessage($terminal,16,[IntPtr]::Zero,[IntPtr]::Zero)};foreach($p in $opened){if(!$p.HasExited){Stop-Process -Id $p.Id}}}
