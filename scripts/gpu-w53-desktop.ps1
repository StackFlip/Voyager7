# W52 Windows 7 strip look capture. Run on the interactive desktop (scheduled
# task, interactive token). Arguments: exe name, output prefix, theme switch flag.
param([string]$exe='voyager7.exe',[string]$prefix='after',[int]$themes=1,[string]$mode='full')
$ErrorActionPreference='Stop'
$base='C:\v7\w53'
$report="$base\$prefix-report.txt"
Set-Content $report "W53 $prefix"
function Report($text) { Add-Content $report $text }
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class W52 {
 public struct Rect {public int left,top,right,bottom;}
 public struct Point {public int X,Y;}
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h,ref Point p);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int z,uint f);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint x,uint y,uint d,UIntPtr e);
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk,byte scan,uint f,UIntPtr e);
 [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint key,uint kind);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr SetFocus(IntPtr h);
 [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a,uint b,bool attach);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,IntPtr id);
 [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
 [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h,string name);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string t);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("dwmapi.dll")] public static extern int DwmIsCompositionEnabled(out int value);
 [StructLayout(LayoutKind.Sequential)] public struct HighContrast { public int size; public uint flags; public IntPtr scheme; }
 [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint action,uint param,ref HighContrast value,uint flags);
 public static bool HighContrastOn(){HighContrast h=new HighContrast();h.size=Marshal.SizeOf(typeof(HighContrast));SystemParametersInfo(0x42,(uint)h.size,ref h,0);return (h.flags&1)!=0;}
 public static void HighContrastOff(){HighContrast h=new HighContrast();h.size=Marshal.SizeOf(typeof(HighContrast));SystemParametersInfo(0x42,(uint)h.size,ref h,0);h.flags&=~1u;h.scheme=IntPtr.Zero;SystemParametersInfo(0x43,(uint)h.size,ref h,3);}
 public static void Focus(IntPtr h) {
  uint me=GetCurrentThreadId(), target=GetWindowThreadProcessId(h,IntPtr.Zero), fg=GetWindowThreadProcessId(GetForegroundWindow(),IntPtr.Zero);
  bool a=fg!=0 && fg!=me && AttachThreadInput(me,fg,true);
  bool b=target!=me && target!=fg && AttachThreadInput(me,target,true);
  SetForegroundWindow(h);SetFocus(h);
  if(b) AttachThreadInput(me,target,false);if(a) AttachThreadInput(me,fg,false);
 }
 public static IntPtr Root(){return FindWindow("Voyager7Window",null);}
 public static void Key(byte vk,bool up){uint scan=MapVirtualKey(vk,0);keybd_event(vk,(byte)scan,up?2u:0u,UIntPtr.Zero);}
}
'@
Add-Type -AssemblyName System.Drawing
$console=[W52]::GetConsoleWindow();if($console -ne [IntPtr]::Zero){$null=[W52]::ShowWindow($console,0)}
function Prop($name) { [W52]::GetProp($h,"V7Tab$name").ToInt64() }
function Settle { for($i=0;$i -lt 100;$i++){if((Prop 'ReadyCount') -eq (Prop 'Count') -and (Prop 'Moving') -eq 0){break};Start-Sleep -Milliseconds 50};Start-Sleep -Milliseconds 500 }
function Shot($name,[switch]$full) {
 Settle
 if($full){$r=New-Object W52+Rect;$r.left=0;$r.top=0;$r.right=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width;$r.bottom=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Height}
 else{$r=New-Object W52+Rect;$null=[W52]::GetWindowRect($h,[ref]$r);$r.left-=12;$r.top-=12;$r.right+=12;$r.bottom+=12}
 $b=New-Object Drawing.Bitmap ($r.right-$r.left),($r.bottom-$r.top);$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.left,$r.top,0,0,$b.Size);$b.Save("$base\$prefix-$name.png");$g.Dispose();$b.Dispose()
 Report "SHOT $name mode=$([W52]::GetProp($h,'V7GlassMode')) tabs=$(Prop 'Count')"
}
function Point($x,$y) { $p=New-Object W52+Point;$p.X=$x;$p.Y=$y;$null=[W52]::ClientToScreen($h,[ref]$p);$null=[W52]::SetCursorPos($p.X,$p.Y);Start-Sleep -Milliseconds 300 }
function Away { $null=[W52]::SetCursorPos(1890,500);Start-Sleep -Milliseconds 300 }
function CloseTab {
 $before=Prop 'Count';[W52]::Focus($h);Start-Sleep -Milliseconds 200
 [W52]::Key(17,$false);[W52]::Key(16,$false);[W52]::Key(87,$false);Start-Sleep -Milliseconds 60;[W52]::Key(87,$true);[W52]::Key(16,$true);[W52]::Key(17,$true)
 for($i=0;$i -lt 60;$i++){if((Prop 'Count') -lt $before){break};Start-Sleep -Milliseconds 50}
}
function PlusPoint { $pitch=Prop 'Pitch';Point (54+$pitch*(Prop 'Count')+14) 18 }
# The new-tab control acts on press, so a pressed state is only visible when the
# strip overflows: the new tab scrolls in and "+" stays pinned at the right edge.
function PlusPressed($name) {
 while((Prop 'Count') -lt 12){NewTab}
 Settle;$r=New-Object W52+Rect;$null=[W52]::GetWindowRect($h,[ref]$r)
 $p0=New-Object W52+Point;$null=[W52]::ClientToScreen($h,[ref]$p0)
 $null=[W52]::SetCursorPos($r.right-8-24,$p0.Y+18);Start-Sleep -Milliseconds 400
 [W52]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 900;Shot $name;[W52]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Milliseconds 300;Away
 while((Prop 'Count') -gt 5){CloseTab}
}
function NewTab {
 $before=Prop 'Count';[W52]::Focus($h);Start-Sleep -Milliseconds 200
 [W52]::Key(17,$false);[W52]::Key(16,$false);[W52]::Key(84,$false);Start-Sleep -Milliseconds 60;[W52]::Key(84,$true);[W52]::Key(16,$true);[W52]::Key(17,$true)
 for($i=0;$i -lt 60;$i++){if((Prop 'Count') -gt $before){break};Start-Sleep -Milliseconds 50}
}
Add-Type -AssemblyName System.Windows.Forms

