param([string]$phase='identity')
# W58: icon placement, installer shield and un-elevated launch, on the interactive desktop.
# Runs as the signed-in user from a scheduled task (scripts/w58-shots.py). Uses the
# acceptance-ID setup only (Voyager7-Acceptance registry key and Start Menu entry) and
# installs to C:\v7\w61\app, so the owner's installed Voyager7 is never touched.
$ErrorActionPreference='Stop'
$base='C:\v7\w61'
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

function Search($name) {
 [W58]::Key(17,$false);Tap 27;[W58]::Key(17,$true);Start-Sleep -Milliseconds 1500;TypeText 'Voyager7-Acceptance';Start-Sleep -Seconds 3;Shot $name;Tap 27
}
try {
 # Reproduce cache on an isolated acceptance install, never Program Files.
 Check ((Setup-Silent "$base\setup-old.exe" "/S /CURRENTUSER /D=$app /nopath /noconpty") -eq 0) 'old iconless acceptance install'
 Search 'identity-old-search'
 Check ((Setup-Silent "$base\setup.exe" "/S /CURRENTUSER /D=$app /nopath /noconpty") -eq 0) 'upgrade explicit identity'
 Start-Sleep -Seconds 6
 Search 'identity-upgraded-search'
 $programs="$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
 $lnk=if([Environment]::OSVersion.Version.Build -lt 9200){"$programs\Voyager7-Acceptance\Voyager7.lnk"}else{"$programs\Voyager7-Acceptance.lnk"}
 $shell=New-Object -ComObject Shell.Application
 $item=$shell.NameSpace([IO.Path]::GetDirectoryName($lnk)).ParseName([IO.Path]::GetFileName($lnk))
 $id=$item.ExtendedProperty('System.AppUserModel.ID');Report "shortcut AppUserModelID=$id";Check ($id -eq 'MrPancakes39.Voyager7') 'shortcut identity persisted'
 # Give this test shortcut a unique IPC class, including its pin's relaunch.
 $link=(New-Object -ComObject WScript.Shell).CreateShortcut($lnk);$link.Arguments='--class=W61Identity --warp --shell cmd.exe --config C:\v7\w61\identity-config';$link.Save()
 [IO.File]::WriteAllText("$base\identity-config",'')
 $p=Start-Process "$app\voyager7.exe" -ArgumentList '--class=W61Identity --warp --shell cmd.exe --config C:\v7\w61\identity-config' -PassThru
 $h=Wait-Window 'Voyager7Window' $p.Id
 Check ($h -ne [IntPtr]::Zero) "isolated standalone window pid=$($p.Id) exited=$($p.HasExited)"
 Bring $h;Start-Sleep -Seconds 2
 foreach($cmd in @(14,12,18)){$null=[W58]::PostMessage($h,0x111,[IntPtr](0x4000+$cmd),[IntPtr]::Zero);Start-Sleep -Milliseconds 600}
 Shot 'identity-standalone-tools'
 $verbs=@($item.Verbs() | ForEach-Object {$_.Name});Report ('shortcut verbs '+($verbs -join ';'))
 $pin=@($item.Verbs() | Where-Object {$_.Name.Replace('&','') -match '^Pin to taskbar$'})
 if($pin.Count -gt 0){$pin[0].DoIt();Start-Sleep -Seconds 2;Shot 'identity-pinned';Report 'PIN verb invoked'}elseif([Environment]::OSVersion.Version.Build -ge 9200){
  Search 'identity-pin-search'
  [W58]::Key(17,$false);Tap 27;[W58]::Key(17,$true);Start-Sleep -Seconds 1;TypeText 'Voyager7-Acceptance';Start-Sleep -Seconds 3
  [W58]::SetCursorPos(500,618);[W58]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[W58]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Seconds 2;Tap 27
 }
 $pinDir="$env:APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"
 $ownPins=@(Get-ChildItem "$pinDir\*.lnk" | Where-Object {(New-Object -ComObject WScript.Shell).CreateShortcut($_.FullName).TargetPath -eq "$app\voyager7.exe"})
 Check ($ownPins.Count -gt 0) 'pin created for test executable'
 $pl=(New-Object -ComObject WScript.Shell).CreateShortcut($ownPins[0].FullName)
 $pl.Arguments='--class=W61Identity --warp --shell cmd.exe --config C:\v7\w61\identity-config';$pl.Save()
 Report ('pin target='+$pl.TargetPath+' arguments='+$pl.Arguments)
 Start-Process $ownPins[0].FullName;Start-Sleep -Seconds 3
 Shot 'identity-pin-relaunch'
 Check (!$p.HasExited -and @([W58]::Windows('Voyager7Window',$p.Id)).Count -ge 2) 'pin relaunch opens a window in the running standalone process'
 foreach($file in $ownPins){$pitem=$shell.NameSpace($pinDir).ParseName($file.Name);foreach($verb in @($pitem.Verbs())){if($verb.Name.Replace('&','') -match '^Unpin from taskbar$'){$verb.DoIt()}}}
 Start-Sleep -Seconds 1
 Report 'RESULT PASS'
} catch {Report "RESULT FAIL $_";try{Shot 'identity-failed'}catch{}}
finally {
 $pinDir="$env:APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"
 if(Test-Path $pinDir){foreach($file in @(Get-ChildItem "$pinDir\*.lnk")){
  if((New-Object -ComObject WScript.Shell).CreateShortcut($file.FullName).TargetPath -eq "$app\voyager7.exe"){
   $pshell=New-Object -ComObject Shell.Application;$pi=$pshell.NameSpace($pinDir).ParseName($file.Name)
   $uv=@($pi.Verbs() | Where-Object {$_.Name.Replace('&','') -match '^Unpin from taskbar$'})
   if($uv.Count -gt 0){$uv[0].DoIt()}else{
    [W58]::Key(17,$false);Tap 27;[W58]::Key(17,$true);Start-Sleep -Seconds 1;TypeText 'Voyager7-Acceptance';Start-Sleep -Seconds 3
    Shot 'identity-unpin-search';[W58]::SetCursorPos(500,618);[W58]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[W58]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Seconds 1;Tap 27
   }
  }
 }}
 Close-OwnExplorer
 Own-Processes | Where-Object {$_.Id -ne $PID} | Stop-Process -Force -ErrorAction SilentlyContinue
 if(Test-Path "$app\uninstall.exe"){$null=Setup-Silent "$app\uninstall.exe" "/S /D=$app"}
}
