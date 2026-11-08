param([string]$phase='all')
# W58: icon placement, installer shield and un-elevated launch, on the interactive desktop.
# Runs as the signed-in user from a scheduled task (scripts/w58-shots.py). Uses the
# acceptance-ID setup only (Voyager7-Acceptance registry key and Start Menu entry) and
# installs to C:\v7\w58\app, so the owner's installed Voyager7 is never touched.
$ErrorActionPreference='Stop'
$base='C:\v7\w58'
$app="$base\app"
$report="$base\report-$phase.txt"
Set-Content $report "W58 $phase $([Environment]::OSVersion.Version)"
function Report($text) { for($r=0;$r -lt 50;$r++){try{Add-Content $report $text;return}catch{Start-Sleep -Milliseconds 20}} }
function Check($ok,$name) { if (!$ok) { throw "FAIL $name" }; Report "PASS $name" }
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class W58 {
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
 [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)] public static extern IntPtr LoadLibraryEx(string p,IntPtr f,uint flags);
 [DllImport("user32.dll",SetLastError=true)] public static extern IntPtr LoadImage(IntPtr h,IntPtr name,uint type,int cx,int cy,uint flags);
 public struct Rect { public int Left, Top, Right, Bottom; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [DllImport("gdi32.dll")] public static extern IntPtr CreateRoundRectRgn(int a,int b,int c,int d,int w,int h);
 [DllImport("user32.dll")] public static extern int SetWindowRgn(IntPtr h,IntPtr rgn,bool redraw);
 [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a,uint b,out int v,uint c);
 public static int DropShadow(){int v;SystemParametersInfo(0x1024,0,out v,0);return v;}
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int n);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint x,uint y,int data,UIntPtr e);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int z,uint f);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk,byte scan,uint flags,UIntPtr extra);
 [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint key,uint kind);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string c,string t);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint id);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,IntPtr id);
 [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a,uint b,bool attach);
 [DllImport("user32.dll")] static extern IntPtr SetFocus(IntPtr h);
 [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder t,int n);
 [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr h,uint m,IntPtr w,IntPtr l,uint f,uint t,out IntPtr r);
 public static IntPtr[] Windows(string kind,int process) {
  System.Collections.Generic.List<IntPtr> found=new System.Collections.Generic.List<IntPtr>();IntPtr after=IntPtr.Zero;
  for(int i=0;i<256;i++){after=FindWindowEx(IntPtr.Zero,after,kind,null);if(after==IntPtr.Zero)break;uint id;GetWindowThreadProcessId(after,out id);if(process==0||id==(uint)process)found.Add(after);}
  return found.ToArray();
 }
 public static string Title(IntPtr h){StringBuilder t=new StringBuilder(512);GetWindowText(h,t,512);return t.ToString();}
 public static void Focus(IntPtr h) {
  uint current=GetCurrentThreadId(), target=GetWindowThreadProcessId(h,IntPtr.Zero), fg=GetWindowThreadProcessId(GetForegroundWindow(),IntPtr.Zero);
  bool a=fg!=0 && fg!=current && AttachThreadInput(current,fg,true);
  bool b=target!=current && target!=fg && AttachThreadInput(current,target,true);
  SetForegroundWindow(h);SetFocus(h);
  if(b) AttachThreadInput(current,target,false);if(a) AttachThreadInput(current,fg,false);
 }
 public static void Key(byte key,bool release) {
  uint scan=MapVirtualKey(key,0);
  bool extended=(key>=33 && key<=40) || key==45 || key==46 || key==91 || key==92;
  keybd_event(key,(byte)scan,(extended?1u:0u)|(release?2u:0u),UIntPtr.Zero);
 }
 // The class icons Windows will draw: ICON_BIG from the class (GCLP_HICON) and the small one.
 [DllImport("user32.dll",EntryPoint="GetClassLongPtrW")] public static extern IntPtr ClassLong(IntPtr h,int index);
 [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access,bool inherit,int id);
 [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
 [DllImport("advapi32.dll")] static extern bool OpenProcessToken(IntPtr p,uint access,out IntPtr t);
 [DllImport("advapi32.dll")] static extern bool GetTokenInformation(IntPtr t,int kind,out int value,int size,out int needed);
 // TokenElevation (20): 1 when elevated. TokenElevationType (18): 1 default, 2 full, 3 limited.
 public static string Elevation(int pid) {
  IntPtr p=OpenProcess(0x1000,false,pid); if(p==IntPtr.Zero) return "open-failed";
  IntPtr t; if(!OpenProcessToken(p,8,out t)){CloseHandle(p);return "token-failed";}
  int e,k,n; GetTokenInformation(t,20,out e,4,out n); GetTokenInformation(t,18,out k,4,out n);
  CloseHandle(t);CloseHandle(p); return "elevated="+e+" type="+k;
 }
}
'@
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing @'
public class ShadowForm : System.Windows.Forms.Form {
 protected override System.Windows.Forms.CreateParams CreateParams { get { System.Windows.Forms.CreateParams p=base.CreateParams; p.ClassStyle|=0x20000; return p; } }
 protected override bool ShowWithoutActivation { get { return true; } }
}
'@
# The task's console window would cover the desktop under test.
$null=[W58]::ShowWindow([W58]::GetConsoleWindow(),0)
function Shot($name) {
 Start-Sleep -Milliseconds 700
 $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 $b=New-Object Drawing.Bitmap $r.Width,$r.Height;$g=[Drawing.Graphics]::FromImage($b)
 $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size);$b.Save("$base\shots\$name.png");$g.Dispose();$b.Dispose()
 Report "SHOT $name"
}
function Tap($vk) { [W58]::Key($vk,$false);Start-Sleep -Milliseconds 60;[W58]::Key($vk,$true);Start-Sleep -Milliseconds 300 }
function TypeText($text) { foreach($c in $text.ToCharArray()){ [Windows.Forms.SendKeys]::SendWait([string]$c);Start-Sleep -Milliseconds 40 } }
function Wait-Window($kind,$process,$seconds=20) {
 for($i=0;$i -lt $seconds*10;$i++){ $w=@([W58]::Windows($kind,$process)); if($w.Length -gt 0 -and [W58]::IsWindowVisible($w[0])){return $w[0]}; Start-Sleep -Milliseconds 100 }
 return [IntPtr]::Zero
}
function Bring($h) { for($i=0;$i -lt 30 -and [W58]::GetForegroundWindow() -ne $h;$i++){[W58]::Focus($h);Start-Sleep -Milliseconds 100} }
$explorerBefore=@([W58]::Windows('CabinetWClass',0))
function Close-OwnExplorer {
 foreach($w in @([W58]::Windows('CabinetWClass',0))){ if($explorerBefore -notcontains $w){ $null=[W58]::PostMessage($w,0x10,[IntPtr]::Zero,[IntPtr]::Zero) } }
 Start-Sleep -Milliseconds 800
}
function Folder($path,$name) {
 # Medium icons (48 px on Win7/10): Ctrl+Shift+3 in Explorer.
 $before=@([W58]::Windows('CabinetWClass',0))
 Start-Process explorer.exe -ArgumentList $path
 $w=[IntPtr]::Zero
 for($i=0;$i -lt 100 -and $w -eq [IntPtr]::Zero;$i++){ foreach($x in @([W58]::Windows('CabinetWClass',0))){ if($before -notcontains $x){$w=$x} }; Start-Sleep -Milliseconds 100 }
 Check ($w -ne [IntPtr]::Zero) "Explorer opens $path"
 $null=[W58]::SetWindowPos($w,[IntPtr]::Zero,40,40,760,420,0x40);Bring $w;Start-Sleep -Seconds 1
 # Ctrl+wheel over the item list steps the view up to large icons.
 [W58]::SetCursorPos(560,260);Start-Sleep -Milliseconds 200
 [W58]::Key(17,$false);for($n=0;$n -lt 6;$n++){[W58]::mouse_event(0x800,0,0,120,[UIntPtr]::Zero);Start-Sleep -Milliseconds 150};[W58]::Key(17,$true)
 [W58]::SetCursorPos(900,700)
 Start-Sleep -Seconds 2;Shot $name
 $null=[W58]::PostMessage($w,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 800
}
function Own-Processes { Get-Process | Where-Object { try { $_.Path -like "$base\*" } catch { $false } } }
function Setup-Silent($exe,$arguments) {
 $p=Start-Process $exe -ArgumentList $arguments -Wait -PassThru
 Report "setup $exe $arguments exit $($p.ExitCode)"; return $p.ExitCode
}
$win7=[Environment]::OSVersion.Version.Build -lt 9200
$programs="$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$menuFolder= if($win7){"$programs\Voyager7-Acceptance"}else{$programs}
try {
 if($phase -eq 'stale') {
  # 1. An icon-less voyager7.exe (the pre-icon W55 build), installed and shown by the shell.
  Check ((Setup-Silent "$base\setup-old.exe" "/S /CURRENTUSER /D=$app /nopath /noconpty") -eq 0) 'old install'
  Folder $app 'stale-1-old-install'
  Folder $menuFolder 'stale-1-old-startmenu'
  # 2. The new executable copied over it in place, with no shell notification.
  Copy-Item "$base\voyager7-new.exe" "$app\voyager7.exe" -Force
  Folder $app 'stale-2-copied'
  Folder $menuFolder 'stale-2-copied-startmenu'
  # 3. A real upgrade by the new setup, which notifies the shell.
  Check ((Setup-Silent "$base\setup.exe" "/S /CURRENTUSER /D=$app /nopath /noconpty") -eq 0) 'upgrade'
  Folder $app 'stale-3-upgraded'
  Folder $menuFolder 'stale-3-upgraded-startmenu'
 }
 if($phase -eq 'install') {
  Check ((Setup-Silent "$base\setup.exe" "/S /CURRENTUSER /D=$app /nopath /noconpty") -eq 0) 'install'
  Check ((Get-Item "$app\uninstall.exe").Length -eq (Get-Item "$base\stub.exe").Length) 'uninstaller is the stub size'
  Folder $app 'files-app'
  Folder "$base\files" 'files-setup'
  Folder $menuFolder 'files-startmenu'
 }
 if($phase -eq 'windows') {
  [IO.File]::WriteAllText("$base\config","")
  $p=Start-Process "$app\voyager7.exe" -ArgumentList "--class=W58 --shell cmd.exe --config $base\config --warp" -PassThru
  $null=$p.WaitForInputIdle(30000)
  $h=Wait-Window 'Voyager7Window' $p.Id
  Check ($h -ne [IntPtr]::Zero) 'terminal window'
  $null=[W58]::SetWindowPos($h,[IntPtr]::Zero,60,40,720,440,0x40);Bring $h;Start-Sleep -Seconds 1
  Report ("class icons big=" + [W58]::ClassLong($h,-14) + " small=" + [W58]::ClassLong($h,-34))
  Shot 'win-terminal'
  # Alt+Tab: hold Alt, Tab, capture, release.
  [W58]::Key(18,$false);Start-Sleep -Milliseconds 100;Tap 9;Start-Sleep -Milliseconds 900;Shot 'win-alttab';Tap 27;[W58]::Key(18,$true);Start-Sleep -Milliseconds 600;$null=[W58]::ShowWindow($h,9)
  Bring $h
  foreach($pair in @(@(14,'Voyager7Settings','win-settings'),@(12,'Voyager7Inspector','win-inspector'),@(18,'Voyager7AppTool','win-about'))) {
   $null=[W58]::PostMessage($h,0x111,[IntPtr](0x4000+$pair[0]),[IntPtr]::Zero)
   $t=Wait-Window $pair[1] 0 10
   Check ($t -ne [IntPtr]::Zero) "$($pair[1]) opens"
   $null=[W58]::SetWindowPos($t,[IntPtr]::Zero,140,90,0,0,0x41);Bring $t
   Report ("$($pair[1]) class icons big=" + [W58]::ClassLong($t,-14) + " small=" + [W58]::ClassLong($t,-34))
   Shot $pair[2]
   $null=[W58]::PostMessage($t,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 600
   Bring $h
  }
  # Command Palette over the terminal, then the same spot without it (mockup base).
  function Pal($tag) {
   Bring $h;[W58]::Key(17,$false);[W58]::Key(16,$false);Tap 80;[W58]::Key(16,$true);[W58]::Key(17,$true);Start-Sleep -Milliseconds 800
   $pal=Wait-Window 'Voyager7Palette' $p.Id 5
   if($pal -ne [IntPtr]::Zero){$r=New-Object W58+Rect;$null=[W58]::GetWindowRect($pal,[ref]$r);Report "PALETTE $tag $($r.Left) $($r.Top) $($r.Right) $($r.Bottom)"}
   Shot "pal-$tag-open";Tap 27;Start-Sleep -Milliseconds 600;Shot "pal-$tag-closed"
  }
  Pal 'default'
  if([Environment]::OSVersion.Version.Build -ge 9200){
   [IO.File]::WriteAllText("$base\config","background = #fafafa`nforeground = #383a42`n")
   $null=[W58]::PostMessage($h,0x111,[IntPtr](0x4000+16),[IntPtr]::Zero);Start-Sleep -Seconds 1
   Pal 'light'
  }
  # SetWindowRgn rounding probe: does CS_DROPSHADOW follow a window region?
  Report "SPI_GETDROPSHADOW $([W58]::DropShadow())"
  $forms=@()
  foreach($cfg in @(@(110,150,8),@(420,150,12))) {
   $f=New-Object ShadowForm;$f.FormBorderStyle='None';$f.StartPosition='Manual';$f.ShowInTaskbar=$false;$f.TopMost=$true
   $f.BackColor=[Drawing.Color]::White;$f.Location=New-Object Drawing.Point($cfg[0],$cfg[1]);$f.Size=New-Object Drawing.Size(260,160)
   $f.Show();$null=[W58]::SetWindowRgn($f.Handle,[W58]::CreateRoundRectRgn(0,0,261,161,2*$cfg[2],2*$cfg[2]),$true);$f.Refresh();$forms+=$f
  }
  [Windows.Forms.Application]::DoEvents();Start-Sleep -Milliseconds 800;Shot 'probe-region'
  foreach($f in $forms){$f.Close()}
  $p.Kill();Start-Sleep -Milliseconds 500
  # Setup and uninstaller windows: caption and taskbar icons; the shield on Install.
  $s=Start-Process "$base\setup.exe" -PassThru
  $w=Wait-Window 'Voyager7Setup' $s.Id
  Check ($w -ne [IntPtr]::Zero) 'setup window'
  $null=[W58]::SetWindowPos($w,[IntPtr]::Zero,60,40,0,0,0x41);Bring $w;Shot 'setup-justme'
  $null=[W58]::SendMessage([W58]::GetDlgItem($w,41),0xF5,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 500
  Bring $w;Shot 'setup-allusers'
  $null=[W58]::PostMessage($w,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 800
  $env:VOYAGER7_SETUP_VIEW='allusers-done'
  $s=Start-Process "$base\setup.exe" -ArgumentList "/D=$app" -PassThru
  $env:VOYAGER7_SETUP_VIEW=''
  $w=Wait-Window 'Voyager7Setup' $s.Id
  $null=[W58]::SetWindowPos($w,[IntPtr]::Zero,60,40,0,0,0x41);Bring $w;Shot 'setup-allusers-finish'
  $null=[W58]::PostMessage($w,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 800
  $u=Start-Process "$app\uninstall.exe" -PassThru
  $w=Wait-Window 'Voyager7Setup' $u.Id
  Check ($w -ne [IntPtr]::Zero) 'uninstaller window'
  $null=[W58]::SetWindowPos($w,[IntPtr]::Zero,60,40,0,0,0x41);Bring $w;Shot 'uninstall-window'
  $null=[W58]::PostMessage($w,0x10,[IntPtr]::Zero,[IntPtr]::Zero);Start-Sleep -Milliseconds 800
 }
 if($phase -eq 'cleanup') {
  foreach($dir in @(Get-ChildItem $base | Where-Object { $_.PSIsContainer -and $_.Name -like 'app*' })) {
   if(Test-Path "$($dir.FullName)\uninstall.exe"){ $null=Setup-Silent "$($dir.FullName)\uninstall.exe" "/S /D=$($dir.FullName)" }
  }
  Start-Sleep -Seconds 8
  Check (!(Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Voyager7-Acceptance')) 'acceptance registration removed'
  Check (!(Test-Path "$programs\Voyager7-Acceptance.lnk") -and !(Test-Path "$programs\Voyager7-Acceptance")) 'acceptance shortcut removed'
  Report ("left in $base : " + ((Get-ChildItem $base | ForEach-Object { $_.Name }) -join ' '))
 }
 if($phase -eq 'look') {
  foreach($x in @([W58]::Windows('Voyager7Window',0))){$r=New-Object W58+Rect;$null=[W58]::GetWindowRect($x,[ref]$r);Report ("WINDOW $x '" + [W58]::Title($x) + "' $($r.Left),$($r.Top),$($r.Right),$($r.Bottom) visible " + [W58]::IsWindowVisible($x))}
  Shot 'look'
 }
 if($phase -eq 'probeicon') {
  foreach($f in @("$app\voyager7.exe","$app\uninstall.exe","$base\setup.exe")){
   $m=[W58]::LoadLibraryEx($f,[IntPtr]::Zero,2)
   foreach($s in 16,20,24,32,48,64){ $i=[W58]::LoadImage($m,[IntPtr]1,1,$s,$s,0); Report "LOADIMAGE $f $s -> $i err $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
  }
 }
 if($phase -eq 'probeicon') {
  [IO.File]::WriteAllText("$base\config","")
  foreach($exe in @("$app\voyager7.exe")) {
   $p=Start-Process $exe -ArgumentList "--class=W58 --shell cmd.exe --config $base\config --warp" -PassThru
   $h=Wait-Window 'Voyager7Window' $p.Id;Start-Sleep -Seconds 2
   $r=[IntPtr]::Zero
   foreach($k in 0,1,2){ $null=[W58]::SendMessageTimeout($h,0x7F,[IntPtr]$k,[IntPtr]::Zero,2,2000,[ref]$r); Report "WM_GETICON $k -> $r" }
   Report ("GCLP_HICON " + [W58]::ClassLong($h,-14) + " GCLP_HICONSM " + [W58]::ClassLong($h,-34) + " size " + [IntPtr]::Size)
   $all=@([W58]::Windows('Voyager7Window',0));Report ("voyager7 windows: " + $all.Length + " ours " + $h)
   foreach($x in $all){Report ("  " + $x + " big " + [W58]::ClassLong($x,-14) + " small " + [W58]::ClassLong($x,-34))}
   Shot 'probe-caption'
   try { $p.Kill() } catch {}
  }
  $n=Start-Process notepad.exe -PassThru;$w=Wait-Window 'Notepad' $n.Id
  Report ("notepad GCLP_HICON " + [W58]::ClassLong($w,-14) + " GCLP_HICONSM " + [W58]::ClassLong($w,-34))
  try { $n.Kill() } catch {}
  $s2=Start-Process "$base\setup.exe" -PassThru;$w=Wait-Window 'Voyager7Setup' $s2.Id
  Report ("setup GCLP_HICON " + [W58]::ClassLong($w,-14) + " GCLP_HICONSM " + [W58]::ClassLong($w,-34))
  try { $s2.Kill() } catch {}
 }
 if($phase -eq 'startmenu-ie4uinit') {
  function Search($name) {
   [W58]::Key(17,$false);Tap 27;[W58]::Key(17,$true);Start-Sleep -Milliseconds 1500;TypeText 'Voyager7';Start-Sleep -Seconds 3;Shot $name;Tap 27;Start-Sleep -Milliseconds 800
  }
  Start-Process "$env:SystemRoot\System32\ie4uinit.exe" -ArgumentList '-show' -Wait
  Start-Sleep -Seconds 5
  Search 'startmenu-10-after-ie4uinit'
 }
 if($phase -eq 'startmenu-upgrade') {
  function Search($name) {
   [W58]::Key(17,$false);Tap 27;[W58]::Key(17,$true);Start-Sleep -Milliseconds 1500;TypeText 'Voyager7';Start-Sleep -Seconds 3;Shot $name;Tap 27;Start-Sleep -Milliseconds 800
  }
  Search 'startmenu-8-before-upgrade'
  Check ((Setup-Silent "$base\setup.exe" "/S /CURRENTUSER /D=$app /nopath /noconpty") -eq 0) 'upgrade in place'
  Start-Sleep -Seconds 5
  Search 'startmenu-9-upgraded-iconlocation'
  $l=(New-Object -ComObject WScript.Shell).CreateShortcut($(if($win7){"$menuFolder\Voyager7.lnk"}else{"$programs\Voyager7-Acceptance.lnk"}))
  Report ("shortcut icon location " + $l.IconLocation)
 }
 if($phase -eq 'startmenu-newpath') {
  function Search($name) {
   [W58]::Key(17,$false);Tap 27;[W58]::Key(17,$true);Start-Sleep -Milliseconds 1500;TypeText 'Voyager7';Start-Sleep -Seconds 3;Shot $name;Tap 27;Start-Sleep -Milliseconds 800
  }
  if(Test-Path "$app\uninstall.exe"){ $null=Setup-Silent "$app\uninstall.exe" "/S /D=$app";Start-Sleep -Seconds 6 }
  $fresh="$base\app$(Get-Random -Minimum 1000 -Maximum 9999)"
  Report "path $fresh"
  Check ((Setup-Silent "$base\setup.exe" "/S /CURRENTUSER /D=$fresh /nopath /noconpty") -eq 0) 'install at a new path'
  Start-Sleep -Seconds 5
  Search 'startmenu-7-newpath'
  $null=Setup-Silent "$fresh\uninstall.exe" "/S /D=$fresh";Start-Sleep -Seconds 6
  Check ((Setup-Silent "$base\setup.exe" "/S /CURRENTUSER /D=$app /nopath /noconpty") -eq 0) 'reinstall at the usual path'
 }
 if($phase -eq 'startmenu-fresh') {
  function Search($name) {
   [W58]::Key(17,$false);Tap 27;[W58]::Key(17,$true);Start-Sleep -Milliseconds 1500;TypeText 'Voyager7';Start-Sleep -Seconds 3;Shot $name;Tap 27;Start-Sleep -Milliseconds 800
  }
  if(Test-Path "$app\uninstall.exe"){ $null=Setup-Silent "$app\uninstall.exe" "/S /D=$app";Start-Sleep -Seconds 6 }
  Search 'startmenu-4-removed'
  Check ((Setup-Silent "$base\setup.exe" "/S /CURRENTUSER /D=$app /nopath /noconpty") -eq 0) 'fresh install'
  Start-Sleep -Seconds 5
  Search 'startmenu-5-fresh'
  Start-Sleep -Seconds 30
  Search 'startmenu-6-fresh-later'
 }
 if($phase -eq 'startmenu') {
  # The owner's case: an install without icons, seen by the Start Menu, then upgraded.
  function Search($name) {
   [W58]::Key(17,$false);Tap 27;[W58]::Key(17,$true);Start-Sleep -Milliseconds 1500;TypeText 'Voyager7';Start-Sleep -Seconds 3;Shot $name;Tap 27;Start-Sleep -Milliseconds 800
  }
  if(Test-Path "$app\uninstall.exe"){ $null=Setup-Silent "$app\uninstall.exe" "/S /D=$app";Start-Sleep -Seconds 5 }
  Check ((Setup-Silent "$base\setup-old.exe" "/S /CURRENTUSER /D=$app /nopath /noconpty") -eq 0) 'old install'
  Search 'startmenu-1-old'
  Copy-Item "$base\voyager7-new.exe" "$app\voyager7.exe" -Force
  Search 'startmenu-2-copied'
  Check ((Setup-Silent "$base\setup.exe" "/S /CURRENTUSER /D=$app /nopath /noconpty") -eq 0) 'upgrade'
  Search 'startmenu-3-upgraded'
 }
 if($phase -eq 'launch' -or $phase -eq 'launch-elevated') {
  # Finish with "Start Voyager7" checked: the terminal must not be elevated.
  Report ("setup token " + [W58]::Elevation($PID))
  # Finish starts voyager7.exe with no arguments, so any other running Voyager7 (default
  # IPC class) would receive the launch. Never touch someone else's instance.
  $others=@(Get-Process voyager7 -ErrorAction SilentlyContinue | Where-Object { try { $_.Path -ne "$app\voyager7.exe" } catch { $true } })
  if($others.Length -gt 0){ Report ("SKIP another Voyager7 is running: " + ($others | ForEach-Object { $_.Id }) ); Report 'RESULT SKIP'; return }
  Get-Process voyager7 -ErrorAction SilentlyContinue | Where-Object { try { $_.Path -eq "$app\voyager7.exe" } catch { $false } } | Stop-Process -Force
  $env:VOYAGER7_SETUP_VIEW='done'
  $s=Start-Process "$base\setup.exe" -ArgumentList "/D=$app" -PassThru
  $env:VOYAGER7_SETUP_VIEW=''
  $w=Wait-Window 'Voyager7Setup' $s.Id
  Check ($w -ne [IntPtr]::Zero) 'setup Done view'
  Report ("setup process " + [W58]::Elevation($s.Id))
  Check ([W58]::SendMessage([W58]::GetDlgItem($w,25),0xF0,[IntPtr]::Zero,[IntPtr]::Zero).ToInt32() -eq 1) 'Start Voyager7 is checked'
  $null=[W58]::PostMessage($w,0x111,[IntPtr]1,[IntPtr]::Zero)
  $t=$null
  for($i=0;$i -lt 100 -and !$t;$i++){ Start-Sleep -Milliseconds 100; $t=Get-Process voyager7 -ErrorAction SilentlyContinue | Where-Object { try { $_.Path -eq "$app\voyager7.exe" } catch { $false } } | Select-Object -First 1 }
  Check ($t -ne $null) 'Finish started the terminal'
  $info=Get-WmiObject Win32_Process -Filter "ProcessId=$($t.Id)"
  $parent=Get-WmiObject Win32_Process -Filter "ProcessId=$($info.ParentProcessId)"
  $elevation=[W58]::Elevation($t.Id)
  Report ("terminal " + $elevation + " parent=" + $parent.Name + " owner=" + $info.GetOwner().User)
  Check ($elevation -like 'elevated=0*') 'terminal runs un-elevated'
  Start-Sleep -Seconds 2
  $t.Kill()
 }
 Report 'RESULT PASS'
} catch { Report "RESULT FAIL $_"; try { Shot "fail-$phase" } catch {} }
finally {
 Close-OwnExplorer
 Own-Processes | Where-Object { $_.Id -ne $PID } | Stop-Process -Force -ErrorAction SilentlyContinue
}
