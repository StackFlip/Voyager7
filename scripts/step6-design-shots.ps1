$ErrorActionPreference='Stop'
$base='C:\v7\design'
$report="$base\report.txt"
Set-Content $report 'Step 6 design screenshots'
function Note($text) { Add-Content $report $text }
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Native {
 [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint access,bool inherit,int id);
 [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr handle);
 [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr handle,out uint code);
 public static uint ExitCode(IntPtr handle) {uint code;return GetExitCodeProcess(handle,out code)?code:uint.MaxValue;}

 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string c,string t);
 [DllImport("user32.dll",EntryPoint="GetWindowThreadProcessId")] static extern uint WindowProcess(IntPtr window,out uint id);
 public static IntPtr Settings(int process) {
  IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++) { after=FindWindowEx(IntPtr.Zero,after,"Voyager7Settings",null); if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)return after; }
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
 [DllImport("user32.dll")] public static extern IntPtr GetSystemMenu(IntPtr h,bool reset);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetMenuString(IntPtr h,uint id,StringBuilder s,int n,uint flags);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr FindString(IntPtr h,uint m,IntPtr w,string s);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern bool SetWindowText(IntPtr h,string s);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder text,int count);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 public struct Rect { public int Left,Top,Right,Bottom; }
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent,IntPtr after,string c,string t);
 public static IntPtr Owned(string cls,int process) {
  IntPtr after=IntPtr.Zero;
  for(int i=0;i<128;i++) { after=FindWindowExW(IntPtr.Zero,after,cls,null); if(after==IntPtr.Zero)break;uint id;WindowProcess(after,out id);if(id==(uint)process)return after; }
  return IntPtr.Zero;
 }
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr ReadText(IntPtr h,uint m,IntPtr n,StringBuilder text);
}
'@
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$null=[Native]::ShowWindow([Native]::GetConsoleWindow(),0)
# Capture a window's screen rectangle (plus a margin) from the real desktop.
function Shot($name,$window,$margin) {
 $r=New-Object Native+Rect;$null=[Native]::GetWindowRect($window,[ref]$r)
 $x=[Math]::Max(0,$r.Left-$margin);$y=[Math]::Max(0,$r.Top-$margin)
 $w=$r.Right-$r.Left+2*$margin;$h=$r.Bottom-$r.Top+2*$margin
 $b=New-Object Drawing.Bitmap $w,$h;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($x,$y,0,0,(New-Object Drawing.Size $w,$h))
 $b.Save("$base\$name.png",[Drawing.Imaging.ImageFormat]::Png);$g.Dispose();$b.Dispose();Note "SHOT $name"
}
function Chord($window,$vk,$shift) {
 [Native]::Focus($window);Start-Sleep -Milliseconds 300
 [Native]::keybd_event(162,29,0,[UIntPtr]::Zero)
 if ($shift) { [Native]::keybd_event(160,42,0,[UIntPtr]::Zero) }
 [Native]::keybd_event($vk,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 100
 [Native]::keybd_event($vk,0,2,[UIntPtr]::Zero)
 if ($shift) { [Native]::keybd_event(160,42,2,[UIntPtr]::Zero) }
 [Native]::keybd_event(162,29,2,[UIntPtr]::Zero);Start-Sleep -Seconds 3
}
# Each key is a virtual key and its scan code.
function Keys($window,$keys) { [Native]::Focus($window);Start-Sleep -Milliseconds 300; foreach ($k in $keys) { [Native]::keybd_event($k[0],$k[1],0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[Native]::keybd_event($k[0],$k[1],2,[UIntPtr]::Zero);Start-Sleep -Milliseconds 120 } }
function SelectKey($settings,$key) {
 $null=[Native]::FindString([Native]::GetDlgItem($settings,100),0x000c,[IntPtr]::Zero,$key)
 $list=[Native]::GetDlgItem($settings,101)
 $null=[Native]::SendMessage($list,0x0186,[IntPtr]::Zero,[IntPtr]::Zero)
 $null=[Native]::SendMessage($settings,0x0111,[IntPtr](101+65536),$list)
 $null=[Native]::FindString([Native]::GetDlgItem($settings,100),0x000c,[IntPtr]::Zero,'');Start-Sleep -Milliseconds 700
}
function Launch($arguments) {
 $p=Start-Process "$base\voyager7.exe" -ArgumentList $arguments -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 5;$p.Refresh();return $p
}
$live=[int](Get-WmiObject Win32_OperatingSystem).BuildNumber -ge 17763
$processes=@()
try {
 $esc=[char]27
 $fixture="$esc[?2004h$esc[1;34mVoyager7$esc[0m design fixture`r`n$esc[38;2;255;95;95mRGB red$esc[0m  $esc[32mpalette green$esc[0m  $esc[4mplain underline$esc[0m`r`nC:\Users\Sal>"
 [IO.File]::WriteAllText("$base\fixture.vt",$fixture)
 [IO.File]::WriteAllText("$base\update.vt","$esc[?1049h$esc[2J$esc[H$esc]0;Inspector demo$esc\$esc[38;2;255;95;95mR$esc[0m")
 [IO.File]::WriteAllText("$base\config","# Voyager7 design screenshots`r`nbackground = #282c34`r`nfont-size = 12`r`n")
 # 1. Configuration notice over the terminal.
 if ($live) { $p=Launch '--shell "cmd.exe /k echo Voyager7 configuration notice" --config C:\v7\design\config --warp' } else { $p=Launch '--replay C:\v7\design\fixture.vt --config C:\v7\design\config --warp' }
 $processes+=$p;$h=$p.MainWindowHandle
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,60,60,760,460,0x14)
 [IO.File]::WriteAllText("$base\config","# Voyager7 design screenshots`r`nbackground = #282c34`r`nfont-size = huge`r`ncursor-color = not-a-color`r`n")
 Chord $h 188 $true
 $notice=[Native]::Owned('Voyager7ConfigNotice',$p.Id)
 Note ("notice found: "+($notice -ne [IntPtr]::Zero)+"; terminal foreground: "+([Native]::GetForegroundWindow() -eq $h))
 Shot 'notice' $h 12
 $null=[Native]::PostMessage($notice,0x0010,[IntPtr]::Zero,[IntPtr]::Zero)
 [IO.File]::WriteAllText("$base\config","# Voyager7 design screenshots`r`nbackground = #282c34`r`nfont-size = 12`r`n")
 Chord $h 188 $true
 # 2. Settings: scalar color, repeatable list, inline validation error.
 Chord $h 188 $false
 $settings=[Native]::Owned('Voyager7Settings',$p.Id);Note ("settings found: "+($settings -ne [IntPtr]::Zero))
 $null=[Native]::SetWindowPos($settings,[IntPtr]::Zero,40,30,0,0,0x15)
 SelectKey $settings 'background';[Native]::Focus([Native]::GetDlgItem($settings,101));Start-Sleep -Milliseconds 500;Shot 'settings-color' $settings 8
 SelectKey $settings 'palette';[Native]::Focus([Native]::GetDlgItem($settings,101));Start-Sleep -Milliseconds 500;Shot 'settings-palette' $settings 8
 SelectKey $settings 'keybind';[Native]::Focus([Native]::GetDlgItem($settings,101));Start-Sleep -Milliseconds 500;Shot 'settings-keybind' $settings 8
 SelectKey $settings 'font-size'
 $edit=[Native]::GetDlgItem($settings,103);$null=[Native]::SendMessage($edit,0x00b1,[IntPtr]::Zero,[IntPtr](-1))
 foreach ($c in 'huge'.ToCharArray()) { $null=[Native]::SendMessage($edit,0x0102,[IntPtr]([int]$c),[IntPtr]::Zero) }
 $null=[Native]::SendMessage($settings,0x0111,[IntPtr]1,[IntPtr]::Zero);Start-Sleep -Seconds 1
 [Native]::Focus($edit);Start-Sleep -Milliseconds 500;Shot 'settings-error' $settings 8
 # Return the value so closing does not prompt.
 $null=[Native]::SendMessage($edit,0x00b1,[IntPtr]::Zero,[IntPtr](-1));foreach ($c in '12'.ToCharArray()) { $null=[Native]::SendMessage($edit,0x0102,[IntPtr]([int]$c),[IntPtr]::Zero) }
 $null=[Native]::PostMessage($settings,0x0010,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1
 $null=$p.CloseMainWindow();$null=$p.WaitForExit(15000)
 # 3. Inspector over a replay with RGB and palette colors.
 $p=Launch '--replay C:\v7\design\fixture.vt --diag-vt C:\v7\design\update.vt --diag-file C:\v7\design\diag --warp';$processes+=$p;$h=$p.MainWindowHandle
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,20,20,560,300,0x14)
 Chord $h 73 $true
 $inspector=[Native]::Owned('Voyager7Inspector',$p.Id);Note ("inspector found: "+($inspector -ne [IntPtr]::Zero))
 $null=[Native]::SetWindowPos($inspector,[IntPtr]::Zero,40,40,0,0,0x15)
 $nav=[Native]::GetDlgItem($inspector,100)
 function Panel($index,$name) { $null=[Native]::SendMessage($nav,0x0186,[IntPtr]$index,[IntPtr]::Zero);$null=[Native]::SendMessage($inspector,0x0111,[IntPtr](100+65536),$nav);Start-Sleep -Seconds 2;[Native]::Focus($nav);Start-Sleep -Milliseconds 400;Shot $name $inspector 8 }
 Panel 0 'inspector-screen'
 $null=[Native]::PostMessage($h,0x0201,[IntPtr]1,[IntPtr](5+28*65536));$null=[Native]::PostMessage($h,0x0202,[IntPtr]::Zero,[IntPtr](5+28*65536));Start-Sleep -Seconds 1
 Panel 2 'inspector-cell'
 Keys $h @(@(88,0x2d),@(89,0x15))
 $null=[Native]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 Panel 3 'inspector-keyboard'
 Panel 4 'inspector-io'
 Panel 1 'inspector-backend'
 $null=$p.CloseMainWindow();$null=$p.WaitForExit(15000)
 if ($live) {
  $p=Launch '--shell "cmd.exe /k echo Voyager7 Inspector live session" --warp';$processes+=$p;$h=$p.MainWindowHandle
  $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,20,20,560,300,0x14)
  Chord $h 73 $true
  $inspector=[Native]::Owned('Voyager7Inspector',$p.Id);$nav=[Native]::GetDlgItem($inspector,100)
  $null=[Native]::SetWindowPos($inspector,[IntPtr]::Zero,40,40,0,0,0x15)
  Keys $h @(@(68,0x20),@(73,0x17),@(82,0x13),@(13,0x1c))
  Start-Sleep -Seconds 2
  Panel 3 'inspector-keyboard-live'
  Panel 4 'inspector-io-live'
  Panel 1 'inspector-backend-live'
  $null=$p.CloseMainWindow();$null=$p.WaitForExit(15000)
 }
 Note 'RESULT DONE'
} catch { Note $_;Note 'RESULT FAIL' } finally {
 foreach ($q in $processes) { if (!$q.HasExited) { $q.Kill();$null=$q.WaitForExit(5000) } }
 Set-Content "$base\done.txt" 'DONE'
}
