$ErrorActionPreference='Stop'
$base='C:\v7\step6a'
$report="$base\acceptance.txt"
Set-Content $report 'Step 6 native tools acceptance'
function Check($ok,$name) { if (!$ok) { throw "FAIL $name" }; Add-Content $report "PASS $name" }
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Native {
 [DllImport("user32.dll",EntryPoint="MapVirtualKeyW")] public static extern uint MapVirtualKey(uint key,uint kind);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h,string key);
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
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 public struct Rect { public int Left,Top,Right,Bottom; }
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,int x,int y,uint data,UIntPtr extra);
}
'@
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
function Shot($name) {
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height
 $g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size)
 $b.Save("$base\$name.png",[Drawing.Imaging.ImageFormat]::Png)
 $g.Dispose();$b.Dispose()
}
$null=[Native]::ShowWindow([Native]::GetConsoleWindow(),0)
function Label($id) { $s=New-Object Text.StringBuilder 256; $null=[Native]::GetMenuString([Native]::GetSystemMenu($h,$false),$id,$s,256,0); return $s.ToString() }
function Chord($vk,$shift) {
 [Native]::Focus($h);Start-Sleep -Milliseconds 200
 for($focusWait=0;$focusWait -lt 100 -and [Native]::GetForegroundWindow() -ne $h;$focusWait++){[Native]::Focus($h);Start-Sleep -Milliseconds 50}
 Check ([Native]::GetForegroundWindow() -eq $h) 'key chord target foreground'
 [Native]::keybd_event(162,29,0,[UIntPtr]::Zero)
 if ($shift) { [Native]::keybd_event(160,42,0,[UIntPtr]::Zero) }
 [Native]::keybd_event($vk,([byte][Native]::MapVirtualKey($vk,0)),0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 100
 [Native]::keybd_event($vk,([byte][Native]::MapVirtualKey($vk,0)),2,[UIntPtr]::Zero)
 if ($shift) { [Native]::keybd_event(160,42,2,[UIntPtr]::Zero) }
 [Native]::keybd_event(162,29,2,[UIntPtr]::Zero);Start-Sleep -Seconds 3
}
function Metrics {
 Remove-Item "$base\diag" -ErrorAction SilentlyContinue
 $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero)
 for ($i=0;$i -lt 100 -and !(Test-Path "$base\diag");$i++) { Start-Sleep -Milliseconds 100 }
 return [IO.File]::ReadAllBytes("$base\diag")
}
function Background {
 $pt=New-Object Native+Point; $pt.X=2;$pt.Y=2+[Native]::GetProp($h,"V7TabHeight").ToInt32();$null=[Native]::ClientToScreen($h,[ref]$pt)
 $bmp=New-Object Drawing.Bitmap 1,1;$g=[Drawing.Graphics]::FromImage($bmp);$g.CopyFromScreen($pt.X,$pt.Y,0,0,$bmp.Size)
 $c=$bmp.GetPixel(0,0);$g.Dispose();$bmp.Dispose();return ('{0:x2}{1:x2}{2:x2}' -f $c.R,$c.G,$c.B)
}
$p=$null;$editors=@();$env:EDITOR='notepad.exe'
try {
 [IO.File]::WriteAllText("$base\config", "background=#282c34`r`n")
 $p=Start-Process "$base\voyager7.exe" -ArgumentList '--shell "cmd.exe /k echo V7LIVE" --config C:\v7\step6a\config --diag-file C:\v7\step6a\diag --diag-capture --warp' -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 5;$p.Refresh();$h=$p.MainWindowHandle
 Check ($h -ne [IntPtr]::Zero) 'terminal window opens'
 $shell=@(Get-WmiObject Win32_Process -Filter "Name='cmd.exe'" | Where-Object {$_.ParentProcessId -eq $p.Id})
 if ([int](Get-WmiObject Win32_OperatingSystem).BuildNumber -ge 17763) { Check ($shell.Count -eq 1) 'cmd shell process starts';$terminalChildId=$shell[0].ProcessId } else { Add-Content $report 'LIMIT Win7 has the pre-existing ConPTY-unavailable surface' }
 $null=[Native]::SetWindowPos($h,[IntPtr](-1),40,40,0,0,65)
 Check ((Label 4096) -eq "Settings$([char]0x2026)`tCtrl+,") 'Settings menu shortcut'
 Check ((Label 4112) -eq "Reload configuration`tCtrl+Shift+,") 'reload menu shortcut'
 Check ((Label 4128) -eq 'Open configuration file') 'open menu unbound'
 Check ((Label 4144) -eq "Terminal Inspector`tCtrl+Shift+I") 'inspector menu shortcut'
 [Native]::Focus($h);$null=[Native]::PostMessage($h,0x0112,[IntPtr](0xf100),[IntPtr](32));Start-Sleep -Seconds 1;Shot 'system-menu'
 $null=[Native]::PostMessage($h,0x001f,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1;[Native]::Focus($h)
 $before=Metrics
 [IO.File]::WriteAllText("$base\config", "background=#112233`r`nfont-size=18`r`nkeybind=ctrl+o=open_config`r`n")
 Chord 188 $true
 Add-Content $report "DIAG background=$(Background) open-label=$(Label 4128)";Shot 'system-menu'
 Check ((Background) -eq '112233') 'Ctrl+Shift+comma applies background'
 $after=Metrics
 Check ([BitConverter]::ToUInt64($after,80) -lt [BitConverter]::ToUInt64($before,80)) 'live font change reduces columns'
 Check ((Label 4128) -eq "Open configuration file`tCtrl+O") 'rebind updates menu'
 if ($terminalChildId) { Check ([IO.File]::ReadAllText("$base\diag.screen.txt").Contains('V7LIVE')) 'rendered shell content survives font change' }
 Chord 188 $true
 $again=Metrics
 if ($terminalChildId) { Check ([IO.File]::ReadAllText("$base\diag.screen.txt").Contains('V7LIVE')) 'rendered shell content survives reload without grid change' }
 Check (!$p.HasExited) 'terminal process survives reload'
 if ($terminalChildId) { Check ($null -ne (Get-Process -Id $terminalChildId -ErrorAction SilentlyContinue)) 'same cmd process survives live font reload' }
 [IO.File]::WriteAllText("$base\config", "background=#abcdef`r`nfont-size=invalid`r`n")
 Chord 188 $true
 $notice=[Native]::FindWindow('Voyager7ConfigNotice',"Voyager7 $([char]0x2014) configuration")
 Check ($notice -ne [IntPtr]::Zero) 'bad config shows notice'
 Check ([Native]::GetForegroundWindow() -eq $h) 'notice keeps terminal focus'
 Check ([Native]::IsWindowVisible($notice)) 'notice is visible'
 Shot 'error-notice'
 # A real click on the notice body must not activate it either.
 $r=New-Object Native+Rect;$null=[Native]::GetWindowRect($notice,[ref]$r)
 $null=[Native]::SetCursorPos($r.Left+12,$r.Bottom-12);[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500
 Check ([Native]::GetForegroundWindow() -eq $h) 'clicking the notice keeps terminal focus'
 Check ([Native]::IsWindowVisible($notice)) 'clicking outside its actions keeps the notice'
 $null=[Native]::PostMessage($notice,0x0010,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1
 Check ((Background) -eq '112233') 'bad config preserves last good background'
 Check ((Label 4128) -eq "Open configuration file`tCtrl+O") 'bad config preserves bindings'
 foreach ($mode in @('settings','menu','binding')) {
  $old=@(Get-Process notepad -ErrorAction SilentlyContinue | ForEach-Object {$_.Id})
  if ($mode -eq 'settings') { Chord 188 $false; $settings=[Native]::Settings($p.Id); Check ($settings -ne [IntPtr]::Zero) 'Settings opens'; $null=[Native]::SendMessage($settings,0x0111,[IntPtr](108),[IntPtr]::Zero);Start-Sleep -Seconds 3; $null=[Native]::PostMessage($settings,0x0010,[IntPtr]::Zero,[IntPtr]::Zero) } elseif ($mode -eq 'binding') { Chord 79 $false } else { $null=[Native]::PostMessage($h,0x0112,[IntPtr](4128),[IntPtr]::Zero);Start-Sleep -Seconds 3 }
  $new=@(Get-Process notepad -ErrorAction SilentlyContinue | Where-Object {$old -notcontains $_.Id});$editors+=$new
  Check ($new.Count -eq 1) "$mode launches editor"
  foreach ($e in $new) { $null=$e.CloseMainWindow();$null=$e.WaitForExit(10000) }
 }
 Add-Content $report 'RESULT PASS'
} catch { Add-Content $report $_;Add-Content $report 'RESULT FAIL' } finally {
 foreach ($e in $editors) { if (!$e.HasExited) { $e.Kill() } }
 if ($p -ne $null) { $null=$p.CloseMainWindow();if (!$p.WaitForExit(10000)) { $p.Kill() } }
}
