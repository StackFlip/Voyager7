param([string]$mode='all')
# W65: mouse-sweep frames, draw timings and tab/window title checks.
# Runs as an interactive scheduled task; closes what it opens.
$ErrorActionPreference='Stop'
$base='C:\v7\w65'
$report="$base\acceptance.txt"
Set-Content $report 'W65'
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
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder s,int n);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint x,uint y,uint data,UIntPtr extra);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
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
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetMenuString(IntPtr h,uint id,StringBuilder s,int n,uint flags);
 [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr h);
 [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr h,uint id,uint flags);
 [StructLayout(LayoutKind.Sequential)] public struct Mii { public uint cbSize,fMask,fType,fState,wID; public IntPtr hSubMenu,hbmpChecked,hbmpUnchecked,dwItemData,dwTypeData; public uint cch; public IntPtr hbmpItem; }
 [DllImport("user32.dll")] static extern bool GetMenuItemInfo(IntPtr m,uint item,bool position,ref Mii info);
 public static uint ItemType(IntPtr m,uint pos){Mii i=new Mii();i.cbSize=(uint)Marshal.SizeOf(typeof(Mii));i.fMask=0x100;GetMenuItemInfo(m,pos,true,ref i);return i.fType;}
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left,top,right,bottom; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,ref Rect r);
 [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr LoadKeyboardLayout(string id,uint flags);
 [DllImport("user32.dll")] public static extern bool UnloadKeyboardLayout(IntPtr hkl);
 [DllImport("user32.dll")] public static extern IntPtr GetKeyboardLayout(uint thread);
 [DllImport("user32.dll")] public static extern int GetKeyboardLayoutList(int n,IntPtr[] list);
 public static IntPtr[] Layouts(){IntPtr[] l=new IntPtr[64];int n=GetKeyboardLayoutList(64,l);IntPtr[] r=new IntPtr[n];Array.Copy(l,r,n);return r;}
}
'@
$null=[Native]::ShowWindow([Native]::GetConsoleWindow(),0)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
function Shot($name) {
 Start-Sleep -Milliseconds 700
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size);$b.Save("$base\$name.png");$g.Dispose();$b.Dispose()
 $wr=New-Object Native+Rect;$null=[Native]::GetWindowRect($h,[ref]$wr)
 Report "SHOT $name $($wr.left) $($wr.top) $($wr.right) $($wr.bottom)"
}
function Prop($name) { [Native]::GetProp($h,$name).ToInt64() }
function Fore { [Native]::Focus($h);for($i=0;$i -lt 50;$i++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20};Start-Sleep -Milliseconds 100 }
function Key($vk,$mods) {
 Fore
 foreach($m in $mods) {[Native]::InjectKey($m,$false)}
 Start-Sleep -Milliseconds 50
 [Native]::InjectKey($vk,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey($vk,$true)
 [array]::Reverse($mods);foreach($m in $mods) {[Native]::InjectKey($m,$true)}
 Start-Sleep -Milliseconds 400
}
function RawKey($key) {[Native]::InjectKey($key,$false);Start-Sleep -Milliseconds 60;[Native]::InjectKey($key,$true);Start-Sleep -Milliseconds 350}
function MenuOpen { ((([Native]::Gui($h)).flags -band 4) -ne 0) }
function Popup { [Native]::FindWindow('#32768',$null) }
function MenuHandle { [Native]::SendMessage((Popup),0x1e1,[IntPtr]::Zero,[IntPtr]::Zero) }
function Hilite { $m=MenuHandle;$n=[Native]::GetMenuItemCount($m);for($i=0;$i -lt $n;$i++){if(([Native]::GetMenuState($m,$i,0x400) -band 0x80) -ne 0){return $i}};return -1 }
function Label($index) { $t=New-Object Text.StringBuilder 256;$null=[Native]::GetMenuString((MenuHandle),(0x4000+$index),$t,256,0);$t.ToString() }
function TypeText($text) { Fore;foreach($c in $text.ToCharArray()){if($c -eq ' '){RawKey 32}else{RawKey ([byte][char]([string]$c).ToUpper())}} }
$p=$null
try {
 [IO.File]::WriteAllText("$base\config", "")
 $p=Start-Process "$base\voyager7.exe" -ArgumentList "--shell cmd.exe --class=W65 --config $base\config --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
 $h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,780,40,800,600,0)
 Fore
 Report "FOCUS target=$h fg=$([Native]::GetForegroundWindow()) gui=$(([Native]::Gui($h)).focus)"
 $null=[Native]::SetCursorPos(1000,300);[Native]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[Native]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 300
 if($mode -ne 'titles') {
 Key 121 @(16)
 Start-Sleep -Seconds 3
 Check (MenuOpen) 'popup opened'

 $r=New-Object Native+Rect;$null=[Native]::GetWindowRect((Popup),[ref]$r)
 Report "POPUP $($r.left) $($r.top) $($r.right) $($r.bottom)"
 for($pass=0;$pass -lt 3;$pass++) {
  for($y=$r.top+40;$y -lt $r.bottom-4;$y+=12) {
   $null=[Native]::SetCursorPos(($r.left+100),$y)
   Start-Sleep -Milliseconds 16
   $b=New-Object Drawing.Bitmap ($r.right-$r.left),($r.bottom-$r.top);$g=[Drawing.Graphics]::FromImage($b)
   $g.CopyFromScreen((New-Object Drawing.Point $r.left,$r.top),[Drawing.Point]::Empty,$b.Size)
   $b.Save("$base\frame-$pass-$y.png");$g.Dispose();$b.Dispose()
   Report "SHOT frame-$pass-$y"
  }
 }
 RawKey 27
 Report "DRAW count=$(Prop 'V7MenuDrawCount') warm_count=$(Prop 'V7MenuWarmCount') warm_us=$(Prop 'V7MenuWarmUs') warm_max_us=$(Prop 'V7MenuWarmMaxUs') total_us=$(Prop 'V7MenuDrawUs') max_us=$(Prop 'V7MenuDrawMaxUs')"
 }
 $t=New-Object Text.StringBuilder 512;$null=[Native]::GetWindowText($h,$t,512);Report "TITLE initial=$t"
 if([Environment]::OSVersion.Version.Build -gt 7602) {
  TypeText 'title foo';RawKey 13;Start-Sleep -Seconds 1
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Check ($t.ToString() -eq 'foo') "cmd title foo ($t)"
  Key 84 @(17,16);Start-Sleep -Seconds 2
  TypeText 'title bar';RawKey 13;Start-Sleep -Seconds 1
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Check ($t.ToString() -eq 'bar') "second tab bar ($t)"
  Key 9 @(17,16);Start-Sleep -Seconds 1
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Check ($t.ToString() -eq 'foo') "switch restores foo ($t)"

  function Command($text) { Fore;foreach($c in $text.ToCharArray()){$null=[Native]::PostMessage($h,0x102,[IntPtr][int][char]$c,[IntPtr]::Zero)};Start-Sleep -Milliseconds 200;RawKey 13;Start-Sleep -Seconds 2 }
  $pwsh=Get-Command pwsh.exe -ErrorAction SilentlyContinue
  if($pwsh){Report "SHELL pwsh=$($pwsh.Source)";Command 'pwsh.exe -NoLogo -NoProfile'}else{Report 'UNVERIFIED pwsh.exe absent; testing Windows PowerShell';Command 'powershell.exe -NoLogo -NoProfile'}
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Report "TITLE powershell-default=$t"
  Command '$Host.UI.RawUI.WindowTitle = "PS-title"'
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Check ($t.ToString() -eq 'PS-title') "PowerShell WindowTitle ($t)"
  Command 'exit'
  [IO.File]::WriteAllText("$base\config", "title = Fixed W65`n")
  Key 188 @(17,16);Start-Sleep -Seconds 1
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Check ($t.ToString() -eq 'Fixed W65') "config title override ($t)"
  Command 'title ignored'
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Check ($t.ToString() -eq 'Fixed W65') "config ignores OSC ($t)"
  [IO.File]::WriteAllText("$base\config", "")
  Key 188 @(17,16);Start-Sleep -Seconds 1
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Check ($t.ToString() -eq 'Fixed W65') "removing config waits for OSC ($t)"
  Command 'title ignored'
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Check ($t.ToString() -eq 'ignored') "repeated OSC after removing config ($t)"
 } else {
  Check ($t.ToString() -eq 'Voyager7') "no backend fallback ($t)"
  Key 84 @(17,16);Start-Sleep -Seconds 1
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Check ($t.ToString() -eq 'Voyager7') "second backendless tab ($t)"
  [IO.File]::WriteAllText("$base\config", "title = Fixed W65`n")
  Key 188 @(17,16);Start-Sleep -Seconds 1
  $null=$t.Remove(0,$t.Length);$null=[Native]::GetWindowText($h,$t,512);Check ($t.ToString() -eq 'Fixed W65') "Win7 config title ($t)"
  Shot 'win7-title'
 }
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch { Report "RESULT FAIL $_ $($_.InvocationInfo.PositionMessage)" }
finally { if($p -and !$p.HasExited){$p.Kill()} }