$original=[W52]::GetForegroundWindow()
$p=$null
try {
 Report 'Existing all-users install preserved; testing standalone CPU terminal state.'
 Set-Content "$base\config" 'window-show-tab-bar=always'
 Set-Content "$base\marker.vt" 'W53_SESSION_SURVIVES'
 $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --config $base\config --diag-vt $base\marker.vt --gpu-loss-on-diagnostic --diag-capture --diag-file $base\probe" -RedirectStandardError "$base\stderr.txt" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 4;$p.Refresh();$h=[W52]::Root()
 if($p.HasExited -or $h -eq [IntPtr]::Zero){Report "exited=$($p.HasExited) code=$($p.ExitCode) hwnd=$h";Get-Content "$base\stderr.txt" | ForEach-Object {Report $_};throw 'hardware process died'}
 $null=[W52]::SetWindowPos($h,[IntPtr]::Zero,700,100,900,500,0);[W52]::Focus($h);Start-Sleep -Seconds 1
 [Windows.Forms.SendKeys]::SendWait('echo W53_SESSION_SURVIVES{ENTER}');Start-Sleep -Seconds 2
 $null=[W52]::PostMessage($h,0x8003,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1
 Shot 'hardware-fallback'
 # The diagnostic message injects a loss, paints again, then snapshots VT and GPU state.
 $null=[W52]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 $p.Refresh();if($p.HasExited){throw 'process died after loss'}
 $text=Get-Content "$base\probe.screen.txt" | Out-String
 if(!$text.Contains('W53_SESSION_SURVIVES')){throw 'marker missing after recovery'}
 Shot 'injected-recovered'
 Report "PASS alive pid=$($p.Id) marker in rendered screen after injected device loss"
 Get-Content "$base\probe.gpu.txt" | ForEach-Object {Report $_}
 # Single click followed by Esc must leave the same image with the pointer away.
 Point 180 145;[W52]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[W52]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Away;Shot 'single-click'
 [Windows.Forms.SendKeys]::SendWait('{ESC}');Away;Shot 'single-click-esc'
 # A second tab and a command after recovery prove the window remains usable.
 NewTab;[W52]::Focus($h);[Windows.Forms.SendKeys]::SendWait('echo W53_SECOND_TAB{ENTER}');Start-Sleep -Seconds 2
 $null=[W52]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2
 Shot 'second-tab'
 Report "tabs=$(Prop 'Count')"
 if((Prop 'Count') -ne 2){throw 'second tab failed'}
 $shell=((Get-Content "$base\probe.screen.txt" | Out-String).Contains('W53_SECOND_TAB'));Report "shell_usable=$shell (Win7 setup disables ConPTY)"
} finally {
 if($p -ne $null -and !$p.HasExited){$null=[W52]::PostMessage($h,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 2;if(!$p.HasExited){$p.Kill()}}
 if($original -ne [IntPtr]::Zero){[W52]::Focus($original)}
}
