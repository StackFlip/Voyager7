param([string]$mode='all')
# W62: the owner-drawn app menu (header band / name row, icons, seven groups),
# keyboard navigation past the header, MSAA names, disabled Copy, and the
# Ctrl+Alt+, open_config binding with AltGr layouts (typed text wins).
# Runs as an interactive scheduled task; closes what it opens.
$ErrorActionPreference='Stop'
$base='C:\v7\w62'
$report="$base\acceptance.txt"
Set-Content $report 'W62'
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
Add-Type -ReferencedAssemblies 'Accessibility' -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Msaa {
 [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr h,uint id,ref Guid iid,[MarshalAs(UnmanagedType.IUnknown)] out object o);
 public static string[] Children(IntPtr h) {
  Guid g=new Guid("618736E0-3C3D-11CF-810C-00AA00389B71");object o;
  int hr=AccessibleObjectFromWindow(h,0xFFFFFFFC,ref g,out o);if(hr!=0||o==null)return new string[]{"hr="+hr};
  Accessibility.IAccessible a=(Accessibility.IAccessible)o;int n=a.accChildCount;string[] r=new string[n];
  for(int i=1;i<=n;i++){object c=i;string name="";try{name=a.get_accName(c);}catch{}string keys="";try{keys=a.get_accKeyboardShortcut(c);}catch{}
   r[i-1]=String.Format("{0}|{1}|{2:x}|{3}|{4}",i,a.get_accRole(c),a.get_accState(c),name,keys);}
  return r;
 }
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
function Fore { [Native]::Focus($h);for($i=0;$i -lt 50;$i++){if([Native]::GetForegroundWindow() -eq $h){break};Start-Sleep -Milliseconds 20};if([Native]::GetForegroundWindow() -ne $h){throw 'test terminal did not become foreground; refusing to send keys'};Start-Sleep -Milliseconds 100 }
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
function Editors { @(Get-Process notepad -ErrorAction SilentlyContinue | ForEach-Object {$_.Id}) }
# Opens the configuration (through the redirected APPDATA, in Notepad) or not.
function OpenedConfig($before,$tag) {
 for($i=0;$i -lt 30;$i++){$new=@(Get-Process notepad -ErrorAction SilentlyContinue | Where-Object {$before -notcontains $_.Id});if($new.Length -gt 0){break};Start-Sleep -Milliseconds 200}
 if($new.Length -eq 0){return $false}
 Start-Sleep -Milliseconds 800;$title=(Get-Process -Id $new[0].Id).MainWindowTitle;Report "EDITOR $tag pid=$($new[0].Id) title='$title'"
 if($tag){Shot $tag}
 foreach($e in $new){Stop-Process -Id $e.Id -Force}
 Start-Sleep -Milliseconds 300;Fore
 return $true
}
function Screen {
 Remove-Item "$base\diag.screen.txt" -ErrorAction SilentlyContinue
 $null=[Native]::PostMessage($h,0x8002,[IntPtr]::Zero,[IntPtr]::Zero)
 for($i=0;$i -lt 40;$i++){Start-Sleep -Milliseconds 100;if(Test-Path "$base\diag.screen.txt"){Start-Sleep -Milliseconds 200;return [IO.File]::ReadAllText("$base\diag.screen.txt",[Text.Encoding]::UTF8)}}
 return ''
}
# Read the backend boundary before sending another chord: a screen-only check
# cannot distinguish a lost first character from a character delivered late.
function TraceCheckpoint($tag) {
 $path="$base\input.bin"
 if(!(Test-Path $path)){return}
 $f=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::ReadWrite)
 $reader=New-Object IO.BinaryReader $f
 try{$bytes=$reader.ReadBytes([int]$f.Length)}finally{$reader.Dispose()}
 Report "TRACE $tag input $([BitConverter]::ToString($bytes))"
}
function PromptLine { $lines=@((Screen) -split "`n" | Where-Object {$_ -match '^C:\\.*>'});if($lines.Length -gt 0){return ([string]$lines[$lines.Length-1]).TrimEnd()};return '' }
# Real PS/2 keys from the host (virsh send-key), for AltGr through the normal input path.
function HostKeys($name,$keys) {
 Fore;Remove-Item "$base\keys-$name.done" -ErrorAction SilentlyContinue
 Report "WAITKEYS $name $keys"
 for($i=0;$i -lt 300;$i++){if(Test-Path "$base\keys-$name.done"){Start-Sleep -Milliseconds 500;return $true};Start-Sleep -Milliseconds 100}
 return $false
}
function AltGr($vk) { Fore;[Native]::InjectKey(165,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey($vk,$false);Start-Sleep -Milliseconds 50;[Native]::InjectKey($vk,$true);[Native]::InjectKey(165,$true);Start-Sleep -Milliseconds 400 }
function TypeText($text) { Fore;foreach($c in $text.ToCharArray()){if($c -eq ' '){RawKey 32}else{RawKey ([byte][char]([string]$c).ToUpper())}} }
function ClearLine { Fore;RawKey 27;Start-Sleep -Milliseconds 200 }

function MenuChecks($tag,$native) {
 Fore;Key 121 @(16)
 Check (MenuOpen) "$tag Shift+F10 opens the menu"
 $m=MenuHandle;$count=[Native]::GetMenuItemCount($m)
 $first=1;if($native){$first=0}
 Check ($count -eq (21+$first)) "$tag item count $count (21 + header)"
 $types=@();for($i=0;$i -lt $count;$i++){$types+=('{0:x}' -f [Native]::ItemType($m,$i))};Report "TYPES $tag $($types -join ' ')"
 if(!$native){Check ((([Native]::ItemType($m,0)) -band 0x900) -eq 0x900) "$tag header is an owner-drawn separator"}
 $seps=0;for($i=$first;$i -lt $count;$i++){if((([Native]::ItemType($m,$i)) -band 0x800) -ne 0){$seps++}}
 Check ($seps -eq 6) "$tag six separators: seven groups ($seps)"
 Check ((Label 0) -eq "&Copy`tCtrl+Shift+C") "$tag Copy label"
 Check ((Label 16) -eq "&Open Configuration`tCtrl+Alt+,") "$tag Open Configuration shows Ctrl+Alt+, ($(Label 16))"
 Check ((Label 15) -eq ("&Settings"+[char]0x2026+"`tCtrl+,")) "$tag Settings keeps Ctrl+,"
 Check ((Label 17) -eq "Reloa&d Configuration`tCtrl+Shift+,") "$tag Reload keeps Ctrl+Shift+,"
 Check (([Native]::GetMenuState($m,0x4000,0) -band 3) -ne 0) "$tag Copy disabled without a selection"
 $acc=[Msaa]::Children((Popup));Report "MSAA $tag $($acc -join ' ; ')"
 $row=$acc[$first] -split '\|'
 Check ((($row[3] -split "`t")[0]) -eq 'Copy' -and (([int64]('0x'+$row[2])) -band 1) -ne 0) "$tag MSAA Copy name and unavailable state ($($acc[$first]))"
 if(!$native){$head=$acc[0] -split '\|';Check ($head[1] -eq '21') "$tag MSAA header is a separator ($($acc[0]))"}
 $open=$acc[$first+16] -split '\|';Check ($open[3] -eq "Open Configuration`tCtrl+Alt+,") "$tag MSAA Open Configuration name ($($acc[$first+16]))"
 Shot "$tag-menu"
 RawKey 40;$at=Hilite;Check ($at -eq $first) "$tag Down selects Copy, skipping the header ($at)";Shot "$tag-copy"
 RawKey 38;$at=Hilite;Check ($at -eq ($count-1)) "$tag Up wraps to Quit ($at)"
 RawKey 40;$at=Hilite;Check ($at -eq $first) "$tag Down wraps past the header to Copy ($at)"
 RawKey 40;RawKey 40;RawKey 40;RawKey 40;$at=Hilite;Check ($at -eq ($first+6)) "$tag four Downs reach New Tab across separators ($at)";Shot "$tag-hover"
 RawKey 27;Start-Sleep -Milliseconds 300;Check (!(MenuOpen)) "$tag Esc closes the menu"
 # Access key: T is New Tab.
 Fore;Key 121 @(16);RawKey 84;for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -lt 2;$i++){Start-Sleep -Milliseconds 100}
 Check ((Prop 'V7TabCount') -eq 2) "$tag access key T runs New Tab"
 Start-Sleep -Milliseconds 500;Key 87 @(17,16);for($i=0;$i -lt 50 -and (Prop 'V7TabCount') -gt 1;$i++){Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 600
 # Alt tap focuses the ☰; Enter opens the menu.
 Fore;RawKey 18;RawKey 13;Check (MenuOpen) "$tag Alt, Enter opens the menu";Shot "$tag-alt-menu";RawKey 27;Start-Sleep -Milliseconds 300
 Check (!(MenuOpen)) "$tag Esc closes it again"
 Fore
}

function Shortcut($tag) {
 $before=Editors;Key 188 @(17,18)
 Check (OpenedConfig $before "$tag-open-config") "$tag Ctrl+Alt+, opens the configuration file"
 $before=Editors;Key 188 @(17);Start-Sleep -Milliseconds 800
 $settings=@([Native]::Tools($p.Id,'Voyager7Settings'));Check ($settings.Length -eq 1) "$tag Ctrl+, still opens Settings"
 foreach($w in $settings){$null=[Native]::PostMessage($w,0x10,[IntPtr]::Zero,[IntPtr]::Zero)};Start-Sleep -Milliseconds 500
 Check ((Editors).Length -eq $before.Length) "$tag Ctrl+, opens no editor"
}

function Layout($klid,$tag) {
 $had=@([Native]::Layouts() | ForEach-Object {$_.ToInt64()})
 $preload=(Get-ItemProperty 'HKCU:\Keyboard Layout\Preload' | Out-String).Trim() -replace "`r?`n",' '
 $hkl=[Native]::LoadKeyboardLayout($klid,1)
 $old=[Native]::GetKeyboardLayout([Native]::GetWindowThreadProcessId($h,[IntPtr]::Zero))
 for($try=0;$try -lt 6;$try++){
  Fore;$null=[Native]::PostMessage($h,0x50,[IntPtr]::Zero,$hkl);Start-Sleep -Milliseconds 800
  $now=[Native]::GetKeyboardLayout([Native]::GetWindowThreadProcessId($h,[IntPtr]::Zero));if($now -eq $hkl){break}
 }
 Report "LAYOUT $tag klid=$klid hkl=$('{0:x}' -f $hkl.ToInt64()) window=$('{0:x}' -f $now.ToInt64()) previously-loaded=$($had -contains $hkl.ToInt64())"
 Check ($now -eq $hkl) "$tag layout active in the terminal"
 return @($hkl,$old,($had -contains $hkl.ToInt64()),$preload)
}
function Unlayout($state,$tag) {
 Fore;$null=[Native]::PostMessage($h,0x50,[IntPtr]::Zero,$state[1]);Start-Sleep -Milliseconds 600
 if(!$state[2]){$ok=[Native]::UnloadKeyboardLayout($state[0]);Report "UNLOAD $tag $ok"}
 $preload=(Get-ItemProperty 'HKCU:\Keyboard Layout\Preload' | Out-String).Trim() -replace "`r?`n",' '
 Check ($preload -eq $state[3]) "$tag Preload registry unchanged"
}

function AltGrChecks {
 # Typed text wins; a Ctrl+Alt chord that types nothing stays a keybind.
 # Windows 7 has no ConPTY backend (no shell to type into): there only the
 # binding outcomes are checked (configuration opened or not).
 $de=Layout '00000407' 'german'
 TypeText 'cls';RawKey 13;Start-Sleep -Milliseconds 800
 $shell=(PromptLine) -ne '';Report "INFO shell=$shell"
 # German: AltGr+Q types @ (as does Ctrl+left Alt+Q).
 TypeText 'echo ';$before=Editors;AltGr 81;Key 81 @(17,18);Start-Sleep -Milliseconds 800
 $new=@(Get-Process notepad -ErrorAction SilentlyContinue | Where-Object {$before -notcontains $_.Id})
 Check ($new.Length -eq 0) 'german AltGr+Q and Ctrl+left Alt+Q open nothing'
 if($shell){$line=PromptLine;Report "LINE german injected '$line'";Check ($line.EndsWith('echo @@')) 'german AltGr+Q and Ctrl+left Alt+Q type @ (injected)'}
 Check (HostKeys 'de-q' 'KEY_RIGHTALT KEY_Q') 'german host AltGr+Q sent'
 if($shell){$line=PromptLine;Report "LINE german host '$line'";Check ($line.EndsWith('echo @@@')) 'german AltGr+Q types @ (PS/2 from the host)';Shot 'german-altgr-q'}
 # German AltGr+, types nothing: the Ctrl+Alt+, chord is free and opens the configuration.
 $before=Editors;$null=HostKeys 'de-comma' 'KEY_RIGHTALT KEY_COMMA'
 $opened=OpenedConfig $before 'german-altgr-comma'
 Check $opened 'german AltGr+, (no text) opens the configuration (PS/2 from the host)'
 if($shell){$line=PromptLine;Report "LINE german after AltGr+, '$line'";Check ($line.EndsWith('echo @@@')) 'german AltGr+, typed nothing'}
 $before=Editors;Key 188 @(17,18)
 Check (OpenedConfig $before 'german-open-config') 'german real Ctrl+Alt+, opens the configuration'
 if($shell){Check ((PromptLine).EndsWith('echo @@@')) 'german Ctrl+Alt+, typed nothing'}
 ClearLine
 Unlayout $de 'german'
 # Czech: AltGr+, types '<'. Text wins: no configuration opens.
 $cz=Layout '00000405' 'czech'
 TypeText 'cls';RawKey 13;Start-Sleep -Milliseconds 800
 TypeText 'echo ';$before=Editors;AltGr 188;Start-Sleep -Milliseconds 1500
 $new=@(Get-Process notepad -ErrorAction SilentlyContinue | Where-Object {$before -notcontains $_.Id})
 Check ($new.Length -eq 0) 'czech AltGr+, opens nothing (injected)'
 if($shell){TraceCheckpoint 'czech';$line=PromptLine;Report "LINE czech injected '$line'";Check ($line.EndsWith('echo <')) 'czech AltGr+, types < (injected)'}
 $null=HostKeys 'cz-comma' 'KEY_RIGHTALT KEY_COMMA';Start-Sleep -Milliseconds 1500
 $new=@(Get-Process notepad -ErrorAction SilentlyContinue | Where-Object {$before -notcontains $_.Id})
 Check ($new.Length -eq 0) 'czech AltGr+, opens nothing (PS/2 from the host)'
 if($shell){TraceCheckpoint 'czech';$line=PromptLine;Report "LINE czech host '$line'";Check ($line.EndsWith('echo <<')) 'czech AltGr+, types < (PS/2 from the host)'}
 Shot 'czech-altgr-comma'
 foreach($e in $new){Stop-Process -Id $e.Id -Force}
 # Czech real Ctrl+left Alt+, is the AltGr alias and also types '<': text wins.
 $before=Editors;Key 188 @(17,18);Start-Sleep -Milliseconds 1500
 $new=@(Get-Process notepad -ErrorAction SilentlyContinue | Where-Object {$before -notcontains $_.Id})
 Check ($new.Length -eq 0) 'czech Ctrl+left Alt+, (types <) opens nothing'
 if($shell){TraceCheckpoint 'czech';$line=PromptLine;Report "LINE czech alias '$line'";Check ($line.EndsWith('echo <<<')) 'czech Ctrl+left Alt+, types <'}
 foreach($e in $new){Stop-Process -Id $e.Id -Force}
 ClearLine
 Unlayout $cz 'czech'
}

function Theme($file) {
 Start-Process $file;Start-Sleep -Seconds 8
 $panel=[Native]::FindWindow('CabinetWClass','Personalization');if($panel -ne [IntPtr]::Zero){$null=[Native]::PostMessage($panel,0x10,[IntPtr]::Zero,[IntPtr]::Zero)};Start-Sleep -Seconds 1
}

$p=$null
# Right half of the screen: the owner's own windows stay where they are.
$X=780;$Y=40
$win7=[Environment]::OSVersion.Version.Build -lt 7602
try {
 [IO.File]::WriteAllText("$base\config", "")
 # The Open Configuration action edits %APPDATA%\Voyager7\config: point it at a test copy.
 $null=New-Item -ItemType Directory -Force "$base\appdata\Voyager7"
 [IO.File]::WriteAllText("$base\appdata\Voyager7\config", "# W62 test configuration`r`n")
 [Environment]::SetEnvironmentVariable('APPDATA',"$base\appdata",'Process')
 [Environment]::SetEnvironmentVariable('EDITOR',$null,'Process')
 # The byte trace belongs to one surface; the full menu probe creates tabs.
 Remove-Item "$base\input.bin" -ErrorAction SilentlyContinue
 $traceArgs=''
 if($mode -eq 'altgr'){$traceArgs="--diag-input $base\input.bin"}
 $p=Start-Process "$base\voyager7.exe" -ArgumentList "--shell cmd.exe --class=W62 --config $base\config --diag-file $base\diag --diag-capture $traceArgs --warp" -PassThru
 $null=$p.WaitForInputIdle(30000);Start-Sleep -Seconds 3
 $h=([Native]::Tools($p.Id,'Voyager7Window'))[0]
 $null=[Native]::SetWindowPos($h,[IntPtr]::Zero,$X,$Y,800,600,0)
 Fore;Start-Sleep -Seconds 1
 if($mode -eq 'altgr'){AltGrChecks}
 elseif($win7) {
  MenuChecks 'basic' $false
  if($mode -eq 'all'){Shortcut 'basic';AltGrChecks}
  Theme "C:\Windows\Resources\Ease of Access Themes\classic.theme"
  Fore;MenuChecks 'classic' $false
  Theme "C:\Windows\Resources\Ease of Access Themes\hcwhite.theme"
  Fore;Key 121 @(16);$m=MenuHandle;Check ([Native]::GetMenuItemCount($m) -eq 21 -and (([Native]::ItemType($m,0)) -band 0x100) -eq 0) 'high contrast: plain system menu, no header';Report "MSAA hc $([Msaa]::Children((Popup)) -join ' ; ')";Shot 'hc-menu';RawKey 27
 } else {
  MenuChecks 'dark' $false
  if($mode -eq 'all'){Shortcut 'win10';AltGrChecks}
  [IO.File]::WriteAllText("$base\config", "background = #fafafa`nforeground = #383a42`n");$null=[Native]::PostMessage($h,0x111,[IntPtr](0x4000+17),[IntPtr]::Zero);Start-Sleep -Seconds 1
  Fore;MenuChecks 'light' $false
 }
 if($failures -eq 0){Report 'RESULT PASS'}else{Report "RESULT FAIL $failures"}
} catch { Report "RESULT FAIL $_ $($_.InvocationInfo.PositionMessage)" }
finally {
 if($p -and !$p.HasExited){$p.Kill()}
 # Test layouts never stay loaded: unload German and Czech unless the user's
 # own Preload list has them.
 $preload=@((Get-ItemProperty 'HKCU:\Keyboard Layout\Preload').PSObject.Properties | ForEach-Object {[string]$_.Value})
 foreach($l in [Native]::Layouts()){
  $lang=$l.ToInt64() -band 0xffff
  foreach($pair in @(@(0x0407,'00000407'),@(0x0405,'00000405'))){
   if($lang -eq $pair[0] -and $preload -notcontains $pair[1]){Report "CLEANUP unload $('{0:x}' -f $l.ToInt64()) $([Native]::UnloadKeyboardLayout($l))"}
  }
 }
 Report "LAYOUTS end $(([Native]::Layouts() | ForEach-Object {'{0:x}' -f $_.ToInt64()}) -join ' ') preload=$($preload -join ',')"
 if($win7) { Theme 'C:\Windows\Resources\Themes\aero.theme' }
}
