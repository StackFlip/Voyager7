param([string]$mode='all')
# W65: mouse-sweep frames, draw timings and tab/window title checks.
# Runs as an interactive scheduled task; closes what it opens.
$ErrorActionPreference='Stop'
$base='C:\v7\w67'
$report="$base\acceptance.txt"
Set-Content $report 'W67'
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

function Title { $t=New-Object Text.StringBuilder 2048;$null=[Native]::GetWindowText($h,$t,2048);$t.ToString() }
function Command($text) { Fore;foreach($c in $text.ToCharArray()){$null=[Native]::PostMessage($h,0x102,[IntPtr][int][char]$c,[IntPtr]::Zero)};Start-Sleep -Milliseconds 150;RawKey 13;Start-Sleep -Seconds 3 }
$p=$null
try {
 Report (& powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$base\hook-test.ps1")
 New-Item -ItemType Directory -Force "$base\folder space" | Out-Null
 foreach($shell in @('cmd.exe','powershell.exe -NoLogo -NoProfile','C:\v7\w61\pwsh\pwsh.exe -NoLogo -NoProfile')) {
  $label=if($shell.StartsWith('cmd')){'cmd'}elseif($shell.StartsWith('powershell')){'ps5'}else{'ps7'}
  $env:PROMPT='KEPT$G'
  [IO.File]::WriteAllText("$base\config", "")
  $p=Start-Process "$base\voyager7.exe" -ArgumentList "--shell `"$shell`" --class=W67-$label --config $base\config --working-directory=$base --warp" -PassThru
  $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 10
  $h=([Native]::Tools($p.Id,'Voyager7Window'))[0];Fore
  Report "TITLE $label initial=$(Title)"
  if($label -eq 'cmd'){Command "cd /d `"$base\folder space`""}else{Command "cd '$base\folder space'"}
  Start-Sleep -Seconds 1
  Report "TITLE $label cd=$(Title)"
  Check ((Title) -eq "$base\folder space") "$label idle folder"
  Shot "$label-idle"
  if($label -eq 'cmd'){
   Command "echo %PROMPT% > $base\cmd-prompt.txt"
   $saved=Get-Content "$base\cmd-prompt.txt"
   Check ($saved -like '*KEPT$G*') 'user PROMPT preserved'
   Report "PROMPT $saved"
  }
  Command 'ping -n 5 127.0.0.1'
  Report "TITLE $label running=$(Title)";Check ((Title) -like '*ping*') "$label running title";Shot "$label-running"
  Start-Sleep -Seconds 5
  Key 84 @(17,16);Start-Sleep -Seconds 4
  Report "TITLE $label newtab=$(Title)"
  Check ((Title) -eq "$base\folder space") "$label new tab inherits"
  Key 78 @(17,16);Start-Sleep -Seconds 4
  $wins=[Native]::Tools($p.Id,'Voyager7Window');Report "WINDOWS $label count=$($wins.Length)"
  foreach($win in $wins){$h=$win;Report "TITLE $label window=$(Title)";Check ((Title) -eq "$base\folder space") "$label new window inherits"}
  $h=$wins[-1];Fore
  if($label -eq 'cmd'){Command 'title Explicit-W67'}else{Command '$Host.UI.RawUI.WindowTitle = "Explicit-W67"'}
  Check ((Title) -eq 'Explicit-W67') "$label explicit title wins"
  Command 'cd C:\v7'
  Check ((Title) -eq 'Explicit-W67') "$label explicit survives prompt"
  Shot "$label-explicit"
  $p.Kill();Start-Sleep -Seconds 2
 }

 foreach($shell in @('cmd.exe','powershell.exe -NoLogo -NoProfile','C:\v7\w61\pwsh\pwsh.exe -NoLogo -NoProfile')) {
  [IO.File]::WriteAllText("$base\config", "shell-integration = none`n")
  $p=Start-Process "$base\voyager7.exe" -ArgumentList "--shell `"$shell`" --class=W67-none --config $base\config --working-directory=$base --warp" -PassThru
  $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 8
  $h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
  Command 'cd C:\v7'
  Check ((Title) -ne 'C:\v7') "none suppresses cwd title for $shell ($(Title))"
  Shot "none-$($shell.Split(' ')[0].Split('\')[-1])"
  $p.Kill();Start-Sleep -Seconds 1
 }
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch {Report "RESULT FAIL $_ $($_.InvocationInfo.PositionMessage)"}
finally {if($p -and !$p.HasExited){$p.Kill()}}
