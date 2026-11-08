# W52 Windows 7 strip look capture. Run on the interactive desktop (scheduled
# task, interactive token). Arguments: exe name, output prefix, theme switch flag.
param([string]$exe='voyager7.exe',[string]$prefix='after',[int]$themes=1,[string]$mode='full')
$ErrorActionPreference='Stop'
$base='C:\v7\w52'
$report="$base\$prefix-report.txt"
Set-Content $report "W52 $prefix"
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
$p=$null;$pad=$null;$personal=[W52]::FindWindow('CabinetWClass','Personalization') -ne [IntPtr]::Zero
try {
 Set-Content "$base\config" 'window-show-tab-bar=always'
 $p=Start-Process "$base\$exe" -ArgumentList "--shell cmd.exe --warp --config $base\config" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3;$p.Refresh();$h=$p.MainWindowHandle
 $null=[W52]::SetWindowPos($h,[IntPtr]::Zero,960,70,800,460,0);[W52]::Focus($h);Away
 $composition=0;$null=[W52]::DwmIsCompositionEnabled([ref]$composition);Report "composition=$composition"
 if($mode -eq 'themes'){
  for($i=0;$i -lt 4;$i++){NewTab};Away
  $themesDir='C:\Windows\Resources\Themes';$ease='C:\Windows\Resources\Ease of Access Themes'
  foreach($t in @(@('windows7',"$themesDir\aero.theme"),@('scenes',"$themesDir\scenes.theme"),@('basic',"$ease\basic.theme"),@('classic',"$ease\classic.theme"),@('highcontrast',"$ease\hcblack.theme"))) {
   $name=$t[0];Start-Process $t[1];Start-Sleep -Seconds 12
   [W52]::Focus($h);$null=[W52]::SetWindowPos($h,[IntPtr](-1),0,0,0,0,0x13);Away
   $c=0;$null=[W52]::DwmIsCompositionEnabled([ref]$c)
   Report "THEME $name composition=$c highcontrast=$([W52]::HighContrastOn())"
   Shot "theme-$name-5tabs"
   $pitch=Prop 'Pitch';Point (54+$pitch*3+40) 18;Shot "theme-$name-hover"
   PlusPoint;Shot "theme-$name-plus";Away
   $pad=Start-Process notepad.exe -PassThru;$null=$pad.WaitForInputIdle(10000);Start-Sleep -Seconds 1;$pad.Refresh()
   $null=[W52]::SetWindowPos($pad.MainWindowHandle,[IntPtr]::Zero,1300,560,500,300,0);[W52]::Focus($pad.MainWindowHandle);Start-Sleep -Seconds 1
   Shot "theme-$name-inactive";Stop-Process -Id $pad.Id;$pad=$null
   $null=[W52]::SetWindowPos($h,[IntPtr](-2),0,0,0,0,0x13)
  }
  Report 'RESULT DONE';return
 }
 if($mode -eq 'plus'){
  for($i=0;$i -lt 4;$i++){NewTab};Away;Shot 'plus-aero'
  PlusPoint;Shot 'plus-aero-hover';Away
  PlusPressed 'plus-aero-pressed'
  foreach($name in @('basic','classic')) {
   Start-Process "C:\Windows\Resources\Ease of Access Themes\$name.theme";Start-Sleep -Seconds 10
   [W52]::Focus($h);$null=[W52]::SetWindowPos($h,[IntPtr](-1),0,0,0,0,0x13);Away;Shot "plus-$name"
   PlusPoint;Shot "plus-$name-hover";Away
   PlusPressed "plus-$name-pressed"
   $null=[W52]::SetWindowPos($h,[IntPtr](-2),0,0,0,0,0x13)
  }
  Report 'RESULT DONE';return
 }
 Shot 'aero-1-tab'
 NewTab;Away;Shot 'aero-2-tabs'
 for($i=0;$i -lt 3;$i++){NewTab};Away;Shot 'aero-5-tabs'
 $pitch=Prop 'Pitch';$slot=54
 Point ($slot+$pitch*3+40) 18;Shot 'aero-hover-inactive'
 Point ($slot+$pitch*4-16) 18;Shot 'aero-hover-close'
 Point ($slot+$pitch*5+14) 18;Shot 'aero-hover-new'
 Point 25 18;Shot 'aero-app-hover'
 [W52]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 300;Shot 'aero-app-pressed';[W52]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 Away
 # Stray-cursor probe: one plain click in the terminal, then pointer away.
 Point 300 200;[W52]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[W52]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Away;Shot 'terminal-click'
 [W52]::Focus($h);[W52]::Key(27,$false);[W52]::Key(27,$true);Start-Sleep -Milliseconds 300;Shot 'terminal-click-esc'
 $pad=Start-Process notepad.exe -PassThru;$null=$pad.WaitForInputIdle(10000);Start-Sleep -Seconds 1;$pad.Refresh()
 $null=[W52]::SetWindowPos($pad.MainWindowHandle,[IntPtr]::Zero,1300,380,500,300,0);[W52]::Focus($pad.MainWindowHandle);Start-Sleep -Seconds 1
 Shot 'aero-inactive';Stop-Process -Id $pad.Id;$pad=$null
 [W52]::Focus($h);$null=[W52]::ShowWindow($h,3);Start-Sleep -Seconds 1;Away;Shot 'aero-maximized' -full
 $null=[W52]::ShowWindow($h,9);Start-Sleep -Seconds 1
 if($themes){
  foreach($name in @('basic','classic')) {
   Start-Process "C:\Windows\Resources\Ease of Access Themes\$name.theme";Start-Sleep -Seconds 10
   [W52]::Focus($h);$null=[W52]::SetWindowPos($h,[IntPtr](-1),0,0,0,0,0x13);Away;Shot "$name"
   Point ($slot+$pitch*3+40) 18;Shot "$name-hover-inactive";Point 25 18;Shot "$name-app-hover";Away
   $null=[W52]::SetWindowPos($h,[IntPtr](-2),0,0,0,0,0x13)
  }
 }
 Report 'RESULT DONE'
} catch { Report "RESULT FAIL $_" } finally {
 if($pad -and !$pad.HasExited){Stop-Process -Id $pad.Id}
 if($themes){
  Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8
  $panel=[W52]::FindWindow('CabinetWClass','Personalization');if(!$personal -and $panel -ne [IntPtr]::Zero){$null=[W52]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)}
  if([W52]::HighContrastOn()){Report 'high contrast still on after aero.theme; turning it off';[W52]::HighContrastOff();Start-Sleep -Seconds 3;Start-Process 'C:\Windows\Resources\Themes\aero.theme';Start-Sleep -Seconds 8}
  $restored=0;$null=[W52]::DwmIsCompositionEnabled([ref]$restored);Report "restored composition=$restored highcontrast=$([W52]::HighContrastOn())"
 }
 if($p -and !$p.HasExited){Stop-Process -Id $p.Id}
}
