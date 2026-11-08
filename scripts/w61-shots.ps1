param([string]$exe='after.exe')
# W57: the Windows 7 title-bar menu button, Alt focus and terminal F10, access keys and
# shortcut labels. Runs as an interactive scheduled task; closes what it opens.
$ErrorActionPreference='Stop'
$base='C:\v7\w61'
$report="$base\acceptance.txt"
Set-Content $report 'W61'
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
 [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr ListText(IntPtr h,uint m,IntPtr w,StringBuilder s);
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
function Fore { [Native]::Focus($h);for($i=0;$i -lt 50;$i++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20};Start-Sleep -Milliseconds 100 }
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

function Text($text) { Fore;[Windows.Forms.SendKeys]::SendWait($text);Start-Sleep -Milliseconds 800 }
function Snapshot($name) {
 $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1
 foreach($suffix in @('vt.txt','screen.txt')){Copy-Item "$base\diag.$suffix" "$base\$name.$suffix" -Force}
}
function Cmd($id) { $null=[Native]::PostMessage($h,0x111,[IntPtr](0x4000+$id),[IntPtr]::Zero);Start-Sleep -Seconds 1 }
$p=$null
try {
 foreach($provider in @('system','bundled')) {
  foreach($shell in @('cmd.exe','C:\v7\w61\pwsh\pwsh.exe')) {
   if($shell -ne 'cmd.exe' -and !(Test-Path $shell)){Report 'UNVERIFIED pwsh absent';continue}
   if([Environment]::OSVersion.Version.Build -lt 10000 -and ($provider -eq 'bundled' -or $shell -ne 'cmd.exe')){continue}
   $tag=$provider+'-'+[IO.Path]::GetFileNameWithoutExtension($shell)
   [IO.File]::WriteAllText("$base\config", "")
   $p=Start-Process "$base\$exe" -ArgumentList "--shell `"$shell`" --class=W61-$tag --config $base\config --warp --v7-conpty=$provider --diag-input $base\$tag-input.bin --diag-file $base\diag --diag-capture" -PassThru
   $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
   $h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
   $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,780,40,800,600,0)
   Fore;RawKey 121;Check ((Focused) -eq $h -and !(MenuOpen)) "$tag F10 terminal focus, no native menu"
   Fore;RawKey 18;Check ((Focused) -eq (MenuButton)) "$tag Alt focus";RawKey 18
   Key 121 @(16);Check (MenuOpen) "$tag Shift+F10 menu";RawKey 27
   if([Environment]::OSVersion.Version.Build -ge 10000){
    Text 'echo BEFORE';RawKey 13;Text 'echo SECOND';RawKey 13
    Shot "$tag-before-clear"
    Cmd 8;Shot "$tag-cleared";Snapshot "$tag-cleared"
    Text 'echo AFTER';Shot "$tag-typing";Snapshot "$tag-typing";RawKey 13;Shot "$tag-executed"
    Cmd 9;Text 'echo RESET';Shot "$tag-reset-typing";RawKey 13;Shot "$tag-reset-executed";Snapshot "$tag-reset-executed"
   }
   [IO.File]::WriteAllText("$base\config", "keybind = f10=v7_focus_app_menu`n")
   Cmd 16;Fore;RawKey 121;Check ((Focused) -eq (MenuButton)) "$tag explicit F10 focus binding";RawKey 27
   [IO.File]::WriteAllText("$base\config", "");Cmd 16
   Cmd 12;Start-Sleep -Milliseconds 500
   $tool=([Native]::Tools($p.Id,'Voyager7Inspector'))[0]
   $nav=[Native]::GetDlgItem($tool,100)
   $null=[Native]::SendMessage($nav,0x186,[IntPtr]3,[IntPtr]::Zero)
   $null=[Native]::PostMessage($tool,0x111,[IntPtr](100+65536),$nav)
   Fore;RawKey 121;Start-Sleep -Milliseconds 500
   Shot "$tag-inspector-key"
   $content=[Native]::GetDlgItem($tool,101);$lines=@();$count=[Native]::SendMessage($content,0x18b,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32()
   for($i=0;$i -lt $count;$i++){$buf=New-Object Text.StringBuilder 8192;$null=[Native]::ListText($content,0x189,[IntPtr]$i,$buf);$lines+=$buf.ToString()}
   [IO.File]::WriteAllLines("$base\$tag-keys.txt",$lines)
   $null=[Native]::SendMessage($nav,0x186,[IntPtr]1,[IntPtr]::Zero)
   $null=[Native]::PostMessage($tool,0x111,[IntPtr](100+65536),$nav)
   Shot "$tag-inspector"
   $null=[Native]::PostMessage($h,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Seconds 1
   if(!$p.HasExited){$p.Kill()};$p=$null
  }
 }
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch {Report "RESULT FAIL $_"}
finally {if($p -and !$p.HasExited){$p.Kill()}}
